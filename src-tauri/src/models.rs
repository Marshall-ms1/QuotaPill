use serde::{Deserialize, Serialize};
use std::collections::HashMap;

use crate::catalog;

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Meter {
    pub id: String,
    pub label: String,
    /// "percent" or "balance"
    pub kind: String,
    pub used_percent: Option<f64>,
    pub remaining_percent: Option<f64>,
    pub used: Option<f64>,
    pub limit: Option<f64>,
    pub unit: Option<String>,
    pub resets_at: Option<String>,
    pub window_seconds: Option<f64>,
    pub balance: Option<f64>,
    pub currency: Option<String>,
    pub note: Option<String>,
    #[serde(default)]
    pub unlimited: bool,
}

impl Meter {
    pub fn percent(
        id: impl Into<String>,
        label: impl Into<String>,
        used_percent: f64,
        resets_at: Option<String>,
        window_seconds: Option<f64>,
    ) -> Self {
        let used = clamp_percent(used_percent);
        Self {
            id: id.into(),
            label: label.into(),
            kind: "percent".into(),
            used_percent: Some(used),
            remaining_percent: Some(round2(100.0 - used)),
            used: None,
            limit: None,
            unit: None,
            resets_at,
            window_seconds,
            balance: None,
            currency: None,
            note: None,
            unlimited: false,
        }
    }

    pub fn balance(
        id: impl Into<String>,
        label: impl Into<String>,
        balance: f64,
        currency: Option<String>,
        note: Option<String>,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            kind: "balance".into(),
            used_percent: None,
            remaining_percent: None,
            used: None,
            limit: None,
            unit: None,
            resets_at: None,
            window_seconds: None,
            balance: Some(balance),
            currency,
            note,
            unlimited: false,
        }
    }

    pub fn with_amounts(mut self, used: f64, limit: f64, unit: &str) -> Self {
        self.used = Some(used);
        self.limit = Some(limit);
        self.unit = Some(unit.to_string());
        self
    }

    pub fn with_note(mut self, note: impl Into<String>) -> Self {
        self.note = Some(note.into());
        self
    }

    pub fn unlimited(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            kind: "percent".into(),
            used_percent: Some(0.0),
            remaining_percent: Some(100.0),
            used: None,
            limit: None,
            unit: None,
            resets_at: None,
            window_seconds: None,
            balance: None,
            currency: None,
            note: Some("不限量".into()),
            unlimited: true,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderSnapshot {
    pub id: String,
    pub name: String,
    /// "ok", "unconfigured" or "error"
    pub status: String,
    pub plan: Option<String>,
    pub account: Option<String>,
    pub source: Option<String>,
    pub error: Option<String>,
    pub hint: Option<String>,
    pub updated_at: Option<String>,
    pub primary_meter_id: Option<String>,
    pub meters: Vec<Meter>,
    pub accent: String,
}

impl ProviderSnapshot {
    pub fn is_ok(&self) -> bool {
        self.status == "ok"
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistorySample {
    pub t: i64,
    pub v: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub refresh_minutes: u64,
    pub always_on_top: bool,
    pub launch_at_login: bool,
    pub demo_mode: bool,
    pub hud_edge: String,
    pub hud_hidden: bool,
    pub show_disconnected: bool,
    /// Provider ids hidden from the edge HUD by the user.
    pub hud_hidden_providers: Vec<String>,
    /// Whether the HUD starts as a single ring instead of the full column.
    pub hud_compact: bool,
    /// Provider shown in compact mode, or `None` to follow the tightest quota.
    pub hud_focus_provider: Option<String>,
    /// Whether the edge HUD uses the translucent glass treatment.
    #[serde(default = "default_true")]
    pub hud_glass: bool,
    /// Provider ids hidden from the taskbar/tray icons and tray menu.
    #[serde(default)]
    pub tray_hidden_providers: Vec<String>,
    /// Whether selected platforms are merged into one taskbar pill (needs
    /// the bundled GNOME Shell extension; without it the app falls back to
    /// separate tray icons).
    #[serde(default = "default_true")]
    pub tray_grouped: bool,
}

fn default_true() -> bool {
    true
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            refresh_minutes: 5,
            always_on_top: true,
            launch_at_login: false,
            demo_mode: false,
            hud_edge: "right".into(),
            hud_hidden: false,
            show_disconnected: true,
            hud_hidden_providers: Vec::new(),
            hud_compact: false,
            hud_focus_provider: None,
            hud_glass: true,
            tray_hidden_providers: Vec::new(),
            tray_grouped: true,
        }
    }
}

impl Settings {
    pub fn sanitized(mut self) -> Self {
        self.refresh_minutes = match self.refresh_minutes {
            1 | 5 | 15 | 30 | 60 => self.refresh_minutes,
            value if value < 1 => 1,
            value if value > 120 => 120,
            _ => 5,
        };
        if !matches!(self.hud_edge.as_str(), "left" | "right" | "top" | "bottom") {
            self.hud_edge = "right".into();
        }
        self.hud_hidden_providers =
            sanitize_provider_ids(std::mem::take(&mut self.hud_hidden_providers));
        self.hud_focus_provider = self
            .hud_focus_provider
            .take()
            .and_then(|id| {
                let base = catalog::base_provider_id(&id).to_string();
                catalog::is_provider_id(&base).then_some(base)
            });
        self.tray_hidden_providers =
            sanitize_provider_ids(std::mem::take(&mut self.tray_hidden_providers));
        self
    }
}

/// Visibility settings are per model family. OpenCode account instance ids
/// collapse to their base provider so hiding OpenCode hides every account.
fn sanitize_provider_ids(ids: Vec<String>) -> Vec<String> {
    let mut result: Vec<String> = Vec::new();
    for id in ids {
        let base = catalog::base_provider_id(&id);
        if catalog::is_provider_id(base) && !result.iter().any(|existing| existing == base) {
            result.push(base.to_string());
        }
    }
    result
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotPayload {
    pub providers: Vec<ProviderSnapshot>,
    pub histories: HashMap<String, Vec<HistorySample>>,
    pub settings: Settings,
    /// Provider ids whose token was entered by hand. Values are never sent to the UI.
    #[serde(default)]
    pub manual_tokens: Vec<String>,
    pub refreshed_at: Option<String>,
    pub app_version: String,
    pub data_dir: String,
    pub platform: String,
    /// Whether the bundled GNOME Shell grouped-tray extension is currently
    /// enabled and talking to the app.
    #[serde(default)]
    pub tray_extension_active: bool,
}

/// Result of adding or updating an extra OpenCode Go account.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenCodeAccountResult {
    pub account_id: String,
    pub snapshot: SnapshotPayload,
}

/// A settings request made from the HUD while the dashboard window is not
/// loaded yet. The dashboard consumes it after mounting and opens the modal.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingSettings {
    pub provider_id: Option<String>,
}

