use std::collections::HashSet;
use std::env;
use std::path::{Path, PathBuf};

use chrono::{DateTime, FixedOffset, NaiveDateTime, SecondsFormat, TimeZone, Utc};
use reqwest::{Client, Method};
use serde_json::{json, Value};

use super::credentials::{env_nonempty, expand_home, home_dir, read_json, xdg_data_home};
use super::http::{request_json, ProviderResult};
use super::{error_snapshot, ok_snapshot, unconfigured};
use crate::models::{Meter, ProviderSnapshot};
use crate::util::{
    is_jwt, jwt_is_expired, now_ms, parse_jwt_payload, timestamp_to_iso, value_number,
};

const ACCOUNTS_URL: &str = "https://copilot.tencent.com/v2/accounts";
const DEFAULT_BILLING_HOST: &str = "https://www.codebuddy.cn";
const ENTERPRISE_USAGE_PATH: &str = "/v2/billing/meter/get-enterprise-user-usage";
const USER_RESOURCE_PATH: &str = "/v2/billing/meter/get-user-resource";
/// The billing gateway rejects requests without a client-like User-Agent.
const USER_AGENT: &str = "CLI/2.159.0 CodeBuddy/2.159.0";
const AUTH_FILE_NAME: &str = "Tencent-Cloud.coding-copilot.info";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TokenKind {
    ApiKey,
    Jwt,
}

#[derive(Clone, Debug)]
struct Credential {
    token: String,
    source: String,
    kind: TokenKind,
    billing_host: String,
    enterprise_id: Option<String>,
    enterprise_name: Option<String>,
    nickname: Option<String>,
    uid: Option<String>,
    expired: bool,
}

#[derive(Clone, Debug, Default)]
struct AccountInfo {
    enterprise_id: Option<String>,
    enterprise_name: Option<String>,
    nickname: Option<String>,
    uid: Option<String>,
    account_type: Option<String>,
}

#[derive(Debug)]
struct FetchFailure {
    message: String,
    auth: bool,
}

impl FetchFailure {
    fn plain(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            auth: false,
        }
    }

    fn auth() -> Self {
        Self {
            message: "CodeBuddy 登录已失效或 API Key 无效，请重新登录 CodeBuddy CLI / IDE，或检查手动令牌。".into(),
            auth: true,
        }
    }

    fn from_provider(error: super::http::ProviderError) -> Self {
        if matches!(error.status, Some(401) | Some(403)) {
            return Self::auth();
        }
        let message = if error.message.starts_with("CodeBuddy") {
            error.message
        } else {
            format!("CodeBuddy {}", error.message)
        };
        Self::plain(message)
    }
}

fn clean_token(raw: &str) -> String {
    let trimmed = raw.trim();
    let without_bearer = trimmed
        .strip_prefix("Bearer ")
        .or_else(|| trimmed.strip_prefix("bearer "))
        .unwrap_or(trimmed);
    without_bearer.trim().to_string()
}

fn token_kind(token: &str) -> TokenKind {
    if is_jwt(token) {
        TokenKind::Jwt
    } else {
        TokenKind::ApiKey
    }
}

fn is_cn_domain(domain: &str) -> bool {
    let mut host = domain.trim().to_ascii_lowercase();
    if let Some(rest) = host
        .strip_prefix("https://")
        .or_else(|| host.strip_prefix("http://"))
    {
        host = rest.to_string();
    }
    let host = host.split('/').next().unwrap_or("").trim();
    host == "copilot.tencent.com"
        || host == "codebuddy.cn"
        || host.ends_with(".codebuddy.cn")
        || host == "workbuddy.cn"
        || host.ends_with(".workbuddy.cn")
}

fn billing_host_from_domain(domain: Option<&str>) -> String {
    match domain.map(str::trim).filter(|value| !value.is_empty()) {
        Some(domain) if is_cn_domain(domain) => {
            let trimmed = domain.trim_end_matches('/');
            if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
                trimmed.to_string()
            } else {
                format!("https://{trimmed}")
            }
        }
        _ => DEFAULT_BILLING_HOST.to_string(),
    }
}

