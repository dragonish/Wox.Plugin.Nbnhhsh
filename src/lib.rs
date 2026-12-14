mod cache;
mod guess;
mod model;
mod preview;

use std::sync::Arc;

use wox_plugin::{
    export_wox_plugin, Context, CopyParams, LogLevel, OpenUrlOption, PluginResult, Query,
    QueryLayout, QueryResponse, QueryResult, QueryResultAction, QueryResultTail, RefreshQueryParam,
    SetSettingOption, WoxApi, WoxImage, WoxPlugin,
};

use guess::{GuessSource, HttpGuessSource, HOMEPAGE};
use model::GuessItem;
use preview::{all_preview, parse_tran};

/// 开启后默认在结果右侧展示预览面板；关闭时预览仍可通过 Ctrl+P 打开。
const SETTING_ENABLE_PREVIEW: &str = "enable_preview";

const ICON_TRANS: &str = "images/trans.png";
const ICON_INPUTTING: &str = "images/inputting.png";
const ICON_LINK: &str = "images/link.png";
const ICON_ERROR: &str = "images/error.png";

// 动作面板图标必须是内联 SVG：Wox 只会给 ImageType 为 svg 且包含
// var(--wox-theme-icon-color) 的图标套用行文字色与选中态颜色。
const PREVIEW_SHOW_SVG: &str = concat!(
    r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" "#,
    r#"fill="none" stroke="var(--wox-theme-icon-color)" stroke-width="2" "#,
    r#"stroke-linecap="round" stroke-linejoin="round">"#,
    r#"<path d="M2 12s3.5-7 10-7 10 7 10 7-3.5 7-10 7-10-7-10-7Z"/>"#,
    r#"<circle cx="12" cy="12" r="3"/></svg>"#
);
const PREVIEW_HIDE_SVG: &str = concat!(
    r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" "#,
    r#"fill="none" stroke="var(--wox-theme-icon-color)" stroke-width="2" "#,
    r#"stroke-linecap="round" stroke-linejoin="round">"#,
    r#"<path d="m2 2 20 20"/>"#,
    r#"<path d="M6.71 6.71A10.5 10.5 0 0 0 2 12s3.5 7 10 7a10.4 10.4 0 0 0 5.29-1.44"/>"#,
    r#"<path d="M10.58 10.58a2 2 0 0 0 2.84 2.84"/>"#,
    r#"<path d="M9.88 5.09A10.9 10.9 0 0 1 12 5c6.5 0 10 7 10 7a17.8 17.8 0 0 1-3.16 4.19"/></svg>"#
);

#[derive(Default)]
struct Nbnhhsh;

impl WoxPlugin for Nbnhhsh {
    fn query(&mut self, ctx: &Context, api: &WoxApi, query: Query) -> PluginResult<QueryResponse> {
        let preview_visible_by_default = || is_preview_enabled(ctx, api);
        Ok(self.respond(
            ctx,
            api,
            &query,
            &HttpGuessSource,
            &preview_visible_by_default,
        ))
    }
}

impl Nbnhhsh {
    fn respond(
        &mut self,
        ctx: &Context,
        api: &WoxApi,
        query: &Query,
        source: &dyn GuessSource,
        preview_visible_by_default: &dyn Fn() -> bool,
    ) -> QueryResponse {
        let text = query.search.trim();
        if text.chars().count() < 2 {
            return QueryResponse::default();
        }

        let items = match cache::get(text) {
            Some(items) => items,
            None => match source.fetch(ctx, api, text) {
                Ok(items) => {
                    cache::set(text, items.clone());
                    items
                }
                Err(err) => {
                    return QueryResponse::from_results(vec![error_result(
                        ctx,
                        api,
                        text,
                        &err.message(),
                    )]);
                }
            },
        };

        if items.is_empty() {
            return QueryResponse::default();
        }

        let visible_by_default = preview_visible_by_default();
        let layout = if visible_by_default {
            QueryLayout::default()
        } else {
            // 预览内容始终保留，仅通过列表全宽布局默认隐藏，Ctrl+P 仍可原生展开。
            QueryLayout::default().preview_width_ratio(1.0)
        };
        QueryResponse::from_results(build_results(ctx, api, text, &items, visible_by_default))
            .with_layout(layout)
    }
}

fn is_preview_enabled(ctx: &Context, api: &WoxApi) -> bool {
    api.get_setting(ctx, SETTING_ENABLE_PREVIEW)
        .trim()
        .eq_ignore_ascii_case("true")
}

fn copy_action(
    ctx: &Context,
    api: &WoxApi,
    name: &str,
    text: &str,
    is_default: bool,
) -> QueryResultAction {
    let copied = text.to_string();
    api.action(ctx, name, move |ctx, api, _| {
        api.copy(ctx, CopyParams::text(copied.clone()));
    })
    .with_icon(WoxImage::emoji("📋"))
    .with_default(is_default)
}

