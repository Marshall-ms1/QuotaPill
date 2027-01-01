use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex as StdMutex;
use std::time::{Duration, Instant};

use reqwest::Client;
use serde::{Deserialize, Serialize};
use tokio::sync::{Mutex, Notify, RwLock};

use crate::catalog;
use crate::history::HistoryStore;
use crate::models::{PendingSettings, ProviderSnapshot, Settings, SnapshotPayload};
use crate::providers;
use crate::providers::credentials::write_private;
use crate::util::now_iso;

#[derive(Clone, Debug)]
pub struct HudGeometry {
    pub edge: String,
    /// Fraction of the work area along the docked edge where the HUD is centered.
    pub offset: f64,
    /// Logical content size reported by the renderer.
    pub width: f64,
    pub height: f64,
    /// Incremented for every move event so stale debounce tasks can bail out.
    pub move_seq: u64,
    /// Programmatic moves set this window; events during it are not treated as a user drag.
    pub suppress_until: Instant,
    /// Anchor captured by the custom pointer-driven HUD drag.
    pub drag_origin: Option<HudDragOrigin>,
}

#[derive(Clone, Debug)]
pub struct HudDragOrigin {
    pub cursor_x: f64,
    pub cursor_y: f64,
    pub window_x: i32,
    pub window_y: i32,
}