fn host_of(url: &str) -> &str {
    url.trim()
        .strip_prefix("https://")
        .or_else(|| url.trim().strip_prefix("http://"))
        .unwrap_or(url)
        .split('/')
        .next()
        .unwrap_or(url)
}

fn auth_file_paths() -> Vec<PathBuf> {
    let mut paths = Vec::new();
    let mut add = |path: PathBuf| {
        if !paths.contains(&path) {
            paths.push(path);
        }
    };
    if let Some(custom) = env_nonempty("CODEBUDDY_CLI_AUTH_FILE") {
        add(expand_home(&custom));
    }
    let relative = Path::new("CodeBuddyExtension")
        .join("Data")
        .join("Public")
        .join("auth")
        .join(AUTH_FILE_NAME);
    add(xdg_data_home().join(&relative));
    add(home_dir().join(".local").join("share").join(&relative));
    if cfg!(target_os = "macos") {
        add(home_dir()
            .join("Library")
            .join("Application Support")
            .join(&relative));
    }
    if cfg!(target_os = "windows") {
        if let Some(local) = env::var_os("LOCALAPPDATA") {
            add(PathBuf::from(local).join(&relative));
        }
    }
    paths
}

fn apply_jwt_claims(credential: &mut Credential) {
    if credential.kind != TokenKind::Jwt {
        return;
    }
    let Some(payload) = parse_jwt_payload(&credential.token) else {
        return;
    };
    let claim = |key: &str| {
        payload
            .get(key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string)
    };
    if credential.uid.is_none() {
        credential.uid = claim("sub");
    }
    if credential.nickname.is_none() {
        credential.nickname = claim("nickname").or_else(|| claim("name"));
    }
    if credential.enterprise_id.is_none() {
        credential.enterprise_id = claim("enterprise_id").or_else(|| claim("enterpriseId"));
    }
    if credential.enterprise_name.is_none() {
        credential.enterprise_name = claim("enterprise_name").or_else(|| claim("enterpriseName"));
    }
}

fn simple_credential(raw: &str, source: &str, now: i64) -> Credential {
    let token = clean_token(raw);
    let kind = token_kind(&token);
    let mut credential = Credential {
        token: token.clone(),
        source: source.to_string(),
        kind,
        billing_host: DEFAULT_BILLING_HOST.to_string(),
        enterprise_id: None,
        enterprise_name: None,
        nickname: None,
        uid: None,
        expired: kind == TokenKind::Jwt && jwt_is_expired(&token, now),
    };
    apply_jwt_claims(&mut credential);
    credential
}

fn nonempty(value: Option<&Value>) -> Option<String> {
    value
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

fn credential_from_auth_file(path: &Path, now: i64) -> Option<Credential> {
    let value = read_json(path)?;
    let auth = value.get("auth")?;
    let token = clean_token(auth.get("accessToken")?.as_str()?);
    if token.is_empty() {
        return None;
    }
    let domain = auth.get("domain").and_then(Value::as_str);
    if let Some(domain) = domain {
        if !domain.trim().is_empty() && !is_cn_domain(domain) {
            // A token issued by the international site must never be sent to
            // the China billing host. International accounts stay unsupported.
            return None;
        }
    }
    let kind = match auth.get("tokenType").and_then(Value::as_str) {
        Some(kind) if kind.eq_ignore_ascii_case("apikey") => TokenKind::ApiKey,
        _ => token_kind(&token),
    };
    let expires_at = auth.get("expiresAt").and_then(value_number).unwrap_or(0.0);
    let expired = (expires_at > 0.0 && expires_at <= now as f64)
        || (kind == TokenKind::Jwt && jwt_is_expired(&token, now));
    let account = value.get("account");
    let field = |key: &str| nonempty(account.and_then(|entry| entry.get(key)));
    let mut credential = Credential {
        token,
        source: "本机 CodeBuddy 登录".into(),
        kind,
        billing_host: billing_host_from_domain(domain),
        enterprise_id: field("enterpriseId"),
        enterprise_name: field("enterpriseName"),
        nickname: field("nickname"),
        uid: field("uid"),
        expired,
    };
    apply_jwt_claims(&mut credential);
    Some(credential)
}

fn push_candidate(
    candidates: &mut Vec<Credential>,
    seen: &mut HashSet<String>,
    credential: Credential,
) {
    if credential.token.is_empty() || !seen.insert(credential.token.clone()) {
        return;
    }
    candidates.push(credential);
}

fn resolve_credentials(manual_token: Option<&str>, now: i64) -> Vec<Credential> {
    let mut candidates = Vec::new();
    let mut seen = HashSet::new();

    // A manually configured token deliberately overrides local auto-login.
    if let Some(manual) = manual_token
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        push_candidate(
            &mut candidates,
            &mut seen,
            simple_credential(manual, "手动令牌", now),
        );
        return candidates;
    }

    for name in ["CODEBUDDY_API_KEY", "CODEBUDDY_AUTH_TOKEN"] {
        if let Some(value) = env_nonempty(name) {
            push_candidate(
                &mut candidates,
                &mut seen,
                simple_credential(&value, "环境变量", now),
            );
        }
    }

    let settings_path = home_dir().join(".codebuddy").join("settings.json");
    if let Some(settings) = read_json(&settings_path) {
        for key in ["CODEBUDDY_API_KEY", "CODEBUDDY_AUTH_TOKEN"] {
            if let Some(value) = settings
                .pointer(&format!("/env/{key}"))
                .and_then(Value::as_str)
            {
                push_candidate(
                    &mut candidates,
                    &mut seen,
                    simple_credential(value, "本机 CodeBuddy CLI 登录", now),
                );
            }
        }
    }

    for path in auth_file_paths() {
        if let Some(credential) = credential_from_auth_file(&path, now) {
            push_candidate(&mut candidates, &mut seen, credential);
        }
    }

    candidates
}

