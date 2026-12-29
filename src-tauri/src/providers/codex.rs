use reqwest::{Client, Method};
use serde_json::Value;

use super::credentials::{env_nonempty, expand_home, home_dir, read_json};
use super::http::{request_json, ProviderResult};
use super::{error_snapshot, ok_snapshot, unconfigured};
use crate::models::{Meter, ProviderSnapshot};
use crate::util::{
    iso_after_seconds, now_ms, parse_jwt_payload, timestamp_to_iso, title_case, value_number,
};

const USAGE_URL: &str = "https://chatgpt.com/backend-api/wham/usage";

struct Credential {
    token: String,
    account_id: Option<String>,
    source: String,
    plan: Option<String>,
    account: Option<String>,
}

fn map_plan(value: Option<&str>) -> Option<String> {
    let raw = value?.trim().to_lowercase();
    if raw.is_empty() {
        return None;
    }
    Some(match raw.as_str() {
        "plus" => "Plus".into(),
        "pro" => "Pro".into(),
        "free" => "Free".into(),
        "team" => "Team".into(),
        "business" => "Business".into(),
        "enterprise" => "Enterprise".into(),
        "edu" | "education" => "Edu".into(),
        other => title_case(other),
    })
}

fn claims_plan_and_email(token: &str) -> (Option<String>, Option<String>) {
    let Some(claims) = parse_jwt_payload(token) else {
        return (None, None);
    };
    let auth = claims.get("https://api.openai.com/auth");
    let plan_raw = auth
        .and_then(|value| value.get("chatgpt_plan_type"))
        .or_else(|| claims.get("chatgpt_plan_type"))
        .and_then(Value::as_str);
    let email = claims
        .get("email")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);
    (map_plan(plan_raw), email)
}