impl HudGeometry {
    fn from_settings(settings: &Settings) -> Self {
        Self {
            edge: settings.hud_edge.clone(),
            offset: 0.5,
            width: 80.0,
            height: 360.0,
            move_seq: 0,
            suppress_until: Instant::now() + Duration::from_millis(1_200),
            drag_origin: None,
        }
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct CredentialFile {
    #[serde(default)]
    tokens: HashMap<String, String>,
    /// User-facing labels for extra accounts (currently OpenCode Go).
    #[serde(default)]
    labels: HashMap<String, String>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct ProviderCache {
    providers: Vec<ProviderSnapshot>,
    refreshed_at: Option<String>,
}

fn unconfigured_providers(
    credentials: &HashMap<String, String>,
    labels: &HashMap<String, String>,
) -> Vec<ProviderSnapshot> {
    catalog::configured_provider_ids(credentials)
        .into_iter()
        .map(|id| {
            let label = labels.get(&id).map(String::as_str);
            providers::unconfigured_instance(&id, label)
        })
        .collect()
}

fn restore_cached_providers(
    cached: &[ProviderSnapshot],
    credentials: &HashMap<String, String>,
    labels: &HashMap<String, String>,
) -> Vec<ProviderSnapshot> {
    catalog::configured_provider_ids(credentials)
        .into_iter()
        .map(|id| {
            let label = labels.get(&id).map(String::as_str);
            let mut snapshot = cached
                .iter()
                .find(|provider| provider.id == id)
                .cloned()
                .unwrap_or_else(|| providers::unconfigured_instance(&id, label));
            providers::apply_account_identity(&mut snapshot, label);
            snapshot
        })
        .collect()
}

pub struct AppState {
    pub config_dir: PathBuf,
    pub config_path: PathBuf,
    pub first_run: bool,
    pub http: Client,
    pub settings: RwLock<Settings>,
    pub credentials: RwLock<HashMap<String, String>>,
    /// Display labels for extra OpenCode accounts, keyed by account instance id.
    pub labels: RwLock<HashMap<String, String>>,
    pub providers: RwLock<Vec<ProviderSnapshot>>,
    pub histories: RwLock<HistoryStore>,
    pub refreshed_at: RwLock<Option<String>>,
    pub refresh_lock: Mutex<()>,
    pub settings_notify: Notify,
    pub hud: StdMutex<HudGeometry>,
    pending_settings: StdMutex<Option<PendingSettings>>,
}

impl AppState {
    pub fn new(http: Client, config_dir: PathBuf) -> Self {
        let _ = fs::create_dir_all(&config_dir);
        let config_path = config_dir.join("config.json");
        let credentials_path = config_dir.join("credentials.json");
        let history_path = config_dir.join("history.json");
        let first_run = !config_path.exists();

        let mut settings = fs::read_to_string(&config_path)
            .ok()
            .and_then(|text| serde_json::from_str::<Settings>(&text).ok())
            .unwrap_or_default()
            .sanitized();
        if first_run {
            settings = Settings::default();
            save_settings(&config_path, &settings);
        }

        let credential_file = fs::read_to_string(&credentials_path)
            .ok()
            .and_then(|text| serde_json::from_str::<CredentialFile>(&text).ok())
            .unwrap_or_default();
        let credentials = credential_file.tokens;
        let labels = credential_file.labels;

        let cache_path = config_dir.join("snapshot.json");
        let cached = if settings.demo_mode {
            None
        } else {
            fs::read_to_string(&cache_path)
                .ok()
                .and_then(|text| serde_json::from_str::<ProviderCache>(&text).ok())
        };
        let (providers, refreshed_at) = cached
            .map(|cache| {
                (
                    restore_cached_providers(&cache.providers, &credentials, &labels),
                    cache.refreshed_at,
                )
            })
            .unwrap_or_else(|| (unconfigured_providers(&credentials, &labels), None));
        let hud = HudGeometry::from_settings(&settings);

        Self {
            config_dir,
            config_path,
            first_run,
            http,
            settings: RwLock::new(settings),
            credentials: RwLock::new(credentials),
            labels: RwLock::new(labels),
            providers: RwLock::new(providers),
            histories: RwLock::new(HistoryStore::load(history_path)),
            refreshed_at: RwLock::new(refreshed_at),
            refresh_lock: Mutex::new(()),
            settings_notify: Notify::new(),
            hud: StdMutex::new(hud),
            pending_settings: StdMutex::new(None),
        }
    }

    pub fn data_dir_string(&self) -> String {
        self.config_dir.to_string_lossy().to_string()
    }

    pub async fn settings(&self) -> Settings {
        self.settings.read().await.clone()
    }

    pub async fn manual_token(&self, id: &str) -> Option<String> {
        self.credentials
            .read()
            .await
            .get(id)
            .cloned()
            .filter(|value| !value.trim().is_empty())
    }

    pub async fn set_token(&self, id: &str, token: Option<String>) {
        let clearing = !token
            .as_deref()
            .map(|value| !value.trim().is_empty())
            .unwrap_or(false);
        {
            let mut credentials = self.credentials.write().await;
            match token {
                Some(value) if !value.trim().is_empty() => {
                    credentials.insert(id.to_string(), value.trim().to_string());
                }
                _ => {
                    credentials.remove(id);
                }
            }
            if clearing {
                let mut labels = self.labels.write().await;
                labels.remove(id);
            }
        }
        self.persist_credentials().await;
    }

    pub async fn labels(&self) -> HashMap<String, String> {
        self.labels.read().await.clone()
    }

    /// Adds or updates an extra OpenCode Go account. Returns the account id and
    /// whether its token changed (so the caller can decide to fetch usage).
    pub async fn save_opencode_account(
        &self,
        account_id: Option<String>,
        label: String,
        token: String,
    ) -> Result<(String, bool), String> {
        let token = token.trim().to_string();
        let label = label.trim().to_string();
        if label.chars().count() > 24 {
            return Err("账号名称最多 24 个字符".into());
        }
        if label.chars().any(char::is_control) {
            return Err("账号名称不能包含控制字符".into());
        }
        if !token.is_empty() && (token.len() > 16_384 || token.chars().any(char::is_whitespace)) {
            return Err("令牌格式不正确：不应包含空白字符或换行".into());
        }

        let (id, token_changed) = {
            let mut credentials = self.credentials.write().await;
            let id = match account_id {
                Some(id) => {
                    let Some(index) = catalog::opencode_account_index(&id) else {
                        return Err("未知的 OpenCode 账号".into());
                    };
                    if index == 0 {
                        return Err("默认 OpenCode 账号请在普通凭据区域设置".into());
                    }
                    let existing = credentials
                        .get(&id)
                        .map(|value| !value.trim().is_empty())
                        .unwrap_or(false);
                    if token.is_empty() && !existing {
                        return Err("请填写 OpenCode Go API Key".into());
                    }
                    id
                }
                None => {
                    if token.is_empty() {
                        return Err("请填写 OpenCode Go API Key".into());
                    }
                    let free = (1..catalog::MAX_OPENCODE_ACCOUNTS)
                        .map(catalog::opencode_account_id)
                        .find(|id| {
                            !credentials
                                .get(id)
                                .map(|value| !value.trim().is_empty())
                                .unwrap_or(false)
                        });
                    free.ok_or_else(|| {
                        format!(
                            "最多支持 {} 个 OpenCode 账号",
                            catalog::MAX_OPENCODE_ACCOUNTS
                        )
                    })?
                }
            };
            let changed = !token.is_empty();
            if changed {
                credentials.insert(id.clone(), token);
            }
            {
                let mut labels = self.labels.write().await;
                if label.is_empty() {
                    labels.remove(&id);
                } else {
                    labels.insert(id.clone(), label);
                }
            }
            (id, changed)
        };

        self.persist_credentials().await;
        Ok((id, token_changed))
    }

    /// Removes an extra OpenCode account, its label and its history samples.
    pub async fn remove_opencode_account(&self, account_id: &str) -> Result<(), String> {
        let Some(index) = catalog::opencode_account_index(account_id) else {
            return Err("未知的 OpenCode 账号".into());
        };
        if index == 0 {
            return Err("默认 OpenCode 账号不能删除；可以清除手动令牌".into());
        }
        {
            let mut credentials = self.credentials.write().await;
            credentials.remove(account_id);
            let mut labels = self.labels.write().await;
            labels.remove(account_id);
        }
        self.persist_credentials().await;
        self.histories
            .write()
            .await
            .remove_provider(account_id);
        Ok(())
    }

    pub fn set_pending_settings(&self, provider_id: Option<String>) {
        if let Ok(mut pending) = self.pending_settings.lock() {
            *pending = Some(PendingSettings { provider_id });
        }
    }

    pub fn take_pending_settings(&self) -> Option<PendingSettings> {
        self.pending_settings.lock().ok()?.take()
    }

    async fn persist_credentials(&self) {
        let tokens = self.credentials.read().await.clone();
        let labels = self.labels.read().await.clone();
        let file = CredentialFile { tokens, labels };
        if let Ok(text) = serde_json::to_string(&file) {
            let path = self.config_dir.join("credentials.json");
            let _ = write_private(&path, &text);
        }
    }

    pub async fn update_settings(&self, next: Settings) -> Settings {
        let settings = next.sanitized();
        save_settings(&self.config_path, &settings);
        *self.settings.write().await = settings.clone();
        settings
    }

    pub async fn replace_providers(&self, providers: Vec<ProviderSnapshot>) {
        let refreshed_at = now_iso();
        let cache = ProviderCache {
            providers: providers.clone(),
            refreshed_at: Some(refreshed_at.clone()),
        };
        if let Ok(text) = serde_json::to_string(&cache) {
            let _ = write_private(&self.config_dir.join("snapshot.json"), &text);
        }
        *self.providers.write().await = providers;
        *self.refreshed_at.write().await = Some(refreshed_at);
    }

    pub async fn record_history(&self, providers: &[ProviderSnapshot]) {
        let mut histories = self.histories.write().await;
        histories.record(providers, crate::util::now_ms());
        histories.save();
    }

    pub async fn payload(&self) -> SnapshotPayload {
        let settings = self.settings.read().await.clone();
        let providers = self.providers.read().await.clone();
        let histories = self.histories.read().await.data().clone();
        let manual_tokens = self
            .credentials
            .read()
            .await
            .iter()
            .filter(|(id, token)| {
                catalog::is_provider_instance_id(id) && !token.trim().is_empty()
            })
            .map(|(id, _)| id.clone())
            .collect();
        let refreshed_at = self.refreshed_at.read().await.clone();
        SnapshotPayload {
            providers,
            histories,
            settings,
            manual_tokens,
            refreshed_at,
            app_version: env!("CARGO_PKG_VERSION").to_string(),
            data_dir: self.data_dir_string(),
            platform: std::env::consts::OS.to_string(),
            tray_extension_active: crate::tray::extension_active(),
        }
    }
}

fn save_settings(path: &PathBuf, settings: &Settings) {
    if let Ok(text) = serde_json::to_string_pretty(settings) {
        let _ = write_private(path, &text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::Meter;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir() -> PathBuf {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or(0);
        std::env::temp_dir().join(format!("ai-use-cache-test-{}-{stamp}", std::process::id()))
    }

    #[tokio::test]
    async fn provider_snapshot_cache_round_trips() {
        let dir = temp_dir();
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create temp dir");

        let cursor = ProviderSnapshot {
            id: "cursor".into(),
            name: "Cursor".into(),
            status: "ok".into(),
            plan: Some("Pro".into()),
            account: Some("test@example.com".into()),
            source: Some("test".into()),
            error: None,
            hint: None,
            updated_at: Some("2026-12-28T00:00:00+08:00".into()),
            primary_meter_id: Some("primary".into()),
            meters: vec![Meter::percent("primary", "Primary", 90.0, None, None)],
            accent: "#C7D2FE".into(),
        };

        let state = AppState::new(Client::new(), dir.clone());
        state.replace_providers(vec![cursor]).await;
        assert!(dir.join("snapshot.json").is_file());

        let restored = AppState::new(Client::new(), dir.clone());
        let payload = restored.payload().await;
        assert_eq!(payload.providers.len(), catalog::PROVIDERS.len());
        assert!(payload.refreshed_at.is_some());
        let cursor = payload
            .providers
            .iter()
            .find(|provider| provider.id == "cursor")
            .expect("cursor provider should be restored");
        assert_eq!(cursor.status, "ok");
        assert_eq!(cursor.primary_meter_id.as_deref(), Some("primary"));
        assert_eq!(
            cursor
                .meters
                .first()
                .and_then(|meter| meter.remaining_percent),
            Some(10.0)
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn opencode_accounts_persist_labels_tokens_and_removal() {
        let dir = temp_dir();
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create temp dir");

        let state = AppState::new(Client::new(), dir.clone());
        let (first_id, changed) = state
            .save_opencode_account(None, "  备用账号  ".into(), "  key-two  ".into())
            .await
            .expect("save first extra account");
        assert_eq!(first_id, "opencode-go-2");
        assert!(changed);

        // Updating the label without a new token keeps the existing token.
        let (same_id, changed) = state
            .save_opencode_account(Some("opencode-go-2".into()), "工作号".into(), " ".into())
            .await
            .expect("rename extra account");
        assert_eq!(same_id, "opencode-go-2");
        assert!(!changed);

        let payload = crate::refresh::sync_and_payload(&state).await;
        assert_eq!(
            payload.manual_tokens,
            vec!["opencode-go-2".to_string()]
        );
        assert_eq!(payload.providers.len(), catalog::PROVIDERS.len() + 1);
        let extra = payload
            .providers
            .iter()
            .find(|provider| provider.id == "opencode-go-2")
            .expect("extra account slot should exist");
        assert_eq!(extra.name, "OpenCode Go · 工作号");
        assert_eq!(extra.account.as_deref(), Some("工作号"));
        assert_eq!(extra.accent, "#5AC8FA");
        assert_eq!(extra.status, "unconfigured");

        // A fresh state restores the account slot from credentials + labels.
        let restored = AppState::new(Client::new(), dir.clone());
        let restored_payload = restored.payload().await;
        let extra = restored_payload
            .providers
            .iter()
            .find(|provider| provider.id == "opencode-go-2")
            .expect("extra account slot should survive restart");
        assert_eq!(extra.name, "OpenCode Go · 工作号");
        assert_eq!(extra.accent, "#5AC8FA");
        assert_eq!(
            restored.manual_token("opencode-go-2").await.as_deref(),
            Some("key-two")
        );
        let credential_text = fs::read_to_string(dir.join("credentials.json")).expect("credentials");
        assert!(credential_text.contains("\"labels\""));
        assert!(credential_text.contains("工作号"));

        restored
            .remove_opencode_account("opencode-go-2")
            .await
            .expect("remove extra account");
        let cleared_payload = crate::refresh::sync_and_payload(&restored).await;
        assert!(cleared_payload
            .providers
            .iter()
            .all(|provider| provider.id != "opencode-go-2"));
        assert!(restored.manual_token("opencode-go-2").await.is_none());
        let cleared = AppState::new(Client::new(), dir.clone());
        assert!(cleared
            .payload()
            .await
            .providers
            .iter()
            .all(|provider| provider.id != "opencode-go-2"));

        let _ = fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn opencode_account_validation_enforces_limits_and_default_account() {
        let dir = temp_dir();
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create temp dir");
        let state = AppState::new(Client::new(), dir.clone());

        assert!(state
            .save_opencode_account(None, "x".into(), "   ".into())
            .await
            .is_err());
        assert!(state
            .save_opencode_account(Some("opencode-go".into()), "x".into(), "key".into())
            .await
            .is_err());
        assert!(state
            .save_opencode_account(Some("opencode-go-9".into()), "x".into(), "key".into())
            .await
            .is_err());
        assert!(state
            .save_opencode_account(None, "x".into(), "key with space".into())
            .await
            .is_err());
        assert!(state
            .remove_opencode_account("opencode-go")
            .await
            .is_err());

        for index in 1..catalog::MAX_OPENCODE_ACCOUNTS {
            state
                .save_opencode_account(None, format!("账号 {index}"), format!("key-{index}"))
                .await
                .expect("account within limit");
        }
        assert!(state
            .save_opencode_account(None, "overflow".into(), "key-overflow".into())
            .await
            .is_err());

        let _ = fs::remove_dir_all(&dir);
    }
}
