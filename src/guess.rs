use serde::Serialize;
use wox_plugin::{Context, HttpFetchErrorCode, HttpFetchOption, HttpFetchResult, WoxApi};

use crate::model::GuessItem;

pub const HOMEPAGE: &str = "https://lab.magiconch.com";
pub const GUESS_API: &str = "https://lab.magiconch.com/api/nbnhhsh/guess";
pub const NETWORK_HOST: &str = "lab.magiconch.com";

const REQUEST_TIMEOUT_MS: i32 = 6_000;
const MAX_RESPONSE_BYTES: i64 = 1024 * 1024;

/// 抽象查询来源，生产环境走 Wox 的 HttpFetch，单测里替换成静态数据。
pub trait GuessSource {
    fn fetch(&self, ctx: &Context, api: &WoxApi, text: &str) -> Result<Vec<GuessItem>, GuessError>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GuessError {
    /// 接口返回了非 2xx 状态码。
    Status(i64),
    /// 宿主的网络权限没有放行接口域名。
    PermissionDenied(String),
    /// Wox 处于离线模式。
    Offline,
    /// 请求超时。
    Timeout,
    /// 查询被新的输入取消。
    Canceled,
    /// 其他网络层错误。
    Network(String),
    /// 响应不是预期的 JSON。
    Decode,
}

impl GuessError {
    fn from_fetch(result: &HttpFetchResult) -> Self {
        match result.err_code {
            HttpFetchErrorCode::PermissionDenied => {
                let host = if result.blocked_host.trim().is_empty() {
                    NETWORK_HOST.to_string()
                } else {
                    result.blocked_host.clone()
                };
                GuessError::PermissionDenied(host)
            }
            HttpFetchErrorCode::Offline => GuessError::Offline,
            HttpFetchErrorCode::Timeout => GuessError::Timeout,
            HttpFetchErrorCode::Canceled => GuessError::Canceled,
            HttpFetchErrorCode::ResponseTooLarge => GuessError::Network("接口响应过大".to_string()),
            HttpFetchErrorCode::InvalidUrl | HttpFetchErrorCode::InvalidOption => {
                GuessError::Network(result.err_msg.clone())
            }
            _ => GuessError::Network(result.err_msg.clone()),
        }
    }