fn pick_account(accounts: &[Value], hint_enterprise: Option<&str>) -> Option<AccountInfo> {
    let active = accounts
        .iter()
        .find(|account| account.get("lastLogin").and_then(Value::as_bool) == Some(true))
        .or_else(|| {
            hint_enterprise.and_then(|hint| {
                accounts.iter().find(|account| {
                    account.get("enterpriseId").and_then(Value::as_str) == Some(hint)
                })
            })
        })
        .or_else(|| accounts.first())?;
    Some(AccountInfo {
        enterprise_id: nonempty(active.get("enterpriseId")),
        enterprise_name: nonempty(active.get("enterpriseName")),
        nickname: nonempty(active.get("nickname")),
        uid: nonempty(active.get("uid")),
        account_type: nonempty(active.get("type")),
    })
}

fn fallback_account(credential: &Credential) -> Option<AccountInfo> {
    let known = credential.enterprise_id.is_some()
        || credential.enterprise_name.is_some()
        || credential.nickname.is_some()
        || credential.uid.is_some();
    known.then(|| AccountInfo {
        enterprise_id: credential.enterprise_id.clone(),
        enterprise_name: credential.enterprise_name.clone(),
        nickname: credential.nickname.clone(),
        uid: credential.uid.clone(),
        account_type: None,
    })
}

fn account_headers(credential: &Credential) -> Vec<(&'static str, String)> {
    let mut headers = vec![
        ("Authorization", format!("Bearer {}", credential.token)),
        ("User-Agent", USER_AGENT.to_string()),
    ];
    if credential.kind == TokenKind::Jwt {
        headers.push(("X-Domain", host_of(&credential.billing_host).to_string()));
        headers.push(("X-Product", "SaaS".into()));
        if let Some(uid) = credential.uid.as_deref() {
            headers.push(("X-User-Id", uid.to_string()));
        }
    }
    headers
}

