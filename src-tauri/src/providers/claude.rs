use reqwest::{Client, Method};
use serde_json::Value;

use super::credentials::{
    env_nonempty, expand_home, home_dir, read_json, read_text, run_command,
};
use super::http::{request_json, ProviderResult};
use super::{error_snapshot, ok_snapshot, unconfigured};
use crate::models::{Meter, ProviderSnapshot};
use crate::util::{timestamp_to_iso, value_number};

const USAGE_URL: &str = "https://api.anthropic.com/api/oauth/usage";

struct Credential {
    token: String,
    source: String,
    plan: Option<String>,
    account: Option<String>,
}

fn map_plan(subscription_type: Option<&str>, rate_limit_tier: Option<&str>) -> Option<String> {
    let tier = rate_limit_tier.unwrap_or("").to_lowercase();
    if tier.contains("max_20x") {
        return Some("Max 20x".into());
    }
    if tier.contains("max_5x") {
        return Some("Max 5x".into());
    }
    let subscription = subscription_type?.trim().to_lowercase();
    Some(match subscription.as_str() {
        "max" => {
            if tier.contains("20x") {
                "Max 20x".into()
            } else if tier.contains("5x") {
                "Max 5x".into()
            } else {
                "Max".into()
            }
        }
        "pro" => "Pro".into(),
        "team" => "Team".into(),
        "enterprise" => "Enterprise".into(),
        "free" => "Free".into(),
        other if !other.is_empty() => other.to_string(),
        _ => return None,
    })
}

fn claude_config_dir() -> std::path::PathBuf {
    env_nonempty("CLAUDE_CONFIG_DIR")
        .map(|value| expand_home(&value))
        .unwrap_or_else(|| home_dir().join(".claude"))
}

fn account_from_profile() -> Option<String> {
    let candidates = [
        claude_config_dir().join(".claude.json"),
        home_dir().join(".claude.json"),
    ];
    for path in candidates {
        if let Some(profile) = read_json(&path) {
            if let Some(email) = profile
                .pointer("/oauthAccount/emailAddress")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|value| !value.is_empty())
            {
                return Some(email.to_string());
            }
        }
    }
    None
}

fn plan_from_credentials(value: &Value) -> Option<String> {
    let subscription = value
        .get("subscriptionType")
        .and_then(Value::as_str);
    let tier = value
        .get("rateLimitTier")
        .and_then(Value::as_str);
    map_plan(subscription, tier)
}

fn token_from_credentials_value(value: &Value) -> Option<(String, Option<String>)> {
    let oauth = value.get("claudeAiOauth").unwrap_or(value);
    let token = oauth
        .get("accessToken")
        .or_else(|| oauth.get("access_token"))
        .and_then(Value::as_str)?
        .trim()
        .to_string();
    if token.is_empty() {
        return None;
    }
    Some((token, plan_from_credentials(oauth)))
}

async fn resolve_credential(manual_token: Option<&str>) -> Result<Option<Credential>, String> {
    if let Some(token) = manual_token.map(str::trim).filter(|token| !token.is_empty()) {
        return Ok(Some(Credential {
            token: token.to_string(),
            source: "手动令牌".into(),
            plan: None,
            account: account_from_profile(),
        }));
    }

    for name in ["CLAUDE_CODE_OAUTH_TOKEN", "ANTHROPIC_OAUTH_TOKEN"] {
        if let Some(token) = env_nonempty(name) {
            return Ok(Some(Credential {
                token,
                source: "环境变量".into(),
                plan: None,
                account: account_from_profile(),
            }));
        }
    }

    let credentials_path = claude_config_dir().join(".credentials.json");
    if let Some(text) = read_text(&credentials_path) {
        let value: Value = serde_json::from_str(&text)
            .map_err(|_| "Claude Code 凭据文件格式无法识别".to_string())?;
        if let Some((token, plan)) = token_from_credentials_value(&value) {
            return Ok(Some(Credential {
                token,
                source: "本机 Claude Code 登录".into(),
                plan,
                account: account_from_profile(),
            }));
        }
    }

    if cfg!(target_os = "macos") {
        let args = vec![
            "find-generic-password".to_string(),
            "-s".to_string(),
            "Claude Code-credentials".to_string(),
            "-w".to_string(),
        ];
        if let Some(output) = run_command("/usr/bin/security", &args, 2_500).await {
            if let Ok(value) = serde_json::from_str::<Value>(output.trim()) {
                if let Some((token, plan)) = token_from_credentials_value(&value) {
                    return Ok(Some(Credential {
                        token,
                        source: "本机 Claude Code 登录".into(),
                        plan,
                        account: account_from_profile(),
                    }));
                }
            }
        }
    }

    Ok(None)
}

