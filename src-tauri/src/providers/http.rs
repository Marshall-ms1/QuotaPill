use std::fmt;
use std::time::Duration;

use reqwest::{Client, Method};
use serde_json::Value;

use crate::util::truncate_detail;

#[derive(Debug, Clone)]
pub struct ProviderError {
    pub status: Option<u16>,
    pub message: String,
}

impl ProviderError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            status: None,
            message: message.into(),
        }
    }

    pub fn with_status(status: u16, message: impl Into<String>) -> Self {
        Self {
            status: Some(status),
            message: message.into(),
        }
    }
}

impl fmt::Display for ProviderError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl std::error::Error for ProviderError {}

pub type ProviderResult<T> = Result<T, ProviderError>;

fn friendly_status(status: u16) -> &'static str {
    match status {
        400 => "请求参数不被平台接受",
        401 => "登录已失效或令牌无效",
        403 => "没有访问该额度接口的权限",
        404 => "额度接口不可用，可能尚未开通该服务",
        408 => "平台响应超时",
        429 => "请求过于频繁，请稍后再试",
        500..=599 => "平台服务暂时不可用",
        _ => "请求失败",
    }
}

fn message_from_json(data: &Value) -> Option<String> {
    let candidates = [
        data.get("message"),
        data.pointer("/error/message"),
        data.get("error"),
        data.get("detail"),
        data.get("msg"),
    ];
    candidates
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::trim)
        .find(|text| !text.is_empty())
        .map(|text| truncate_detail(text, 160))
}

fn message_from_text(text: &str) -> Option<String> {
    let trimmed = text.trim();
    if trimmed.is_empty() || trimmed.starts_with('<') {
        return None;
    }
    let clean = truncate_detail(trimmed, 160);
    (!clean.is_empty()).then(|| clean)
}

pub async fn request_json(
    client: &Client,
    method: Method,
    url: &str,
    headers: Vec<(&str, String)>,
    body: Option<Value>,
) -> ProviderResult<Value> {
    let mut request = client
        .request(method, url)
        .timeout(Duration::from_secs(15))
        .header("Accept", "application/json");
    for (name, value) in headers {
        request = request.header(name, value);
    }
    if let Some(payload) = body {
        request = request.json(&payload);
    }

    let response = request.send().await.map_err(|error| {
        if error.is_timeout() {
            ProviderError::new("请求平台超时，请检查网络后重试")
        } else {
            ProviderError::new("无法连接平台接口，请检查网络或代理设置")
        }
    })?;

    let status = response.status();
    let text = response.text().await.unwrap_or_default();
    let parsed = serde_json::from_str::<Value>(&text).ok();

    if !status.is_success() {
        let code = status.as_u16();
        let detail = parsed
            .as_ref()
            .and_then(message_from_json)
            .or_else(|| message_from_text(&text));
        let message = match detail {
            Some(detail) if !detail.is_empty() => {
                format!("{}（HTTP {}）：{}", friendly_status(code), code, detail)
            }
            _ => format!("{}（HTTP {}）", friendly_status(code), code),
        };
        return Err(ProviderError::with_status(code, message));
    }

    parsed.ok_or_else(|| ProviderError::with_status(status.as_u16(), "平台返回了无法解析的数据"))
}