async fn fetch_account_info(
    client: &Client,
    credential: &Credential,
) -> Result<AccountInfo, FetchFailure> {
    let result: ProviderResult<Value> = request_json(
        client,
        Method::GET,
        ACCOUNTS_URL,
        account_headers(credential),
        None,
    )
    .await;

    match result {
        Ok(body) => {
            if let Some(code) = body.get("code").and_then(Value::as_i64) {
                if code != 0 {
                    if code == 401 || code == 403 {
                        return Err(FetchFailure::auth());
                    }
                    if let Some(account) = fallback_account(credential) {
                        return Ok(account);
                    }
                    let detail = body
                        .get("msg")
                        .and_then(Value::as_str)
                        .unwrap_or("未知错误");
                    return Err(FetchFailure::plain(format!(
                        "CodeBuddy 账号信息接口返回错误（code {}）：{}",
                        code, detail
                    )));
                }
            }
            if let Some(accounts) = body.pointer("/data/accounts").and_then(Value::as_array) {
                if let Some(account) = pick_account(accounts, credential.enterprise_id.as_deref()) {
                    return Ok(account);
                }
            }
            if let Some(account) = fallback_account(credential) {
                return Ok(account);
            }
            Err(FetchFailure::plain("CodeBuddy 未返回可用的账号信息"))
        }
        Err(error) => {
            if matches!(error.status, Some(401) | Some(403)) {
                return Err(FetchFailure::auth());
            }
            // A cached login file can still tell us whether this is an
            // enterprise or personal account when the account endpoint is
            // temporarily unavailable.
            if let Some(account) = fallback_account(credential) {
                return Ok(account);
            }
            Err(FetchFailure::from_provider(error))
        }
    }
}

async fn post_billing(
    client: &Client,
    credential: &Credential,
    path: &str,
    enterprise_id: Option<&str>,
    body: Value,
) -> Result<Value, FetchFailure> {
    let url = format!("{}{}", credential.billing_host.trim_end_matches('/'), path);
    let mut headers = vec![
        ("Authorization", format!("Bearer {}", credential.token)),
        ("User-Agent", USER_AGENT.to_string()),
    ];
    if credential.kind == TokenKind::Jwt {
        headers.push(("X-Domain", host_of(&credential.billing_host).to_string()));
        headers.push(("X-Product", "SaaS".into()));
        if let Some(uid) = credential.uid.as_deref() {
            headers.push(("X-User-Id", uid.to_string()));
        }
    }
    if let Some(enterprise_id) = enterprise_id {
        headers.push(("X-Enterprise-Id", enterprise_id.to_string()));
    }
    let result: ProviderResult<Value> =
        request_json(client, Method::POST, &url, headers, Some(body)).await;
    result.map_err(FetchFailure::from_provider)
}

fn validate_payload(body: &Value) -> Result<(), FetchFailure> {
    if let Some(code) = body.get("code").and_then(Value::as_i64) {
        if code != 0 {
            if code == 401 || code == 403 {
                return Err(FetchFailure::auth());
            }
            let detail = body
                .get("msg")
                .or_else(|| body.get("message"))
                .and_then(Value::as_str)
                .unwrap_or("未知错误");
            return Err(FetchFailure::plain(format!(
                "CodeBuddy 额度接口返回错误（code {}）：{}",
                code, detail
            )));
        }
        return Ok(());
    }
    if let Some(error) = body.get("error_msg").and_then(Value::as_str) {
        return Err(FetchFailure::plain(format!(
            "CodeBuddy 额度接口返回错误：{}",
            error
        )));
    }
    Ok(())
}

fn parse_time_value(value: &Value) -> Option<String> {
    match value {
        Value::Number(_) => timestamp_to_iso(value),
        Value::String(text) => {
            let trimmed = text.trim();
            if trimmed.is_empty() {
                return None;
            }
            if let Some(iso) = timestamp_to_iso(&Value::String(trimmed.to_string())) {
                return Some(iso);
            }
            // The billing API returns wall-clock timestamps in UTC+8.
            for format in ["%Y-%m-%d %H:%M:%S", "%Y-%m-%dT%H:%M:%S"] {
                if let Ok(naive) = NaiveDateTime::parse_from_str(trimmed, format) {
                    let offset = FixedOffset::east_opt(8 * 3600)?;
                    let date = offset.from_local_datetime(&naive).single()?;
                    return Some(
                        date.with_timezone(&Utc)
                            .to_rfc3339_opts(SecondsFormat::Millis, true),
                    );
                }
            }
            None
        }
        _ => None,
    }
}

fn window_seconds(start: Option<&str>, reset: Option<&str>) -> Option<f64> {
    let start = DateTime::parse_from_rfc3339(start?).ok()?;
    let reset = DateTime::parse_from_rfc3339(reset?).ok()?;
    let seconds = (reset.timestamp_millis() - start.timestamp_millis()) as f64 / 1000.0;
    (seconds > 0.0).then_some(seconds)
}

