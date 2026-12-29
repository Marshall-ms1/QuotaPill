use reqwest::{Client, Method};
use serde_json::Value;

use super::credentials::env_nonempty;
use super::http::{request_json, ProviderResult};
use super::{error_snapshot, ok_snapshot, unconfigured};
use crate::models::{Meter, ProviderSnapshot};
use crate::util::value_number;

const BALANCE_URL: &str = "https://api.deepseek.com/user/balance";

fn resolve_credential(manual_token: Option<&str>) -> Option<(String, String)> {
    if let Some(token) = manual_token.map(str::trim).filter(|token| !token.is_empty()) {
        return Some((token.to_string(), "手动令牌".into()));
    }
    env_nonempty("DEEPSEEK_API_KEY").map(|token| (token, "环境变量".into()))
}

pub fn parse_meters(body: &Value) -> Option<Vec<Meter>> {
    let infos = body.get("balance_infos")?.as_array()?;
    let entry = infos
        .iter()
        .find(|entry| entry.get("currency").and_then(Value::as_str) == Some("CNY"))
        .or_else(|| infos.first())?;
    let total = entry.get("total_balance").and_then(value_number)?;
    let currency = entry
        .get("currency")
        .and_then(Value::as_str)
        .map(str::to_string);
    let mut parts = Vec::new();
    if let Some(topped_up) = entry.get("topped_up_balance").and_then(value_number) {
        parts.push(format!("充值余额 {}", format_amount(topped_up)));
    }
    if let Some(granted) = entry.get("granted_balance").and_then(value_number) {
        parts.push(format!("赠送余额 {}", format_amount(granted)));
    }
    let mut note = parts.join(" · ");
    if body.get("is_available").and_then(Value::as_bool) == Some(false) {
        if !note.is_empty() {
            note.push_str(" · ");
        }
        note.push_str("账户当前不可用");
    }
    let mut meter = Meter::balance(
        "balance",
        "账户余额",
        total,
        currency,
        (!note.is_empty()).then_some(note),
    );
    meter.unit = Some("balance".into());
    Some(vec![meter])
}

fn format_amount(value: f64) -> String {
    if (value.fract()).abs() < 1e-9 {
        format!("{value:.0}")
    } else {
        format!("{value:.2}")
    }
}

pub async fn fetch(client: &Client, manual_token: Option<&str>) -> ProviderSnapshot {
    let Some((token, source)) = resolve_credential(manual_token) else {
        return unconfigured("deepseek");
    };
    let headers = vec![("Authorization", format!("Bearer {token}"))];
    let result: ProviderResult<Value> =
        request_json(client, Method::GET, BALANCE_URL, headers, None).await;
    let body = match result {
        Ok(body) => body,
        Err(error) => {
            let message = if matches!(error.status, Some(401) | Some(403)) {
                format!("DeepSeek API Key 无效或已过期。{}", error.message)
            } else {
                error.message
            };
            return error_snapshot("deepseek", Some(source), message);
        }
    };
    match parse_meters(&body) {
        Some(meters) => ok_snapshot(
            "deepseek",
            Some(source),
            Some("API".into()),
            None,
            meters,
            &["balance"],
        ),
        None => error_snapshot(
            "deepseek",
            Some(source),
            "DeepSeek 接口未返回可识别的余额数据",
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn picks_cny_balance_and_formats_breakdown() {
        let body = json!({
            "is_available": true,
            "balance_infos": [
                { "currency": "USD", "total_balance": "1.50", "granted_balance": "0.00", "topped_up_balance": "1.50" },
                { "currency": "CNY", "total_balance": "8.85", "granted_balance": "2.00", "topped_up_balance": "6.85" }
            ]
        });
        let meters = parse_meters(&body).unwrap();
        assert_eq!(meters.len(), 1);
        assert_eq!(meters[0].kind, "balance");
        assert_eq!(meters[0].balance, Some(8.85));
        assert_eq!(meters[0].currency.as_deref(), Some("CNY"));
        assert!(meters[0]
            .note
            .as_deref()
            .unwrap()
            .contains("充值余额 6.85"));
    }

    #[test]
    fn marks_unavailable_accounts() {
        let body = json!({
            "is_available": false,
            "balance_infos": [{ "currency": "CNY", "total_balance": "0" }]
        });
        let meters = parse_meters(&body).unwrap();
        assert!(meters[0].note.as_deref().unwrap().contains("不可用"));
    }
}