fn open_url_action(ctx: &Context, api: &WoxApi, name: &str, url: String) -> QueryResultAction {
    api.action(ctx, name, move |ctx, api, _| {
        let _ = api.open_url(ctx, OpenUrlOption::new(url.clone()));
    })
    .with_icon(WoxImage::emoji("🔗"))
    .with_default(true)
}

/// 按当前设置生成「默认展示/取消默认展示全部释义」动作，名称表示点击后的目标状态。
fn preview_default_toggle_action(
    ctx: &Context,
    api: &WoxApi,
    visible_by_default: bool,
    text: &str,
    items: &Arc<Vec<GuessItem>>,
) -> QueryResultAction {
    let target = !visible_by_default;
    let name = if visible_by_default {
        "取消默认展示全部释义"
    } else {
        "默认展示全部释义"
    };
    let icon = if visible_by_default {
        WoxImage::svg(PREVIEW_HIDE_SVG)
    } else {
        WoxImage::svg(PREVIEW_SHOW_SVG)
    };

    let cache_text = text.to_string();
    let cache_items = Arc::clone(items);
    api.action(ctx, name, move |ctx, api, _| {
        // 预热缓存，避免刷新时因 TTL 过期而重新请求接口。
        cache::set(&cache_text, (*cache_items).clone());

        let option = SetSettingOption::new(
            SETTING_ENABLE_PREVIEW,
            if target { "true" } else { "false" },
        )
        .platform_specific(false)
        .is_local(false);
        let result = api.set_setting(ctx, option);
        if !result.success {
            api.log(
                ctx,
                LogLevel::Error,
                format!("保存预览设置失败: {}", result.err_msg),
            );
            return;
        }
        api.refresh_query(
            ctx,
            RefreshQueryParam::default().preserve_selected_index(true),
        );
    })
    .with_icon(icon)
    .with_default(false)
    .with_prevent_hide(true)
}

fn name_tail(name: &str) -> Vec<QueryResultTail> {
    if name.is_empty() {
        return Vec::new();
    }
    let mut tail = QueryResultTail::text(name);
    tail.id = "name".to_string();
    vec![tail]
}

fn text_url(text: &str) -> String {
    format!("{HOMEPAGE}/nbnhhsh/#/text/{text}")
}

fn submit_result(ctx: &Context, api: &WoxApi, text: &str) -> QueryResult {
    QueryResult::new(format!("[尚未录入对应文字: {text}]"))
        .with_subtitle("访问网站提交对应文字")
        .with_icon(WoxImage::relative_path(ICON_LINK))
        .with_score(0)
        .with_actions(vec![open_url_action(
            ctx,
            api,
            "访问网站提交",
            text_url(text),
        )])
}

fn error_result(ctx: &Context, api: &WoxApi, text: &str, error: &str) -> QueryResult {
    QueryResult::new(error)
        .with_subtitle("访问网站查看详情")
        .with_icon(WoxImage::relative_path(ICON_ERROR))
        .with_score(0)
        .with_actions(vec![open_url_action(ctx, api, "访问网站", text_url(text))])
}

fn build_results(
    ctx: &Context,
    api: &WoxApi,
    text: &str,
    items: &[GuessItem],
    preview_visible_by_default: bool,
) -> Vec<QueryResult> {
    // Wox 按 score 降序展示结果；score 相同时会再按标题码位排序，
    // 因此按接口顺序赋递减 score，把顺序编码进分数里。
    // 从 max(结果数, 100) 起手递减：数量再多也不并列、不溢出。
    let mut score = items.len().max(100) as i64;
    let mut results = Vec::new();
    let shared_items = Arc::new(items.to_vec());

    for item in items {
        let name = item.name.as_str();
        let preview = all_preview(
            if name.is_empty() { text } else { name },
            &item.trans,
            &item.inputting,
        );

        for tran in &item.trans {
            let (parsed, sub) = parse_tran(tran);
            let actions = vec![
                copy_action(ctx, api, "复制", &parsed, true),
                copy_action(ctx, api, "复制原始内容", tran, false),
                preview_default_toggle_action(
                    ctx,
                    api,
                    preview_visible_by_default,
                    text,
                    &shared_items,
                ),
            ];
            results.push(
                QueryResult::new(parsed.as_str())
                    .with_subtitle(sub.as_str())
                    .with_icon(WoxImage::relative_path(ICON_TRANS))
                    .with_preview(preview.clone())
                    .with_score(score)
                    .with_tails(name_tail(name))
                    .with_actions(actions),
            );
            score = (score - 1).max(1);
        }

        for guess in &item.inputting {
            let actions = vec![
                copy_action(ctx, api, "复制", guess, true),
                preview_default_toggle_action(
                    ctx,
                    api,
                    preview_visible_by_default,
                    text,
                    &shared_items,
                ),
            ];
            results.push(
                QueryResult::new(guess.as_str())
                    .with_subtitle("可能的结果")
                    .with_icon(WoxImage::relative_path(ICON_INPUTTING))
                    .with_preview(preview.clone())
                    .with_score(score)
                    .with_tails(name_tail(name))
                    .with_actions(actions),
            );
            score = (score - 1).max(1);
        }
    }

    results.push(submit_result(ctx, api, text));
    results
}

