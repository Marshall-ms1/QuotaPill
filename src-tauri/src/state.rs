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
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct ProviderCache {
    providers: Vec<ProviderSnapshot>,
    refreshed_at: Option<String>,
}

fn unconfigured_providers() -> Vec<ProviderSnapshot> {
    catalog::PROVIDERS
        .iter()
        .map(|meta| providers::unconfigured(meta.id))
        .collect()
}

fn restore_cached_providers(cached: &[ProviderSnapshot]) -> Vec<ProviderSnapshot> {
    catalog::PROVIDERS
        .iter()
        .map(|meta| {
            cached
                .iter()
                .find(|provider| provider.id == meta.id)
                .cloned()
                .unwrap_or_else(|| providers::unconfigured(meta.id))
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

        let credentials = fs::read_to_string(&credentials_path)
            .ok()
            .and_then(|text| serde_json::from_str::<CredentialFile>(&text).ok())
            .map(|file| file.tokens)
            .unwrap_or_default();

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
                    restore_cached_providers(&cache.providers),
                    cache.refreshed_at,
                )
            })
            .unwrap_or_else(|| (unconfigured_providers(), None));
        let hud = HudGeometry::from_settings(&settings);

        Self {
            config_dir,
            config_path,
            first_run,
            http,
            settings: RwLock::new(settings),
            credentials: RwLock::new(credentials),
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
        }
        self.persist_credentials().await;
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
        let file = CredentialFile { tokens };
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
            .filter(|(id, token)| catalog::is_provider_id(id) && !token.trim().is_empty())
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
}