fn claim_account_id(token: &str) -> Option<String> {
    let claims = parse_jwt_payload(token)?;
    claims
        .get("https://api.openai.com/auth")
        .and_then(|value| value.get("chatgpt_account_id"))
        .or_else(|| claims.get("chatgpt_account_id"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

fn auth_file_path() -> std::path::PathBuf {
    env_nonempty("CODEX_HOME")
        .map(|value| expand_home(&value).join("auth.json"))
        .unwrap_or_else(|| home_dir().join(".codex").join("auth.json"))
}

async fn resolve_credential(manual_token: Option<&str>) -> Option<Credential> {
    if let Some(token) = manual_token.map(str::trim).filter(|token| !token.is_empty()) {
        let (plan, account) = claims_plan_and_email(token);
        return Some(Credential {
            token: token.to_string(),
            account_id: env_nonempty("CODEX_ACCOUNT_ID").or_else(|| claim_account_id(token)),
            source: "手动令牌".into(),
            plan,
            account,
        });
    }

    if let Some(token) = env_nonempty("CODEX_ACCESS_TOKEN") {
        let (plan, account) = claims_plan_and_email(&token);
        return Some(Credential {
            token: token.clone(),
            account_id: env_nonempty("CODEX_ACCOUNT_ID").or_else(|| claim_account_id(&token)),
            source: "环境变量".into(),
            plan,
            account,
        });
    }

    let auth = read_json(&auth_file_path())?;
    let tokens = auth.get("tokens")?;
    let token = tokens
        .get("access_token")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|token| !token.is_empty())?
        .to_string();
    let account_id = tokens
        .get("account_id")
        .and_then(Value::as_str)
        .map(str::to_string)
        .or_else(|| env_nonempty("CODEX_ACCOUNT_ID"))
        .or_else(|| claim_account_id(&token));
    let (mut plan, mut account) = claims_plan_and_email(&token);
    if plan.is_none() || account.is_none() {
        if let Some(id_token) = tokens.get("id_token").and_then(Value::as_str) {
            let (id_plan, id_email) = claims_plan_and_email(id_token);
            if plan.is_none() {
                plan = id_plan;
            }
            if account.is_none() {
                account = id_email;
            }
        }
    }
    Some(Credential {
        token,
        account_id,
        source: "本机 Codex 登录".into(),
        plan,
        account,
    })
}

fn window_label(seconds: Option<f64>, fallback: &str) -> String {
    match seconds {
        Some(value) if value <= 6.0 * 3600.0 => "5 小时".into(),
        Some(value) if value <= 25.0 * 3600.0 => "每日".into(),
        Some(value) if value <= 8.0 * 86400.0 => "每周".into(),
        Some(_) => "月度".into(),
        None => fallback.into(),
    }
}

fn parse_window(
    window: &Value,
    id: &str,
    fallback_label: &str,
    default_seconds: f64,
    now: i64,
) -> Option<Meter> {
    if !window.is_object() {
        return None;
    }
    let used = window
        .get("used_percent")
        .or_else(|| window.get("usedPercent"))
        .and_then(value_number)?;
    let seconds = window
        .get("limit_window_seconds")
        .and_then(value_number)
        .filter(|value| *value > 0.0)
        .unwrap_or(default_seconds);
    let reset = ["reset_at", "resets_at"]
        .iter()
        .find_map(|key| window.get(*key).and_then(timestamp_to_iso))
        .or_else(|| {
            window
                .get("reset_after_seconds")
                .and_then(value_number)
                .and_then(iso_after_seconds)
        });
    let _ = now;
    Some(Meter::percent(
        id,
        window_label(Some(seconds), fallback_label),
        used,
        reset,
        Some(seconds),
    ))
}

pub fn parse_meters(body: &Value) -> Option<Vec<Meter>> {
    let rate_limit = body
        .get("rate_limit")
        .or_else(|| body.get("rate_limits"))
        .unwrap_or(body);
    let mut meters = Vec::new();
    if let Some(window) = rate_limit.get("primary_window") {
        if let Some(meter) = parse_window(window, "primary", "5 小时", 5.0 * 3600.0, now_ms()) {
            meters.push(meter);
        }
    }
    if let Some(window) = rate_limit.get("secondary_window") {
        if let Some(meter) = parse_window(window, "secondary", "每周", 7.0 * 86400.0, now_ms()) {
            meters.push(meter);
        }
    }

    if let Some(credits) = body.get("credits") {
        let has_credits = credits
            .get("has_credits")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        if has_credits {
            if let Some(balance) = credits.get("balance").and_then(value_number) {
                meters.push(Meter::balance(
                    "credits",
                    "Credits",
                    balance,
                    None,
                    Some("额外额度余额".into()),
                ));
            }
        }
    }

    (!meters.is_empty()).then_some(meters)
}

pub async fn fetch(client: &Client, manual_token: Option<&str>) -> ProviderSnapshot {
    let Some(credential) = resolve_credential(manual_token).await else {
        return unconfigured("codex");
    };

    let mut headers = vec![
        ("Authorization", format!("Bearer {}", credential.token)),
        ("OpenAI-Beta", "responses=experimental".to_string()),
        ("originator", "codex_cli_rs".to_string()),
        ("User-Agent", "codex_cli_rs/0.50.0".to_string()),
    ];
    if let Some(account_id) = &credential.account_id {
        headers.push(("chatgpt-account-id", account_id.clone()));
    }

    let result: ProviderResult<Value> = request_json(client, Method::GET, USAGE_URL, headers, None).await;
    let body = match result {
        Ok(body) => body,
        Err(error) => {
            let message = if matches!(error.status, Some(401) | Some(403)) {
                format!("Codex 登录已过期，请打开 Codex CLI 重新登录。{}", error.message)
            } else {
                error.message
            };
            return error_snapshot("codex", Some(credential.source), message);
        }
    };

    match parse_meters(&body) {
        Some(meters) => {
            let plan = body
                .get("plan_type")
                .and_then(Value::as_str)
                .and_then(|value| map_plan(Some(value)))
                .or(credential.plan);
            ok_snapshot(
                "codex",
                Some(credential.source),
                plan,
                credential.account,
                meters,
                &["primary", "secondary"],
            )
        }
        None => error_snapshot(
            "codex",
            Some(credential.source),
            "Codex 接口未返回可识别的额度窗口",
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_primary_and_secondary_windows() {
        let body = json!({
            "plan_type": "plus",
            "rate_limit": {
                "allowed": true,
                "primary_window": {
                    "used_percent": 23.5,
                    "limit_window_seconds": 18000,
                    "reset_after_seconds": 3600,
                    "reset_at": 1798365600
                },
                "secondary_window": {
                    "used_percent": 44.0,
                    "limit_window_seconds": 604800,
                    "reset_at": 1800000000
                }
            },
            "credits": { "has_credits": false, "balance": null }
        });
        let meters = parse_meters(&body).unwrap();
        assert_eq!(meters.len(), 2);
        assert_eq!(meters[0].label, "5 小时");
        assert_eq!(meters[0].remaining_percent, Some(76.5));
        assert_eq!(meters[1].label, "每周");
        assert_eq!(meters[1].remaining_percent, Some(56.0));
        assert_eq!(meters[1].window_seconds, Some(604800.0));
        assert!(meters[0].resets_at.is_some());
    }

    #[test]
    fn includes_credit_balance_when_present() {
        let body = json!({
            "rate_limit": {
                "primary_window": { "used_percent": 10, "limit_window_seconds": 18000 }
            },
            "credits": { "has_credits": true, "balance": "12.50" }
        });
        let meters = parse_meters(&body).unwrap();
        assert_eq!(meters.len(), 2);
        assert_eq!(meters[1].kind, "balance");
        assert_eq!(meters[1].balance, Some(12.5));
    }

    #[test]
    fn maps_plan_names() {
        assert_eq!(map_plan(Some("plus")).as_deref(), Some("Plus"));
        assert_eq!(map_plan(Some("pro")).as_deref(), Some("Pro"));
        assert_eq!(map_plan(Some("edu")).as_deref(), Some("Edu"));
    }
}