    pub fn message(&self) -> String {
        match self {
            GuessError::Status(code) => format!("[网络错误，代码: {code}]"),
            GuessError::PermissionDenied(host) => {
                format!("[网络错误: 未授予网络权限（{host}）]")
            }
            GuessError::Offline => "[网络错误: 当前处于离线模式]".to_string(),
            GuessError::Timeout => "[网络错误: 请求超时]".to_string(),
            GuessError::Canceled => "[网络错误: 请求已取消]".to_string(),
            GuessError::Network(msg) if msg.trim().is_empty() => {
                "[网络错误: 网络请求失败]".to_string()
            }
            GuessError::Network(msg) => format!("[网络错误: {msg}]"),
            GuessError::Decode => "[网络错误: 无法解析接口响应]".to_string(),
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct HttpGuessSource;

#[derive(Serialize)]
struct GuessRequest<'a> {
    text: &'a str,
}

impl GuessSource for HttpGuessSource {
    fn fetch(&self, ctx: &Context, api: &WoxApi, text: &str) -> Result<Vec<GuessItem>, GuessError> {
        let body =
            serde_json::to_string(&GuessRequest { text }).expect("request body should serialize");
        let result = api.http_fetch(
            ctx,
            HttpFetchOption::new(GUESS_API)
                .method("POST")
                .header("Content-Type", "application/json")
                .header("Accept", "application/json")
                .body(body)
                .timeout_ms(REQUEST_TIMEOUT_MS)
                .max_response_bytes(MAX_RESPONSE_BYTES),
        );
        parse_response(&result)
    }
}

fn parse_response(result: &HttpFetchResult) -> Result<Vec<GuessItem>, GuessError> {
    if !result.success {
        return Err(GuessError::from_fetch(result));
    }
    if !(200..300).contains(&result.status_code) {
        return Err(GuessError::Status(i64::from(result.status_code)));
    }
    serde_json::from_str(&result.body).map_err(|_| GuessError::Decode)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fetched(
        success: bool,
        status_code: i32,
        body: &str,
        err_code: HttpFetchErrorCode,
    ) -> HttpFetchResult {
        HttpFetchResult {
            success,
            status_code,
            body: body.to_string(),
            err_code,
            ..Default::default()
        }
    }

    #[test]
    fn parses_successful_response() {
        let result = fetched(
            true,
            200,
            r#"[{"name":"lo","trans":["lolita"]}]"#,
            HttpFetchErrorCode::None,
        );
        let items = parse_response(&result).unwrap();
        assert_eq!(items[0].trans, vec!["lolita".to_string()]);
    }

    #[test]
    fn non_2xx_status_is_an_error() {
        let result = fetched(true, 404, "not found", HttpFetchErrorCode::None);
        assert_eq!(parse_response(&result), Err(GuessError::Status(404)));
        assert_eq!(GuessError::Status(404).message(), "[网络错误，代码: 404]");
    }

    #[test]
    fn invalid_json_is_an_error() {
        let result = fetched(true, 200, "<html>", HttpFetchErrorCode::None);
        assert_eq!(parse_response(&result), Err(GuessError::Decode));
        assert_eq!(GuessError::Decode.message(), "[网络错误: 无法解析接口响应]");
    }

    #[test]
    fn permission_denied_uses_blocked_host() {
        let result = HttpFetchResult {
            success: false,
            err_code: HttpFetchErrorCode::PermissionDenied,
            blocked_host: "lab.magiconch.com".to_string(),
            err_msg: "permission denied".to_string(),
            ..Default::default()
        };
        assert_eq!(
            parse_response(&result),
            Err(GuessError::PermissionDenied(
                "lab.magiconch.com".to_string()
            ))
        );
        assert_eq!(
            GuessError::PermissionDenied("lab.magiconch.com".to_string()).message(),
            "[网络错误: 未授予网络权限（lab.magiconch.com）]"
        );
    }

    #[test]
    fn permission_denied_without_host_falls_back_to_api_host() {
        let result = HttpFetchResult {
            success: false,
            err_code: HttpFetchErrorCode::PermissionDenied,
            ..Default::default()
        };
        assert_eq!(
            parse_response(&result),
            Err(GuessError::PermissionDenied(NETWORK_HOST.to_string()))
        );
    }

    #[test]
    fn offline_and_timeout_have_dedicated_messages() {
        let offline = HttpFetchResult {
            success: false,
            err_code: HttpFetchErrorCode::Offline,
            ..Default::default()
        };
        let timeout = HttpFetchResult {
            success: false,
            err_code: HttpFetchErrorCode::Timeout,
            ..Default::default()
        };
        assert_eq!(parse_response(&offline), Err(GuessError::Offline));
        assert_eq!(parse_response(&timeout), Err(GuessError::Timeout));
        assert_eq!(
            GuessError::Offline.message(),
            "[网络错误: 当前处于离线模式]"
        );
        assert_eq!(GuessError::Timeout.message(), "[网络错误: 请求超时]");
    }

    #[test]
    fn generic_network_error_keeps_message() {
        let result = HttpFetchResult {
            success: false,
            err_code: HttpFetchErrorCode::NetworkError,
            err_msg: "connection reset".to_string(),
            ..Default::default()
        };
        assert_eq!(
            parse_response(&result),
            Err(GuessError::Network("connection reset".to_string()))
        );
        assert_eq!(
            GuessError::Network("connection reset".to_string()).message(),
            "[网络错误: connection reset]"
        );
        assert_eq!(
            GuessError::Network(String::new()).message(),
            "[网络错误: 网络请求失败]"
        );
    }
}