fn parse_enterprise_usage(body: &Value) -> Result<Meter, FetchFailure> {
    validate_payload(body)?;
    let data = body
        .pointer("/data/data")
        .and_then(Value::as_object)
        .filter(|inner| {
            ["credit", "usedNum", "used_num", "limitNum", "limit_num"]
                .iter()
                .any(|key| inner.contains_key(*key))
        })
        .or_else(|| body.get("data").and_then(Value::as_object))
        .ok_or_else(|| FetchFailure::plain("CodeBuddy 企业额度接口未返回数据"))?;
    let limit = data
        .get("limitNum")
        .or_else(|| data.get("limit_num"))
        .and_then(value_number)
        .ok_or_else(|| FetchFailure::plain("CodeBuddy 企业额度接口未返回额度上限"))?;
    let reset = data
        .get("cycleResetTime")
        .or_else(|| data.get("cycle_reset_time"))
        .or_else(|| data.get("cycleEndTime"))
        .or_else(|| data.get("cycle_end_time"))
        .and_then(parse_time_value);
    let start = data
        .get("cycleStartTime")
        .or_else(|| data.get("cycle_start_time"))
        .and_then(parse_time_value);
    let window = window_seconds(start.as_deref(), reset.as_deref());
    if limit < 0.0 {
        let mut meter = Meter::unlimited("monthly", "月度积分");
        meter.resets_at = reset;
        meter.window_seconds = window;
        meter.note = Some("企业账号本月不限量".into());
        return Ok(meter);
    }
    if limit <= 0.0 {
        return Err(FetchFailure::plain("CodeBuddy 企业账号未返回有效额度上限"));
    }
    let used = data
        .get("credit")
        .or_else(|| data.get("usedNum"))
        .or_else(|| data.get("used_num"))
        .and_then(value_number)
        .ok_or_else(|| FetchFailure::plain("CodeBuddy 企业额度接口未返回已用额度"))?
        .clamp(0.0, limit);
    let used_percent = used / limit * 100.0;
    Ok(
        Meter::percent("monthly", "月度积分", used_percent, reset, window)
            .with_amounts(used, limit, "credits"),
    )
}

fn find_accounts(body: &Value) -> Option<&Vec<Value>> {
    const POINTERS: [&str; 8] = [
        "/data/Response/Data/Accounts",
        "/data/data/Response/Data/Accounts",
        "/data/Response/Accounts",
        "/data/Accounts",
        "/Response/Data/Accounts",
        "/Data/Accounts",
        "/data/data/Accounts",
        "/Accounts",
    ];
    POINTERS
        .iter()
        .find_map(|pointer| body.pointer(*pointer).and_then(Value::as_array))
}

fn first_number(raw: &Value, keys: &[&str]) -> Option<f64> {
    keys.iter()
        .find_map(|key| raw.get(*key).and_then(value_number))
}

fn parse_first_time(raw: &Value, keys: &[&str]) -> Option<String> {
    keys.iter()
        .find_map(|key| raw.get(*key).and_then(parse_time_value))
}

fn is_main_package(package: &Value) -> bool {
    let name = package
        .get("PackageName")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_ascii_lowercase();
    if ["plan", "subscription", "主套餐", "基础套餐"]
        .iter()
        .any(|needle| name.contains(needle))
    {
        return true;
    }
    package.get("CapacityType").and_then(value_number) == Some(4.0)
}

fn earliest_iso(values: &[String]) -> Option<String> {
    values
        .iter()
        .min_by_key(|value| {
            DateTime::parse_from_rfc3339(value)
                .map(|date| date.timestamp_millis())
                .unwrap_or(i64::MAX)
        })
        .cloned()
}

