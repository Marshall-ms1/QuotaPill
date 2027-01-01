use std::path::PathBuf;

use reqwest::{Client, Method};
use serde_json::Value;

use super::credentials::{
    app_data_dir, env_nonempty, home_dir, read_json, xdg_data_home, xdg_config_home,
};
use super::http::{request_json, ProviderResult};
use super::{
    apply_account_identity, error_snapshot, ok_snapshot, unconfigured_instance,
};
use crate::catalog;
use crate::models::{Meter, ProviderSnapshot};
use crate::util::{timestamp_to_iso, value_number};

const USAGE_URL: &str = "https://opencode.ai/zen/go/v1/usage";

struct Credential {
    token: String,
    source: String,
}

fn auth_file_paths() -> Vec<PathBuf> {
    let home = home_dir();
    let mut paths = vec![
        xdg_data_home().join("opencode").join("auth.json"),
        home.join(".local")
            .join("share")
            .join("opencode")
            .join("auth.json"),
        xdg_config_home().join("opencode").join("auth.json"),
    ];
    if cfg!(target_os = "macos") {
        paths.push(
            home.join("Library")
                .join("Application Support")
                .join("opencode")
                .join("auth.json"),
        );
    }
    if cfg!(target_os = "windows") {
        paths.push(app_data_dir().join("opencode").join("auth.json"));
    }
    paths
}

