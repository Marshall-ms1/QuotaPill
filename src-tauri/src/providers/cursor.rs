use std::path::PathBuf;

use reqwest::{Client, Method};
use rusqlite::{Connection, OpenFlags};
use serde_json::{json, Value};

use super::credentials::{
    app_data_dir, env_nonempty, home_dir, read_json, xdg_config_home,
};
use super::cursor_token::{decrypt_cursor_token, read_cursor_cli_keyring_token};
use super::http::{request_json, ProviderResult};
use super::{error_snapshot, ok_snapshot, unconfigured};
use crate::models::{Meter, ProviderSnapshot};
use crate::util::{
    is_jwt, jwt_is_expired, now_ms, parse_jwt_payload, timestamp_to_iso, title_case, value_number,
};

const USAGE_URL: &str = "https://api2.cursor.sh/aiserver.v1.DashboardService/GetCurrentPeriodUsage";
const SEALED_PREFIX: &str = "cursor-safe-storage:";

struct Credential {
    token: String,
    source: String,
    plan: Option<String>,
    account: Option<String>,
}

fn map_plan(raw: &str) -> Option<String> {
    let value = raw.trim();
    if value.is_empty() {
        return None;
    }
    Some(match value.to_lowercase().as_str() {
        "pro" => "Pro".into(),
        "pro_plus" | "proplus" | "pro-plus" => "Pro+".into(),
        "ultra" | "unified_ultra" => "Ultra".into(),
        "free" => "Free".into(),
        "team" => "Team".into(),
        "business" => "Business".into(),
        "enterprise" => "Enterprise".into(),
        "plus" => "Plus".into(),
        "premium" => "Premium".into(),
        "super" => "Super".into(),
        _ => title_case(value),
    })
}

fn auth_json_paths() -> Vec<PathBuf> {
    let home = home_dir();
    let mut paths = Vec::new();
    paths.push(xdg_config_home().join("cursor").join("auth.json"));
    paths.push(xdg_config_home().join("Cursor").join("auth.json"));
    paths.push(home.join(".cursor").join("auth.json"));
    if cfg!(target_os = "macos") {
        paths.push(
            home.join("Library")
                .join("Application Support")
                .join("Cursor")
                .join("auth.json"),
        );
    }
    if cfg!(target_os = "windows") {
        paths.push(app_data_dir().join("Cursor").join("auth.json"));
        paths.push(app_data_dir().join("cursor").join("auth.json"));
    }
    paths
}

fn state_db_paths() -> Vec<PathBuf> {
    let home = home_dir();
    let mut paths = Vec::new();
    paths.push(
        xdg_config_home()
            .join("Cursor")
            .join("User")
            .join("globalStorage")
            .join("state.vscdb"),
    );
    paths.push(
        xdg_config_home()
            .join("cursor")
            .join("User")
            .join("globalStorage")
            .join("state.vscdb"),
    );
    if cfg!(target_os = "macos") {
        paths.push(
            home.join("Library")
                .join("Application Support")
                .join("Cursor")
                .join("User")
                .join("globalStorage")
                .join("state.vscdb"),
        );
    }
    if cfg!(target_os = "windows") {
        paths.push(
            app_data_dir()
                .join("Cursor")
                .join("User")
                .join("globalStorage")
                .join("state.vscdb"),
        );
    }
    paths
}