fn parse_personal_resources(body: &Value) -> Result<Meter, FetchFailure> {
    validate_payload(body)?;
    let accounts =
        find_accounts(body).ok_or_else(|| FetchFailure::plain("CodeBuddy 未返回积分资源包"))?;
    let mut total = 0.0;
    let mut remaining = 0.0;
    let mut count = 0usize;
    let mut main_reset: Option<String> = None;
    let mut main_start: Option<String> = None;
    let mut resets = Vec::new();

    for package in accounts {
        let size = first_number(
            package,
            &[
                "CycleCapacitySizePrecise",
                "CycleCapacitySize",
                "CapacitySizePrecise",
                "CapacitySize",
            ],
        );
        let Some(size) = size.filter(|value| value.is_finite() && *value > 0.0) else {
            continue;
        };
        let remain = first_number(
            package,
            &[
                "CycleCapacityRemainPrecise",
                "CycleCapacityRemain",
                "CapacityRemainPrecise",
                "CapacityRemain",
            ],
        );
        let remain = remain.or_else(|| {
            first_number(
                package,
                &[
                    "CycleCapacityUsedPrecise",
                    "CycleCapacityUsed",
                    "CapacityUsedPrecise",
                    "CapacityUsed",
                ],
            )
            .map(|used| (size - used).max(0.0))
        });
        let Some(remain) = remain.filter(|value| value.is_finite() && *value >= 0.0) else {
            continue;
        };
        let remain = remain.min(size);
        total += size;
        remaining += remain;
        count += 1;

        let reset = parse_first_time(
            package,
            &["CycleResetTime", "CycleEndTime", "DeductionEndTime"],
        );
        let start = parse_first_time(package, &["CycleStartTime", "DeductionStartTime"]);
        if is_main_package(package) {
            if main_reset.is_none() {
                main_reset = reset.clone();
            }
            if main_start.is_none() {
                main_start = start;
            }
        }
        if let Some(reset) = reset {
            resets.push(reset);
        }
    }

    if count == 0 || total <= 0.0 {
        return Err(FetchFailure::plain("CodeBuddy 未返回可识别的积分额度包"));
    }
    let start = main_reset.as_ref().and(main_start);
    let reset = main_reset.or_else(|| earliest_iso(&resets));
    let used = (total - remaining).clamp(0.0, total);
    let used_percent = used / total * 100.0;
    let window = window_seconds(start.as_deref(), reset.as_deref());
    Ok(
        Meter::percent("credits", "积分", used_percent, reset, window)
            .with_amounts(used, total, "credits"),
    )
}

fn user_resource_payload() -> Value {
    json!({
        "PageNumber": 1,
        "PageSize": 100,
        "ProductCode": "p_tcaca",
        "Status": [0, 3],
        "PackageEndTimeRangeBegin": "2026-01-01 00:00:00",
        "PackageEndTimeRangeEnd": "2127-12-31 23:59:59",
        "OnlyValidPeriod": true
    })
}

async fn fetch_with_credential(
    client: &Client,
    credential: &Credential,
) -> Result<ProviderSnapshot, FetchFailure> {
    let account = fetch_account_info(client, credential).await?;
    let mut credential = credential.clone();
    if credential.uid.is_none() {
        credential.uid = account.uid.clone();
    }
    let enterprise_id = account
        .enterprise_id
        .clone()
        .filter(|value| !value.is_empty());
    let enterprise = enterprise_id.is_some();
    let account_name = if enterprise {
        account
            .enterprise_name
            .clone()
            .or_else(|| account.nickname.clone())
            .or_else(|| credential.enterprise_name.clone())
            .or_else(|| credential.nickname.clone())
    } else {
        account
            .nickname
            .clone()
            .or_else(|| credential.nickname.clone())
    };
    let plan = Some(
        if enterprise {
            "企业版"
        } else if account.account_type.as_deref() == Some("free") {
            "免费版"
        } else {
            "个人版"
        }
        .to_string(),
    );
    let source = Some(credential.source.clone());

    if let Some(enterprise_id) = enterprise_id {
        let body = post_billing(
            client,
            &credential,
            ENTERPRISE_USAGE_PATH,
            Some(&enterprise_id),
            json!({}),
        )
        .await?;
        let meter = parse_enterprise_usage(&body)?;
        return Ok(ok_snapshot(
            "codebuddy",
            source,
            plan,
            account_name,
            vec![meter],
            &["monthly"],
        ));
    }

    let body = post_billing(
        client,
        &credential,
        USER_RESOURCE_PATH,
        None,
        user_resource_payload(),
    )
    .await?;
    let meter = parse_personal_resources(&body)?;
    Ok(ok_snapshot(
        "codebuddy",
        source,
        plan,
        account_name,
        vec![meter],
        &["credits"],
    ))
}