fn meter_from_window(
    body: &Value,
    key: &str,
    id: &str,
    label: &str,
    window_seconds: f64,
) -> Option<Meter> {
    let window = body.get(key)?;
    if window.is_null() || !window.is_object() {
        return None;
    }
    let used = window
        .get("utilization")
        .or_else(|| window.get("used_percent"))
        .and_then(value_number)?;
    let reset = ["resets_at", "resetsAt"]
        .iter()
        .find_map(|name| window.get(*name).and_then(timestamp_to_iso));
    Some(Meter::percent(
        id,
        label,
        used,
        reset,
        Some(window_seconds),
    ))
}

pub fn parse_meters(body: &Value) -> Option<Vec<Meter>> {
    let mut meters = Vec::new();
    for (key, id, label, window) in [
        ("five_hour", "five_hour", "5 小时", 5.0 * 3600.0),
        ("seven_day", "weekly", "每周", 7.0 * 86400.0),
        ("seven_day_sonnet", "weekly-sonnet", "每周 · Sonnet", 7.0 * 86400.0),
        ("seven_day_opus", "weekly-opus", "每周 · Opus", 7.0 * 86400.0),
    ] {
        if let Some(meter) = meter_from_window(body, key, id, label, window) {
            meters.push(meter);
        }
    }
    (!meters.is_empty()).then_some(meters)
}

pub async fn fetch(client: &Client, manual_token: Option<&str>) -> ProviderSnapshot {
    let credential = match resolve_credential(manual_token).await {
        Ok(Some(credential)) => credential,
        Ok(None) => return unconfigured("claude"),
        Err(message) => return error_snapshot("claude", None, message),
    };

    let headers = vec![
        ("Authorization", format!("Bearer {}", credential.token)),
        ("anthropic-beta", "oauth-2025-04-20".to_string()),
        ("anthropic-version", "2023-06-01".to_string()),
        ("Content-Type", "application/json".to_string()),
        ("User-Agent", "claude-code/2.1.0".to_string()),
    ];
    let result: ProviderResult<Value> = request_json(client, Method::GET, USAGE_URL, headers, None).await;
    let body = match result {
        Ok(body) => body,
        Err(error) => {
            let message = if matches!(error.status, Some(401) | Some(403)) {
                format!("Claude Code 登录已过期或令牌无效，请重新运行 claude 登录。{}", error.message)
            } else {
                error.message
            };
            return error_snapshot("claude", Some(credential.source), message);
        }
    };

    match parse_meters(&body) {
        Some(meters) => ok_snapshot(
            "claude",
            Some(credential.source),
            credential.plan,
            credential.account,
            meters,
            &["five_hour", "weekly"],
        ),
        None => error_snapshot(
            "claude",
            Some(credential.source),
            "Claude 接口未返回可识别的额度窗口",
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_five_hour_and_weekly_windows() {
        let body = json!({
            "five_hour": { "utilization": 58.0, "resets_at": "2026-12-27T12:00:00.000Z" },
            "seven_day": { "utilization": 67.5, "resets_at": "2027-01-01T00:00:00Z" },
            "seven_day_opus": null
        });
        let meters = parse_meters(&body).unwrap();
        assert_eq!(meters.len(), 2);
        assert_eq!(meters[0].id, "five_hour");
        assert_eq!(meters[0].used_percent, Some(58.0));
        assert_eq!(meters[0].remaining_percent, Some(42.0));
        assert_eq!(meters[0].resets_at.as_deref(), Some("2026-12-27T12:00:00.000Z"));
        assert_eq!(meters[1].id, "weekly");
        assert_eq!(meters[1].remaining_percent, Some(32.5));
    }

    #[test]
    fn ignores_null_windows_and_clamps_values() {
        let body = json!({
            "five_hour": { "utilization": 140, "resets_at": null },
            "seven_day": null
        });
        let meters = parse_meters(&body).unwrap();
        assert_eq!(meters.len(), 1);
        assert_eq!(meters[0].used_percent, Some(100.0));
        assert_eq!(meters[0].remaining_percent, Some(0.0));
    }

    #[test]
    fn maps_claude_plans() {
        assert_eq!(map_plan(Some("max"), Some("default_claude_max_20x")).as_deref(), Some("Max 20x"));
        assert_eq!(map_plan(Some("max"), Some("default_claude_max_5x")).as_deref(), Some("Max 5x"));
        assert_eq!(map_plan(Some("pro"), None).as_deref(), Some("Pro"));
        assert_eq!(map_plan(None, None), None);
    }
}