fn key_from_auth(value: &Value) -> Option<String> {
    let entry = value.get("opencode-go")?;
    let kind = entry.get("type").and_then(Value::as_str);
    if kind.is_some() && kind != Some("api") {
        return None;
    }
    entry
        .get("key")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

fn resolve_manual_or_auto(
    account_id: &str,
    manual_token: Option<&str>,
) -> Option<Credential> {
    if let Some(token) = manual_token.map(str::trim).filter(|token| !token.is_empty()) {
        return Some(Credential {
            token: token.to_string(),
            source: "手动令牌".into(),
        });
    }
    // Extra accounts only ever use their own stored token; auto-reading the
    // local auth.json would silently duplicate the default account.
    if catalog::opencode_account_index(account_id).unwrap_or(0) > 0 {
        return None;
    }
    if let Some(token) = env_nonempty("OPENCODE_API_KEY") {
        return Some(Credential {
            token,
            source: "环境变量".into(),
        });
    }
    if let Some(content) = env_nonempty("OPENCODE_AUTH_CONTENT") {
        if let Ok(value) = serde_json::from_str::<Value>(&content) {
            if let Some(token) = key_from_auth(&value) {
                return Some(Credential {
                    token,
                    source: "环境变量".into(),
                });
            }
        }
    }
    for path in auth_file_paths() {
        if let Some(value) = read_json(&path) {
            if let Some(token) = key_from_auth(&value) {
                return Some(Credential {
                    token,
                    source: "本机 OpenCode Go 登录".into(),
                });
            }
        }
    }
    None
}

fn parse_window(usage: &Value, key: &str) -> Option<Meter> {
    let entry = usage.get(key)?;
    if !entry.is_object() {
        return None;
    }
    let used = entry
        .get("percent")
        .or_else(|| entry.get("usedPercent"))
        .or_else(|| entry.get("used_percent"))
        .and_then(value_number)?;
    let reset = ["resetsAt", "resets_at"]
        .iter()
        .find_map(|name| entry.get(*name).and_then(timestamp_to_iso));
    let (id, label, window) = match key {
        "rolling" => ("rolling", "5 小时", 5.0 * 3600.0),
        "weekly" => ("weekly", "每周", 7.0 * 86400.0),
        "monthly" => ("monthly", "月度", 30.0 * 86400.0),
        other => (other, "额度", 0.0),
    };
    Some(Meter::percent(
        id,
        label,
        used,
        reset,
        (window > 0.0).then_some(window),
    ))
}

pub fn parse_meters(body: &Value) -> Option<Vec<Meter>> {
    let usage = body.get("usage").unwrap_or(body);
    let mut meters = Vec::new();
    for key in ["rolling", "weekly", "monthly"] {
        if let Some(meter) = parse_window(usage, key) {
            meters.push(meter);
        }
    }
    (!meters.is_empty()).then_some(meters)
}

pub async fn fetch_account(
    client: &Client,
    account_id: &str,
    label: Option<&str>,
    manual_token: Option<&str>,
) -> ProviderSnapshot {
    let Some(credential) = resolve_manual_or_auto(account_id, manual_token) else {
        return unconfigured_instance(account_id, label);
    };

    let headers = vec![("Authorization", format!("Bearer {}", credential.token))];
    let result: ProviderResult<Value> =
        request_json(client, Method::GET, USAGE_URL, headers, None).await;
    let body = match result {
        Ok(body) => body,
        Err(error) => {
            let message = match error.status {
                Some(401) => format!("OpenCode Go API Key 无效或已过期。{}", error.message),
                Some(403) => format!(
                    "当前密钥没有 OpenCode Go 订阅，或使用了 Zen 密钥而不是 Go 密钥。{}",
                    error.message
                ),
                _ => error.message,
            };
            let mut snapshot = error_snapshot(account_id, Some(credential.source), message);
            apply_account_identity(&mut snapshot, label);
            return snapshot;
        }
    };

    match parse_meters(&body) {
        Some(meters) => {
            let mut snapshot = ok_snapshot(
                account_id,
                Some(credential.source),
                None,
                None,
                meters,
                &["rolling", "weekly", "monthly"],
            );
            apply_account_identity(&mut snapshot, label);
            snapshot
        }
        None => {
            let mut snapshot = error_snapshot(
                account_id,
                Some(credential.source),
                "OpenCode Go 接口未返回可识别的额度窗口",
            );
            apply_account_identity(&mut snapshot, label);
            snapshot
        }
    }
}

pub async fn fetch(client: &Client, manual_token: Option<&str>) -> ProviderSnapshot {
    fetch_account(client, catalog::OPENCODE_BASE_ID, None, manual_token).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_three_go_windows() {
        let body = json!({
            "usage": {
                "rolling": { "percent": 17, "resetsAt": "2026-12-27T13:00:00.000Z" },
                "weekly": { "percent": 31.5, "resetsAt": "2027-01-01T00:00:00.000Z" },
                "monthly": { "percent": 24, "resetsAt": "2027-01-24T00:00:00.000Z" }
            }
        });
        let meters = parse_meters(&body).unwrap();
        assert_eq!(meters.len(), 3);
        assert_eq!(meters[0].id, "rolling");
        assert_eq!(meters[0].remaining_percent, Some(83.0));
        assert_eq!(meters[1].id, "weekly");
        assert_eq!(meters[2].id, "monthly");
        assert_eq!(meters[2].window_seconds, Some(30.0 * 86400.0));
    }

    #[test]
    fn reads_opencode_go_key_from_auth_fixture() {
        let auth = json!({
            "opencode-go": { "type": "api", "key": "go-key" },
            "opencode": { "type": "api", "key": "zen-key" }
        });
        assert_eq!(key_from_auth(&auth).as_deref(), Some("go-key"));
        assert!(key_from_auth(&json!({ "opencode": { "type": "api", "key": "x" } })).is_none());
    }

    #[test]
    fn extra_accounts_never_fall_back_to_local_auto_login() {
        assert!(resolve_manual_or_auto("opencode-go-2", None).is_none());
        let manual = resolve_manual_or_auto("opencode-go-2", Some("  oc_sk_test  "))
            .expect("manual token should resolve");
        assert_eq!(manual.token, "oc_sk_test");
        assert_eq!(manual.source, "手动令牌");
        assert!(resolve_manual_or_auto(catalog::OPENCODE_BASE_ID, Some("key")).is_some());
    }
}
