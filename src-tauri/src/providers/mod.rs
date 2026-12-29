pub mod claude;
pub mod codex;
pub mod copilot;
pub mod credentials;
pub mod cursor;
pub mod cursor_token;
pub mod deepseek;
pub mod http;
pub mod opencode_go;

use crate::catalog;
use crate::models::{Meter, ProviderSnapshot};
use crate::util::now_iso;

pub fn unconfigured(id: &str) -> ProviderSnapshot {
    let meta = catalog::meta(id).expect("known provider id");
    ProviderSnapshot {
        id: meta.id.into(),
        name: meta.name.into(),
        status: "unconfigured".into(),
        plan: None,
        account: None,
        source: None,
        error: None,
        hint: Some(meta.hint.into()),
        updated_at: None,
        primary_meter_id: None,
        meters: Vec::new(),
        accent: meta.accent.into(),
    }
}

pub fn error_snapshot(id: &str, source: Option<String>, message: impl Into<String>) -> ProviderSnapshot {
    let meta = catalog::meta(id).expect("known provider id");
    ProviderSnapshot {
        id: meta.id.into(),
        name: meta.name.into(),
        status: "error".into(),
        plan: None,
        account: None,
        source,
        error: Some(message.into()),
        hint: None,
        updated_at: Some(now_iso()),
        primary_meter_id: None,
        meters: Vec::new(),
        accent: meta.accent.into(),
    }
}

pub fn ok_snapshot(
    id: &str,
    source: Option<String>,
    plan: Option<String>,
    account: Option<String>,
    meters: Vec<Meter>,
    preferred_primary: &[&str],
) -> ProviderSnapshot {
    let meta = catalog::meta(id).expect("known provider id");
    let primary_meter_id = pick_primary(&meters, preferred_primary);
    ProviderSnapshot {
        id: meta.id.into(),
        name: meta.name.into(),
        status: "ok".into(),
        plan,
        account,
        source,
        error: None,
        hint: None,
        updated_at: Some(now_iso()),
        primary_meter_id,
        meters,
        accent: meta.accent.into(),
    }
}

fn pick_primary(meters: &[Meter], preferred: &[&str]) -> Option<String> {
    for id in preferred {
        if let Some(meter) = meters.iter().find(|meter| meter.id == *id) {
            return Some(meter.id.clone());
        }
    }
    meters
        .iter()
        .find(|meter| meter.kind == "percent" && !meter.unlimited)
        .or_else(|| meters.first())
        .map(|meter| meter.id.clone())
}

pub fn non_empty(value: Option<String>) -> Option<String> {
    value
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}