fn email_from_token(token: &str) -> Option<String> {
    parse_jwt_payload(token)?
        .get("email")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

fn token_string(value: &Value) -> Option<String> {
    value
        .get("accessToken")
        .or_else(|| value.get("access_token"))
        .or_else(|| value.get("token"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|token| !token.is_empty())
        .map(str::to_string)
}

fn validate_token(token: &str, source: &str) -> Result<(), String> {
    if !is_jwt(token) || parse_jwt_payload(token).is_none() {
        return Err(format!("{source}中的 Cursor 访问令牌格式无法识别"));
    }
    if jwt_is_expired(token, now_ms()) {
        return Err("Cursor 登录已过期，请重新登录 Cursor 或粘贴新的访问令牌。".into());
    }
    Ok(())
}

fn credential_from_token(
    token: String,
    source: &str,
    plan: Option<String>,
    account: Option<String>,
) -> Result<Credential, String> {
    validate_token(&token, source)?;
    Ok(Credential {
        account: account.or_else(|| email_from_token(&token)),
        token,
        source: source.to_string(),
        plan,
    })
}

async fn read_state_db(path: &PathBuf) -> Result<Option<Credential>, String> {
    if !path.is_file() {
        return Ok(None);
    }
    // rusqlite's connection is not Sync, so read everything we need inside a
    // block and drop the connection before the first await.
    let (stored, plan, account) = {
        let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
        let connection = match Connection::open_with_flags(path, flags) {
            Ok(connection) => connection,
            Err(_) => return Ok(None),
        };
        let read = |key: &str| -> Option<String> {
            connection
                .query_row(
                    "SELECT value FROM ItemTable WHERE key = ?1",
                    [key],
                    |row| row.get::<_, String>(0),
                )
                .ok()
                .map(|value| value.trim().to_string())
                .filter(|value| !value.is_empty())
        };
        let Some(stored) = read("cursorAuth/accessToken") else {
            return Ok(None);
        };
        let plan = read("cursorAuth/stripeMembershipType")
            .or_else(|| read("cursorAuth/cachedMembershipType"))
            .and_then(|value| map_plan(&value));
        let account = read("cursorAuth/cachedEmail");
        (stored, plan, account)
    };
    let token = if stored.starts_with(SEALED_PREFIX) {
        match decrypt_cursor_token(&stored).await {
            Some(token) => token,
            None => {
                return Err(
                    "Cursor 桌面端的登录令牌已加密，但无法从系统钥匙串解锁。请确认钥匙串已解锁，或在设置中粘贴 Cursor 访问令牌。"
                        .into(),
                )
            }
        }
    } else {
        stored
    };
    credential_from_token(token, "本机 Cursor 登录", plan, account).map(Some)
}

async fn resolve_credential(manual_token: Option<&str>) -> Result<Option<Credential>, String> {
    if let Some(token) = manual_token.map(str::trim).filter(|token| !token.is_empty()) {
        return credential_from_token(token.to_string(), "手动令牌", None, None).map(Some);
    }
    for name in ["CURSOR_AUTH_TOKEN", "CURSOR_ACCESS_TOKEN"] {
        if let Some(token) = env_nonempty(name) {
            return credential_from_token(token, "环境变量", None, None).map(Some);
        }
    }

    let mut saw_cli_marker = false;
    for path in auth_json_paths() {
        let Some(value) = read_json(&path) else {
            continue;
        };
        if value.get("storedIn").and_then(Value::as_str) == Some("os-secret-store") {
            saw_cli_marker = true;
            continue;
        }
        if let Some(token) = token_string(&value) {
            let plan = value
                .get("membershipType")
                .or_else(|| value.get("plan"))
                .and_then(Value::as_str)
                .and_then(map_plan);
            let account = value
                .get("email")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(str::to_string);
            return credential_from_token(token, "本机 Cursor CLI 登录", plan, account).map(Some);
        }
    }

    if saw_cli_marker {
        if let Some(cli) = read_cursor_cli_keyring_token().await {
            return credential_from_token(
                cli.access_token,
                "本机 Cursor CLI 登录",
                cli.plan.as_deref().and_then(map_plan),
                cli.email,
            )
            .map(Some);
        }
    }

    for path in state_db_paths() {
        match read_state_db(&path).await {
            Ok(Some(credential)) => return Ok(Some(credential)),
            Ok(None) => {}
            Err(message) => return Err(message),
        }
    }
    Ok(None)
}

fn share(plan: &Value, spend_key: &str, limit_key: &str) -> Option<f64> {
    let limit = value_number(plan.get(limit_key)?)?;
    if limit <= 0.0 {
        return None;
    }
    let spent = plan.get(spend_key).and_then(value_number).unwrap_or(0.0);
    Some((spent / limit * 100.0).clamp(0.0, 100.0))
}

pub fn parse_meters(body: &Value) -> Option<Vec<Meter>> {
    let plan = body.get("planUsage")?;
    if !plan.is_object() {
        return None;
    }
    let reset = body
        .get("billingCycleEnd")
        .or_else(|| body.get("billing_cycle_end"))
        .and_then(timestamp_to_iso);
    let window_seconds = match (
        body.get("billingCycleStart").and_then(value_number),
        body.get("billingCycleEnd").and_then(value_number),
    ) {
        (Some(start), Some(end)) if end > start => Some((end - start) / 1000.0),
        _ => None,
    };
    let total = plan
        .get("totalPercentUsed")
        .and_then(value_number)
        .or_else(|| share(plan, "totalSpend", "limit"));
    let auto = plan
        .get("autoPercentUsed")
        .and_then(value_number)
        .or_else(|| share(plan, "autoSpend", "autoLimit"));
    let api = plan
        .get("apiPercentUsed")
        .and_then(value_number)
        .or_else(|| share(plan, "apiSpend", "apiLimit"));

    let mut meters = Vec::new();
    for (id, label, value) in [
        ("included", "月度额度", total),
        ("auto", "Auto 模型", auto),
        ("api", "API 模型", api),
    ] {
        if let Some(value) = value {
            meters.push(Meter::percent(
                id,
                label,
                value,
                reset.clone(),
                window_seconds,
            ));
        }
    }
    (!meters.is_empty()).then_some(meters)
}

pub async fn fetch(client: &Client, manual_token: Option<&str>) -> ProviderSnapshot {
    let credential = match resolve_credential(manual_token).await {
        Ok(Some(credential)) => credential,
        Ok(None) => return unconfigured("cursor"),
        Err(message) => return error_snapshot("cursor", Some("本机 Cursor 登录".into()), message),
    };

    let headers = vec![
        ("Authorization", format!("Bearer {}", credential.token)),
        ("Connect-Protocol-Version", "1".to_string()),
        ("x-cursor-client-type", "cli".to_string()),
        ("Content-Type", "application/json".to_string()),
    ];
    let result: ProviderResult<Value> = request_json(
        client,
        Method::POST,
        USAGE_URL,
        headers,
        Some(json!({})),
    )
    .await;
    let body = match result {
        Ok(body) => body,
        Err(error) => {
            let message = if matches!(error.status, Some(401) | Some(403)) {
                format!("Cursor 登录已失效，或无权读取额度。请在 Cursor 中重新登录，或在设置中粘贴新的访问令牌。{}", error.message)
            } else {
                error.message
            };
            return error_snapshot("cursor", Some(credential.source), message);
        }
    };

    match parse_meters(&body) {
        Some(meters) => {
            let plan = body
                .get("membershipType")
                .and_then(Value::as_str)
                .and_then(map_plan)
                .or(credential.plan);
            ok_snapshot(
                "cursor",
                Some(credential.source),
                plan,
                credential.account.or_else(|| email_from_token(&credential.token)),
                meters,
                &["included", "auto", "api"],
            )
        }
        None => error_snapshot(
            "cursor",
            Some(credential.source),
            "Cursor 接口未返回可识别的额度窗口",
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_percentage_windows_and_reset() {
        let body = json!({
            "billingCycleStart": 1796083200000i64,
            "billingCycleEnd": 1798761600000i64,
            "planUsage": {
                "totalPercentUsed": 27.5,
                "autoPercentUsed": 18.0,
                "apiPercentUsed": 41.0
            }
        });
        let meters = parse_meters(&body).unwrap();
        assert_eq!(meters.len(), 3);
        assert_eq!(meters[0].id, "included");
        assert_eq!(meters[0].remaining_percent, Some(72.5));
        assert_eq!(meters[0].resets_at.as_deref(), Some("2027-01-01T00:00:00.000Z"));
        assert_eq!(meters[0].window_seconds, Some(2_678_400.0));
    }

    #[test]
    fn falls_back_to_spend_limits() {
        let body = json!({
            "planUsage": {
                "totalSpend": 20,
                "limit": 100,
                "autoSpend": 5,
                "autoLimit": 50,
                "apiSpend": 10,
                "apiLimit": 20
            }
        });
        let meters = parse_meters(&body).unwrap();
        assert_eq!(meters[0].used_percent, Some(20.0));
        assert_eq!(meters[1].used_percent, Some(10.0));
        assert_eq!(meters[2].used_percent, Some(50.0));
    }

    #[test]
    fn missing_plan_usage_is_not_parsed() {
        assert!(parse_meters(&json!({ "billingCycleEnd": 1 })).is_none());
    }
}
