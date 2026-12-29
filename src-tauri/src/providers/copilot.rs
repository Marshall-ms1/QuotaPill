use std::path::PathBuf;

use reqwest::{Client, Method};
use serde_json::Value;

use super::credentials::{
    app_data_dir, env_nonempty, home_dir, read_json, read_secret_service_secret, read_text,
    run_command, xdg_config_home,
};
use super::http::{request_json, ProviderResult};
use super::{error_snapshot, ok_snapshot, unconfigured};
use crate::models::{Meter, ProviderSnapshot};
use crate::util::{timestamp_to_iso, title_case, value_number};

const USAGE_URL: &str = "https://api.github.com/copilot_internal/user";

struct Credential {
    token: String,
    source: String,
}

fn strip_quotes(value: &str) -> String {
    value
        .trim()
        .trim_matches(|character| character == '"' || character == '\'')
        .to_string()
}

fn token_from_sign_in_file(path: &PathBuf) -> Option<String> {
    let value = read_json(path)?;
    let object = value.as_object()?;
    let mut fallback = None;
    for (host, entry) in object {
        let token = entry
            .get("oauth_token")
            .or_else(|| entry.get("oauthToken"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string);
        if let Some(token) = token {
            if host == "github.com" {
                return Some(token);
            }
            fallback.get_or_insert(token);
        }
    }
    fallback
}

fn token_from_gh_hosts(text: &str) -> Option<String> {
    let mut in_github = false;
    for line in text.lines() {
        let trimmed = line.trim();
        if !line.starts_with(' ') && !line.starts_with('\t') && trimmed.ends_with(':') {
            in_github = trimmed.trim_end_matches(':').trim() == "github.com";
            continue;
        }
        if in_github {
            if let Some(rest) = trimmed.strip_prefix("oauth_token:") {
                let token = strip_quotes(rest);
                if !token.is_empty() {
                    return Some(token);
                }
            }
        }
    }
    None
}

fn gh_hosts_paths() -> Vec<PathBuf> {
    let mut paths = vec![xdg_config_home().join("gh").join("hosts.yml")];
    if cfg!(target_os = "windows") {
        paths.push(app_data_dir().join("GitHub CLI").join("hosts.yml"));
    }
    paths.push(home_dir().join(".config").join("gh").join("hosts.yml"));
    paths
}

fn copilot_sign_in_paths() -> Vec<PathBuf> {
    let base = xdg_config_home().join("github-copilot");
    let home_base = home_dir().join(".config").join("github-copilot");
    let mut paths = Vec::new();
    for directory in [base, home_base] {
        paths.push(directory.join("apps.json"));
        paths.push(directory.join("hosts.json"));
    }
    if cfg!(target_os = "windows") {
        let local = app_data_dir().join("github-copilot");
        paths.push(local.join("apps.json"));
        paths.push(local.join("hosts.json"));
    }
    paths
}

fn looks_like_github_token(token: &str) -> bool {
    ["gho_", "ghu_", "github_pat_", "ghp_"]
        .iter()
        .any(|prefix| token.starts_with(prefix))
}

async fn resolve_credential(manual_token: Option<&str>) -> Option<Credential> {
    if let Some(token) = manual_token.map(str::trim).filter(|token| !token.is_empty()) {
        return Some(Credential {
            token: token.to_string(),
            source: "手动令牌".into(),
        });
    }
    for name in ["COPILOT_GITHUB_TOKEN", "GH_TOKEN", "GITHUB_TOKEN"] {
        if let Some(token) = env_nonempty(name) {
            return Some(Credential {
                token,
                source: "环境变量".into(),
            });
        }
    }
    for path in copilot_sign_in_paths() {
        if let Some(token) = token_from_sign_in_file(&path) {
            return Some(Credential {
                token,
                source: "GitHub Copilot 本机登录".into(),
            });
        }
    }
    for path in gh_hosts_paths() {
        if let Some(text) = read_text(&path) {
            if let Some(token) = token_from_gh_hosts(&text) {
                return Some(Credential {
                    token,
                    source: "GitHub CLI 登录".into(),
                });
            }
        }
    }
    // On desktops where gh stores its OAuth token in the system keyring,
    // hosts.yml has no token. Let gh itself read it without ever logging it.
    let args = vec![
        "auth".to_string(),
        "token".to_string(),
        "--hostname".to_string(),
        "github.com".to_string(),
    ];
    if let Some(token) = run_command("gh", &args, 2_500)
        .await
        .map(|output| strip_quotes(output.trim()))
        .filter(|token| !token.is_empty() && !token.contains(char::is_whitespace))
    {
        return Some(Credential {
            token,
            source: "GitHub CLI 登录".into(),
        });
    }
    // The GitHub Copilot app and Copilot CLI store their OAuth token in the
    // desktop credential store (Secret Service on Linux). This is separate
    // from the legacy github-copilot JSON files and from the gh CLI.
    if let Some(token) = read_secret_service_secret(
        &[("service", "github-copilot-app")],
        "github-copilot",
    )
    .await
    .map(|value| strip_quotes(&value))
    .filter(|token| looks_like_github_token(token))
    {
        return Some(Credential {
            token,
            source: "GitHub Copilot 本机登录".into(),
        });
    }
    None
}

fn snapshot_label(key: &str, credits: bool) -> String {
    match key {
        "premium_interactions" => {
            if credits {
                "Premium 额度".into()
            } else {
                "Premium 请求".into()
            }
        }
        "chat" => "Chat".into(),
        "completions" => "Completions".into(),
        other => title_case(other),
    }
}

fn meter_used_from_snapshot(item: &Value) -> Option<(f64, f64, Option<f64>, Option<f64>)> {
    let cap = item.get("entitlement").and_then(value_number);
    let remaining = item
        .get("remaining")
        .or_else(|| item.get("quota_remaining"))
        .and_then(value_number);
    let left_percent = item
        .get("percent_remaining")
        .and_then(value_number)
        .or_else(|| {
            cap.filter(|cap| *cap > 0.0)
                .zip(remaining)
                .map(|(cap, left)| left / cap * 100.0)
        })?;
    let used = 100.0 - left_percent;
    let amounts = cap.zip(remaining).map(|(cap, left)| {
        let used = (cap - left).max(0.0);
        (used, cap)
    });
    Some((
        used,
        left_percent,
        amounts.map(|(used, _)| used),
        amounts.map(|(_, cap)| cap),
    ))
}

/// Returns (meters, saw_unlimited). None when the response has no quota shape.
pub fn parse_meters(body: &Value) -> Option<Vec<Meter>> {
    let usage = body
        .get("token_based_billing")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let default_reset = body
        .get("quota_reset_date_utc")
        .or_else(|| body.get("quota_reset_date"))
        .and_then(timestamp_to_iso);
    let mut meters = Vec::new();
    let mut saw_unlimited = false;
    let mut seen = Vec::new();

    if let Some(snapshots) = body.get("quota_snapshots").and_then(Value::as_object) {
        let mut ordered = vec!["premium_interactions", "chat", "completions"];
        for key in snapshots.keys() {
            if !ordered.contains(&key.as_str()) {
                ordered.push(key.as_str());
            }
        }
        if snapshots.contains_key("premium_models") && !snapshots.contains_key("premium_interactions") {
            ordered.insert(0, "premium_models");
        }
        for key in ordered {
            if seen.contains(&key) {
                continue;
            }
            seen.push(key);
            let item = match key {
                "premium_interactions" => snapshots
                    .get("premium_interactions")
                    .or_else(|| snapshots.get("premium_models")),
                other => snapshots.get(other),
            };
            let Some(item) = item else {
                continue;
            };
            if item.get("unlimited").and_then(Value::as_bool) == Some(true) {
                saw_unlimited = true;
                continue;
            }
            let Some((used_percent, _left, used, limit)) = meter_used_from_snapshot(item) else {
                continue;
            };
            let credits = usage
                || item
                    .get("token_based_billing")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
            let reset = ["quota_reset_at", "resets_at"]
                .iter()
                .find_map(|name| item.get(*name).and_then(timestamp_to_iso))
                .or_else(|| default_reset.clone());
            let normalized_key = if key == "premium_models" {
                "premium_interactions"
            } else {
                key
            };
            let mut meter = Meter::percent(
                normalized_key,
                snapshot_label(normalized_key, credits),
                used_percent,
                reset,
                None,
            );
            if let (Some(used), Some(limit)) = (used, limit) {
                meter = meter.with_amounts(used, limit, if credits { "credits" } else { "requests" });
            }
            if credits {
                meter = meter.with_note("按 AI Credits 计费");
            }
            meters.push(meter);
        }
    }

    if meters.is_empty() {
        if let Some(limited) = body.get("limited_user_quotas").and_then(Value::as_object) {
            let monthly = body.get("monthly_quotas").and_then(Value::as_object);
            let reset = body
                .get("limited_user_reset_date")
                .and_then(timestamp_to_iso);
            for (key, left_value) in limited {
                let Some(left) = value_number(left_value) else {
                    continue;
                };
                let Some(cap) = monthly
                    .and_then(|monthly| monthly.get(key))
                    .and_then(value_number)
                    .filter(|cap| *cap > 0.0)
                else {
                    continue;
                };
                let used_percent = 100.0 - left / cap * 100.0;
                let credits = usage
                    && body
                        .get("access_type_sku")
                        .and_then(Value::as_str)
                        == Some("free_limited_copilot")
                    && key == "chat";
                let mut meter = Meter::percent(
                    key,
                    snapshot_label(key, credits),
                    used_percent,
                    reset.clone(),
                    None,
                );
                meter = meter.with_amounts((cap - left).max(0.0), cap, if credits { "credits" } else { "requests" });
                meters.push(meter);
            }
        }
    }

    if meters.is_empty() {
        if saw_unlimited {
            meters.push(Meter::unlimited("unlimited", "Copilot 额度"));
        } else {
            return None;
        }
    }
    Some(meters)
}

fn map_plan(body: &Value) -> Option<String> {
    let sku = body
        .get("access_type_sku")
        .and_then(Value::as_str)
        .map(|value| value.trim().to_lowercase())
        .filter(|value| !value.is_empty());
    if let Some(sku) = sku {
        let plan = match sku.as_str() {
            "free_limited_copilot" => Some("Free"),
            "monthly_subscriber_quota" | "yearly_subscriber_quota" => Some("Pro"),
            "plus_monthly_subscriber_quota" | "plus_yearly_subscriber_quota" => Some("Pro+"),
            "max_monthly_subscriber_quota" | "max_yearly_subscriber_quota" => Some("Max"),
            "copilot_for_business_seat_quota" => Some("Business"),
            "copilot_enterprise_seat_quota" => Some("Enterprise"),
            _ => None,
        };
        if let Some(plan) = plan {
            return Some(plan.into());
        }
        return Some(title_case(&sku));
    }
    body.get("copilot_plan")
        .and_then(Value::as_str)
        .map(title_case)
}

pub async fn fetch(client: &Client, manual_token: Option<&str>) -> ProviderSnapshot {
    let Some(credential) = resolve_credential(manual_token).await else {
        return unconfigured("copilot");
    };

    let call = |scheme: &'static str| {
        let headers = vec![
            ("Authorization", format!("{scheme} {}", credential.token)),
            ("X-GitHub-Api-Version", "2022-11-28".to_string()),
            ("User-Agent", "QuotaPill-HUD".to_string()),
        ];
        request_json(client, Method::GET, USAGE_URL, headers, None)
    };
    let result: ProviderResult<Value> = match call("Bearer").await {
        Err(error) if error.status == Some(401) => call("token").await,
        other => other,
    };
    let body = match result {
        Ok(body) => body,
        Err(error) => {
            let message = match error.status {
                Some(401) => format!(
                    "GitHub 令牌无效或已过期，请重新运行 gh auth login 或粘贴新的令牌。{}",
                    error.message
                ),
                Some(403) => format!(
                    "GitHub 令牌没有读取 Copilot 额度的权限，请确认账号已开通 Copilot，并为令牌授予相应权限。{}",
                    error.message
                ),
                Some(404) => format!(
                    "当前 GitHub 账号未开通 Copilot，或额度接口不可用。{}",
                    error.message
                ),
                _ => error.message,
            };
            return error_snapshot("copilot", Some(credential.source), message);
        }
    };

    match parse_meters(&body) {
        Some(meters) => {
            let account = body
                .get("login")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(str::to_string);
            ok_snapshot(
                "copilot",
                Some(credential.source),
                map_plan(&body),
                account,
                meters,
                &["premium_interactions", "chat", "completions"],
            )
        }
        None => error_snapshot(
            "copilot",
            Some(credential.source),
            "GitHub Copilot 接口未返回可识别的额度数据",
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_premium_chat_and_completions() {
        let body = json!({
            "login": "octocat",
            "access_type_sku": "monthly_subscriber_quota",
            "copilot_plan": "individual",
            "quota_reset_date": "2027-01-01",
            "quota_snapshots": {
                "premium_interactions": {
                    "entitlement": 300,
                    "remaining": 135,
                    "percent_remaining": 45.0,
                    "quota_reset_at": 1798761600
                },
                "chat": {
                    "entitlement": 0,
                    "remaining": 0,
                    "unlimited": true
                },
                "completions": {
                    "entitlement": 4000,
                    "remaining": 1000,
                    "percent_remaining": 25
                }
            }
        });
        let meters = parse_meters(&body).unwrap();
        assert_eq!(meters.len(), 2);
        assert_eq!(meters[0].id, "premium_interactions");
        assert_eq!(meters[0].remaining_percent, Some(45.0));
        assert_eq!(meters[0].limit, Some(300.0));
        assert_eq!(meters[0].unit.as_deref(), Some("requests"));
        assert_eq!(meters[1].id, "completions");
        assert_eq!(meters[1].remaining_percent, Some(25.0));
        assert_eq!(map_plan(&body).as_deref(), Some("Pro"));
    }

    #[test]
    fn recognizes_github_token_formats() {
        assert!(looks_like_github_token("gho_abcdef"));
        assert!(looks_like_github_token("ghu_abcdef"));
        assert!(looks_like_github_token("github_pat_abcdef"));
        assert!(looks_like_github_token("ghp_abcdef"));
        assert!(!looks_like_github_token("not-a-token"));
        assert!(!looks_like_github_token(""));
    }

    #[test]
    fn falls_back_to_limited_user_quotas() {
        let body = json!({
            "limited_user_quotas": { "chat": 40, "completions": 10 },
            "monthly_quotas": { "chat": 100, "completions": 50 },
            "limited_user_reset_date": "2027-01-01"
        });
        let meters = parse_meters(&body).unwrap();
        assert_eq!(meters.len(), 2);
        assert!((meters[0].used_percent.unwrap() - 60.0).abs() < 0.01);
        assert!((meters[1].used_percent.unwrap() - 80.0).abs() < 0.01);
    }

    #[test]
    fn emits_unlimited_meter_when_every_window_is_unlimited() {
        let body = json!({
            "quota_snapshots": { "chat": { "unlimited": true } }
        });
        let meters = parse_meters(&body).unwrap();
        assert_eq!(meters.len(), 1);
        assert!(meters[0].unlimited);
    }

    #[test]
    fn parses_gh_hosts_yaml() {
        let yaml = "github.com:\n    oauth_token: gho_abc123\n    user: octocat\n    git_protocol: https\n";
        assert_eq!(token_from_gh_hosts(yaml).as_deref(), Some("gho_abc123"));
    }
}