pub async fn fetch(client: &Client, manual_token: Option<&str>) -> ProviderSnapshot {
    let now = now_ms();
    let candidates = resolve_credentials(manual_token, now);
    if candidates.is_empty() {
        return unconfigured("codebuddy");
    }
    let valid: Vec<&Credential> = candidates
        .iter()
        .filter(|credential| !credential.expired)
        .collect();
    if valid.is_empty() {
        let source = candidates
            .first()
            .map(|credential| credential.source.clone());
        return error_snapshot(
            "codebuddy",
            source,
            "CodeBuddy 登录已过期，请重新打开 CodeBuddy CLI 或 CodeBuddy IDE 登录。",
        );
    }

    let mut last_auth_source = None;
    for credential in valid {
        match fetch_with_credential(client, credential).await {
            Ok(snapshot) => return snapshot,
            Err(failure) if failure.auth => {
                last_auth_source = Some(credential.source.clone());
            }
            Err(failure) => {
                return error_snapshot(
                    "codebuddy",
                    Some(credential.source.clone()),
                    failure.message,
                );
            }
        }
    }
    error_snapshot(
        "codebuddy",
        last_auth_source,
        "CodeBuddy 登录已失效或 API Key 无效，请重新登录 CodeBuddy CLI / IDE，或检查手动令牌。",
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn enterprise_usage_maps_credit_as_used_and_parses_china_time() {
        let body = json!({
            "code": 0,
            "msg": "OK",
            "data": {
                "credit": 120.5,
                "cycleStartTime": "2026-12-25 00:00:00",
                "cycleEndTime": "2027-01-24 23:59:59",
                "limitNum": 4000,
                "cycleResetTime": "2027-01-25 00:00:00"
            }
        });
        let meter = parse_enterprise_usage(&body).expect("enterprise meter");
        assert_eq!(meter.id, "monthly");
        assert_eq!(meter.kind, "percent");
        assert_eq!(meter.label, "月度积分");
        assert_eq!(meter.used, Some(120.5));
        assert_eq!(meter.limit, Some(4000.0));
        assert_eq!(meter.unit.as_deref(), Some("credits"));
        assert!((meter.used_percent.unwrap() - 3.0125).abs() < 1e-9);
        assert_eq!(meter.remaining_percent, Some(96.99));
        assert_eq!(meter.resets_at.as_deref(), Some("2027-01-24T16:00:00.000Z"));
        assert_eq!(meter.window_seconds, Some(31.0 * 86400.0));
    }

    #[test]
    fn enterprise_usage_handles_unlimited_zero_and_overuse() {
        let unlimited = json!({ "code": 0, "data": { "credit": 0, "limitNum": -1 } });
        let meter = parse_enterprise_usage(&unlimited).unwrap();
        assert!(meter.unlimited);
        assert_eq!(meter.note.as_deref(), Some("企业账号本月不限量"));

        let zero = json!({ "code": 0, "data": { "credit": 0, "limitNum": 0 } });
        assert!(parse_enterprise_usage(&zero).is_err());

        let overuse = json!({
            "code": 0,
            "data": { "credit": 120, "limitNum": 100, "cycleResetTime": "2027-01-25 00:00:00" }
        });
        let meter = parse_enterprise_usage(&overuse).unwrap();
        assert_eq!(meter.used, Some(100.0));
        assert_eq!(meter.remaining_percent, Some(0.0));
    }

    #[test]
    fn personal_packages_sum_cycles_and_prefer_main_plan_reset() {
        let body = json!({
            "code": 0,
            "data": {
                "Response": {
                    "Data": {
                        "Accounts": [
                            {
                                "PackageName": "基础套餐",
                                "CapacityType": 4,
                                "CycleCapacitySizePrecise": "3000",
                                "CycleCapacityRemainPrecise": "2500",
                                "CycleStartTime": "2026-12-25 00:00:00",
                                "CycleEndTime": "2027-01-24 23:59:59",
                                "CycleResetTime": "2027-01-25 00:00:00"
                            },
                            {
                                "PackageName": "赠送包",
                                "CapacityType": 1,
                                "CycleCapacitySizePrecise": "500",
                                "CycleCapacityRemainPrecise": "500",
                                "CycleEndTime": "2026-12-31 23:59:59"
                            }
                        ]
                    }
                }
            }
        });
        let meter = parse_personal_resources(&body).expect("personal meter");
        assert_eq!(meter.id, "credits");
        assert_eq!(meter.used, Some(500.0));
        assert_eq!(meter.limit, Some(3500.0));
        assert_eq!(meter.remaining_percent, Some(85.71));
        assert_eq!(meter.resets_at.as_deref(), Some("2027-01-24T16:00:00.000Z"));
        assert_eq!(meter.window_seconds, Some(31.0 * 86400.0));
    }

    #[test]
    fn personal_packages_accept_nested_and_snake_case_variants() {
        let body = json!({
            "code": 0,
            "data": {
                "data": {
                    "Response": {
                        "Data": {
                            "Accounts": [
                                {
                                    "PackageName": "Pro Plan",
                                    "CapacitySizePrecise": "1000",
                                    "CapacityRemainPrecise": "900"
                                }
                            ]
                        }
                    }
                }
            }
        });
        let meter = parse_personal_resources(&body).expect("nested personal meter");
        assert_eq!(meter.used, Some(100.0));
        assert_eq!(meter.limit, Some(1000.0));
        assert_eq!(meter.remaining_percent, Some(90.0));
    }

    #[test]
    fn picks_the_last_logged_in_account() {
        let accounts = vec![
            json!({ "nickname": "me", "type": "personal", "lastLogin": false }),
            json!({
                "nickname": "me",
                "type": "ultimate",
                "lastLogin": true,
                "enterpriseId": "ent-1",
                "enterpriseName": "Example",
                "uid": "user-1"
            }),
        ];
        let account = pick_account(&accounts, None).unwrap();
        assert_eq!(account.enterprise_id.as_deref(), Some("ent-1"));
        assert_eq!(account.enterprise_name.as_deref(), Some("Example"));
        assert_eq!(account.uid.as_deref(), Some("user-1"));
    }

    #[test]
    fn detects_token_kinds_and_domains() {
        assert_eq!(token_kind("ck_fwi_example"), TokenKind::ApiKey);
        assert_eq!(
            token_kind("eyJhbGciOiJSUzI1NiJ9.eyJzdWIiOiJ1c2VyIn0.signature"),
            TokenKind::Jwt
        );
        assert!(is_cn_domain("www.codebuddy.cn"));
        assert!(is_cn_domain("copilot.tencent.com"));
        assert!(is_cn_domain("www.workbuddy.cn"));
        assert!(!is_cn_domain("www.workbuddy.ai"));
        assert_eq!(
            billing_host_from_domain(Some("www.codebuddy.cn")),
            "https://www.codebuddy.cn"
        );
        assert_eq!(
            billing_host_from_domain(Some("www.workbuddy.ai")),
            DEFAULT_BILLING_HOST
        );
        assert_eq!(host_of("https://www.codebuddy.cn/v2/x"), "www.codebuddy.cn");
    }

    #[test]
    fn auth_file_hints_are_read_without_exposing_the_token() {
        let dir = std::env::temp_dir().join(format!("quotapill-codebuddy-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(AUTH_FILE_NAME);
        let fixture = json!({
            "auth": {
                "accessToken": "eyJhbGciOiJSUzI1NiJ9.eyJzdWIiOiJ1c2VyLTEifQ.signature",
                "tokenType": "Bearer",
                "domain": "www.codebuddy.cn",
                "expiresAt": 4_102_444_800_000i64
            },
            "account": {
                "uid": "user-1",
                "nickname": "tester",
                "enterpriseId": "ent-1",
                "enterpriseName": "Example"
            }
        });
        std::fs::write(&path, serde_json::to_vec(&fixture).unwrap()).unwrap();
        let credential = credential_from_auth_file(&path, now_ms()).unwrap();
        assert_eq!(credential.kind, TokenKind::Jwt);
        assert_eq!(credential.enterprise_id.as_deref(), Some("ent-1"));
        assert_eq!(credential.enterprise_name.as_deref(), Some("Example"));
        assert_eq!(credential.nickname.as_deref(), Some("tester"));
        assert_eq!(credential.uid.as_deref(), Some("user-1"));
        assert!(!credential.expired);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
