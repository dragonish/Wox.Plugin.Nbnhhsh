use std::sync::LazyLock;

use regex::Regex;
use wox_plugin::{WoxPreview, WoxPreviewTag};

/// "能不能好好说话（nbnhhsh）" -> ("能不能好好说话", "nbnhhsh")
static TRAN_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(.+?)([（(](.*)[)）])?$").expect("translation regex should be valid")
});

/// 把单条释义拆成主文案与括号里的补充说明。
pub fn parse_tran(tran: &str) -> (String, String) {
    match TRAN_RE.captures(tran) {
        Some(caps) => {
            let parsed = caps.get(1).map(|m| m.as_str()).unwrap_or_default();
            if parsed.is_empty() {
                return (tran.to_string(), String::new());
            }
            let sub = caps.get(3).map(|m| m.as_str()).unwrap_or_default();
            (parsed.to_string(), sub.to_string())
        }
        None => (tran.to_string(), String::new()),
    }
}

/// 列出该缩写的全部释义，供预览面板展示。
pub fn all_preview(name: &str, trans: &[String], inputting: &[String]) -> WoxPreview {
    let mut lines = vec![format!("### {name}")];
    if !trans.is_empty() {
        lines.push(String::new());
        lines.push(format!("**全部释义（{}）**", trans.len()));
        lines.push(String::new());
        for (index, tran) in trans.iter().enumerate() {
            lines.push(format!("{}. {}", index + 1, tran));
        }
    }
    if !inputting.is_empty() {
        lines.push(String::new());
        lines.push("**可能的结果**".to_string());
        lines.push(String::new());
        for guess in inputting {
            lines.push(format!("- {guess}"));
        }
    }

    let mut preview = WoxPreview::markdown(lines.join("\n"));
    // 空字符串表示从顶部开始；SDK 默认值即空字符串，这里显式写出来避免回退。
    preview.scroll_position = String::new();
    if !trans.is_empty() {
        preview.preview_tags = vec![WoxPreviewTag {
            label: format!("共 {} 条释义", trans.len()),
            tooltip: String::new(),
        }];
    }
    preview
}

#[cfg(test)]
mod tests {
    use super::*;
    use wox_plugin::WoxPreviewType;

    fn strings(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| value.to_string()).collect()
    }

    #[test]
    fn parse_tran_without_parentheses() {
        assert_eq!(parse_tran("杨洋"), ("杨洋".to_string(), String::new()));
        assert_eq!(parse_tran("lolita"), ("lolita".to_string(), String::new()));
    }

    #[test]
    fn parse_tran_with_full_width_parentheses() {
        assert_eq!(
            parse_tran("岳岳（注）"),
            ("岳岳".to_string(), "注".to_string())
        );
    }

    #[test]
    fn parse_tran_with_half_width_parentheses() {
        assert_eq!(
            parse_tran("last order(最后指令)"),
            ("last order".to_string(), "最后指令".to_string())
        );
    }

    #[test]
    fn parse_tran_keeps_text_when_parentheses_are_not_closed() {
        assert_eq!(
            parse_tran("a（b）c"),
            ("a（b）c".to_string(), String::new())
        );
        assert_eq!(parse_tran("（注）"), ("（注）".to_string(), String::new()));
    }

    #[test]
    fn parse_tran_empty() {
        assert_eq!(parse_tran(""), (String::new(), String::new()));
    }

    #[test]
    fn preview_lists_every_translation() {
        let preview = all_preview("yy", &strings(&["杨洋", "岳岳（注）"]), &strings(&["意淫"]));
        assert_eq!(preview.preview_type, WoxPreviewType::Markdown);
        assert!(preview.preview_data.contains("### yy"));
        assert!(preview.preview_data.contains("**全部释义（2）**"));
        assert!(preview.preview_data.contains("1. 杨洋"));
        assert!(preview.preview_data.contains("2. 岳岳（注）"));
        assert!(preview.preview_data.contains("- 意淫"));
        assert_eq!(preview.scroll_position, "");
        assert_eq!(preview.preview_tags[0].label, "共 2 条释义");
    }

    #[test]
    fn preview_with_only_inputting_has_no_translation_section() {
        let preview = all_preview("yydsx", &[], &strings(&["一样的思绪"]));
        assert!(!preview.preview_data.contains("全部释义"));
        assert!(preview.preview_data.contains("**可能的结果**"));
        assert!(preview.preview_tags.is_empty());
    }

    #[test]
    fn preview_name_only() {
        let preview = all_preview("nothing", &[], &[]);
        assert_eq!(preview.preview_data, "### nothing");
        assert!(preview.preview_tags.is_empty());
    }
}