export_wox_plugin!(Nbnhhsh);

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;
    use crate::guess::GuessError;
    use wox_plugin::{WoxImageType, WoxPreviewType};

    struct FakeSource {
        calls: Cell<usize>,
        result: Result<Vec<GuessItem>, GuessError>,
    }

    impl FakeSource {
        fn ok(items: Vec<GuessItem>) -> Self {
            Self {
                calls: Cell::new(0),
                result: Ok(items),
            }
        }

        fn err(error: GuessError) -> Self {
            Self {
                calls: Cell::new(0),
                result: Err(error),
            }
        }
    }

    impl GuessSource for FakeSource {
        fn fetch(
            &self,
            _ctx: &Context,
            _api: &WoxApi,
            _text: &str,
        ) -> Result<Vec<GuessItem>, GuessError> {
            self.calls.set(self.calls.get() + 1);
            self.result.clone()
        }
    }

    fn item(name: &str, trans: &[&str], inputting: &[&str]) -> GuessItem {
        GuessItem {
            name: name.to_string(),
            trans: trans.iter().map(|value| value.to_string()).collect(),
            inputting: inputting.iter().map(|value| value.to_string()).collect(),
        }
    }

    fn run(
        plugin: &mut Nbnhhsh,
        text: &str,
        source: &dyn GuessSource,
        enabled: bool,
    ) -> (QueryResponse, usize) {
        let reads = Cell::new(0);
        let preview = || {
            reads.set(reads.get() + 1);
            enabled
        };
        let ctx = Context::default();
        let api = WoxApi;
        let query = Query {
            search: text.to_string(),
            ..Default::default()
        };
        let response = plugin.respond(&ctx, &api, &query, source, &preview);
        (response, reads.get())
    }

    #[test]
    fn short_query_skips_network_and_setting() {
        let mut plugin = Nbnhhsh;
        let source = FakeSource::ok(vec![]);
        let (response, reads) = run(&mut plugin, "u", &source, true);
        assert!(response.results.is_empty());
        assert_eq!(source.calls.get(), 0);
        assert_eq!(reads, 0);
    }

    #[test]
    fn empty_items_return_no_results() {
        let mut plugin = Nbnhhsh;
        let source = FakeSource::ok(vec![]);
        let (response, _) = run(&mut plugin, "emptyq1", &source, true);
        assert!(response.results.is_empty());
        assert_eq!(source.calls.get(), 1);
    }

    #[test]
    fn translations_become_results_with_copy_actions() {
        let mut plugin = Nbnhhsh;
        let source = FakeSource::ok(vec![item("ny", &["杨洋", "岳岳（注）"], &[])]);
        let (response, reads) = run(&mut plugin, "transq1", &source, false);
        assert_eq!(reads, 1);
        assert_eq!(response.results.len(), 3);
        assert_eq!(response.layout.result_preview_width_ratio, Some(1.0));

        let first = &response.results[0];
        assert_eq!(first.title, "杨洋");
        assert_eq!(first.sub_title, "");
        assert_eq!(first.score, 100);
        assert!(first.preview.preview_data.contains("全部释义"));
        assert_eq!(first.tails.len(), 1);
        assert_eq!(first.tails[0].text, "ny");
        assert_eq!(
            first
                .actions
                .iter()
                .map(|action| action.name.as_str())
                .collect::<Vec<_>>(),
            vec!["复制", "复制原始内容", "默认展示全部释义"]
        );
        assert!(first.actions[0].is_default);
        assert!(!first.actions[1].is_default);
        assert!(!first.actions[2].is_default);
        assert!(first.actions[2].prevent_hide_after_action);
        assert_eq!(first.actions[2].icon.image_type, WoxImageType::Svg);
        assert!(first.actions[2]
            .icon
            .image_data
            .contains("var(--wox-theme-icon-color)"));

        let second = &response.results[1];
        assert_eq!(second.title, "岳岳");
        assert_eq!(second.sub_title, "注");
        assert_eq!(second.score, 99);

        let submit = &response.results[2];
        assert_eq!(submit.title, "[尚未录入对应文字: transq1]");
        assert_eq!(submit.actions.len(), 1);
        assert_eq!(submit.actions[0].name, "访问网站提交");
    }

    #[test]
    fn preview_enabled_shows_by_default_and_shares_markdown_between_results() {
        let mut plugin = Nbnhhsh;
        let source = FakeSource::ok(vec![item("yyds", &["永远的神"], &["一样的思绪"])]);
        let (response, _) = run(&mut plugin, "prevq1", &source, true);
        assert_eq!(response.results.len(), 3);
        assert_eq!(response.layout.result_preview_width_ratio, None);

        let previews: Vec<_> = response
            .results
            .iter()
            .take(2)
            .map(|result| &result.preview)
            .collect();
        assert!(!previews.is_empty());
        assert!(previews
            .iter()
            .all(|preview| preview.preview_data == previews[0].preview_data));
        assert_eq!(previews[0].preview_type, WoxPreviewType::Markdown);
        assert!(previews[0].preview_data.contains("全部释义"));
        assert!(previews[0].preview_data.contains("**可能的结果**"));
        assert_eq!(previews[0].scroll_position, "");
        assert_eq!(previews[0].preview_tags[0].label, "共 1 条释义");
        assert_eq!(response.results[0].actions[2].name, "取消默认展示全部释义");
        assert_eq!(response.results[1].actions[1].name, "取消默认展示全部释义");
    }

    #[test]
    fn preview_disabled_still_supplies_markdown_and_hides_by_default() {
        let mut plugin = Nbnhhsh;
        let source = FakeSource::ok(vec![item("yyds", &["永远的神"], &["一样的思绪"])]);
        let (response, _) = run(&mut plugin, "prevq2", &source, false);
        assert_eq!(response.results.len(), 3);
        assert_eq!(response.layout.result_preview_width_ratio, Some(1.0));
        assert!(response.results[0]
            .preview
            .preview_data
            .contains("全部释义"));
        assert!(response.results[0]
            .preview
            .preview_data
            .contains("**可能的结果**"));
        assert_eq!(response.results[0].actions[2].name, "默认展示全部释义");
        assert_eq!(response.results[1].actions[1].name, "默认展示全部释义");
    }

    #[test]
    fn inputting_results_have_copy_and_toggle_only() {
        let mut plugin = Nbnhhsh;
        let source = FakeSource::ok(vec![item("yyds", &[], &["永远的神"])]);
        let (response, _) = run(&mut plugin, "inputq1", &source, false);
        assert_eq!(response.results.len(), 2);
        let first = &response.results[0];
        assert_eq!(first.sub_title, "可能的结果");
        assert_eq!(
            first
                .actions
                .iter()
                .map(|action| action.name.as_str())
                .collect::<Vec<_>>(),
            vec!["复制", "默认展示全部释义"]
        );
    }

    #[test]
    fn network_error_returns_single_result_with_open_url() {
        let mut plugin = Nbnhhsh;
        let source = FakeSource::err(GuessError::Status(500));
        let (response, reads) = run(&mut plugin, "errq1", &source, true);
        assert_eq!(reads, 0);
        assert_eq!(response.results.len(), 1);
        let result = &response.results[0];
        assert_eq!(result.title, "[网络错误，代码: 500]");
        assert_eq!(result.sub_title, "访问网站查看详情");
        assert_eq!(result.actions.len(), 1);
        assert_eq!(result.actions[0].name, "访问网站");
        assert!(result.actions[0].is_default);
    }

    #[test]
    fn unknown_abbreviation_only_has_submit_result() {
        let mut plugin = Nbnhhsh;
        let source = FakeSource::ok(vec![item("zzzzqqq", &[], &[])]);
        let (response, _) = run(&mut plugin, "submitq1", &source, false);
        assert_eq!(response.results.len(), 1);
        assert_eq!(response.results[0].title, "[尚未录入对应文字: submitq1]");
        assert_eq!(response.results[0].actions[0].name, "访问网站提交");
    }

    #[test]
    fn cache_hit_avoids_second_request() {
        let mut plugin = Nbnhhsh;
        let source = FakeSource::ok(vec![item("lo", &["lolita"], &[])]);
        let (first, _) = run(&mut plugin, "hitq1", &source, false);
        let (second, _) = run(&mut plugin, "hitq1", &source, false);
        assert_eq!(source.calls.get(), 1);
        assert_eq!(first.results.len(), second.results.len());
    }

    #[test]
    fn search_is_trimmed() {
        let mut plugin = Nbnhhsh;
        let source = FakeSource::ok(vec![item("lo", &["lolita"], &[])]);
        let (response, _) = run(&mut plugin, "  trimq1  ", &source, false);
        assert_eq!(response.results[0].title, "lolita");
        assert_eq!(response.results[1].title, "[尚未录入对应文字: trimq1]");
    }
}