pub fn clamp_percent(value: f64) -> f64 {
    if !value.is_finite() {
        return 0.0;
    }
    value.clamp(0.0, 100.0)
}

pub fn round2(value: f64) -> f64 {
    if !value.is_finite() {
        return 0.0;
    }
    (value * 100.0).round() / 100.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_sanitize_hud_provider_visibility_and_focus() {
        let settings = Settings {
            hud_hidden_providers: vec![
                "cursor".into(),
                "unknown".into(),
                "cursor".into(),
                "deepseek".into(),
            ],
            hud_focus_provider: Some("unknown".into()),
            ..Settings::default()
        }
        .sanitized();
        assert_eq!(settings.hud_hidden_providers, vec!["cursor", "deepseek"]);
        assert_eq!(settings.hud_focus_provider, None);

        let focus = Settings {
            hud_focus_provider: Some("opencode-go".into()),
            ..Settings::default()
        }
        .sanitized();
        assert_eq!(focus.hud_focus_provider.as_deref(), Some("opencode-go"));
    }

    #[test]
    fn old_settings_json_gets_defaults_for_new_hud_fields() {
        let settings: Settings = serde_json::from_str(
            r#"{"refreshMinutes":15,"hudEdge":"left","hudHidden":true}"#,
        )
        .expect("legacy settings should still deserialize");
        assert_eq!(settings.refresh_minutes, 15);
        assert_eq!(settings.hud_edge, "left");
        assert!(settings.hud_hidden);
        assert!(settings.hud_hidden_providers.is_empty());
        assert!(!settings.hud_compact);
        assert_eq!(settings.hud_focus_provider, None);
        assert!(settings.hud_glass);
        assert!(settings.tray_hidden_providers.is_empty());
        assert!(settings.tray_grouped);
    }

    #[test]
    fn tray_settings_sanitize_selected_providers() {
        let settings = Settings {
            tray_hidden_providers: vec![
                "cursor".into(),
                "opencode-go-2".into(),
                "unknown".into(),
                "cursor".into(),
                "opencode-go".into(),
                "deepseek".into(),
            ],
            tray_grouped: false,
            ..Settings::default()
        }
        .sanitized();
        assert_eq!(
            settings.tray_hidden_providers,
            vec!["cursor", "opencode-go", "deepseek"]
        );
        assert!(!settings.tray_grouped);
    }

    #[test]
    fn account_instance_ids_collapse_to_model_visibility_and_focus() {
        let settings = Settings {
            hud_hidden_providers: vec!["opencode-go-3".into()],
            hud_focus_provider: Some("opencode-go-2".into()),
            ..Settings::default()
        }
        .sanitized();
        assert_eq!(settings.hud_hidden_providers, vec!["opencode-go"]);
        assert_eq!(settings.hud_focus_provider.as_deref(), Some("opencode-go"));

        let invalid = Settings {
            hud_focus_provider: Some("opencode-go-9".into()),
            ..Settings::default()
        }
        .sanitized();
        assert_eq!(invalid.hud_focus_provider, None);
    }
}
