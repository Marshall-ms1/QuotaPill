use futures::future::join_all;

use crate::catalog;
use crate::models::{ProviderSnapshot, SnapshotPayload};
use crate::providers::{claude, codex, copilot, cursor, deepseek, opencode_go};
use crate::state::AppState;

async fn fetch_provider(client: &reqwest::Client, id: &str, manual: Option<&str>) -> ProviderSnapshot {
    match id {
        "claude" => claude::fetch(client, manual).await,
        "codex" => codex::fetch(client, manual).await,
        "cursor" => cursor::fetch(client, manual).await,
        "copilot" => copilot::fetch(client, manual).await,
        "opencode-go" => opencode_go::fetch(client, manual).await,
        "deepseek" => deepseek::fetch(client, manual).await,
        other => crate::providers::error_snapshot(other, None, "未知平台"),
    }
}

fn preserve_last_good(new: ProviderSnapshot, previous: Option<&ProviderSnapshot>) -> ProviderSnapshot {
    if new.status != "error" {
        return new;
    }
    let Some(previous) = previous.filter(|snapshot| snapshot.status == "ok") else {
        return new;
    };
    ProviderSnapshot {
        plan: previous.plan.clone(),
        account: previous.account.clone(),
        source: new.source.clone().or_else(|| previous.source.clone()),
        primary_meter_id: previous.primary_meter_id.clone(),
        meters: previous.meters.clone(),
        ..new
    }
}

/// Must be called while holding `state.refresh_lock`.
async fn refresh_locked(state: &AppState, only: Option<&str>) {
    let settings = state.settings.read().await.clone();
    if settings.demo_mode {
        return;
    }
    let credentials = state.credentials.read().await.clone();
    let ids: Vec<&str> = match only {
        Some(id) if catalog::is_provider_id(id) => vec![id],
        Some(_) => Vec::new(),
        None => catalog::PROVIDERS.iter().map(|meta| meta.id).collect(),
    };
    if ids.is_empty() {
        return;
    }

    let futures = ids.iter().map(|id| {
        let client = state.http.clone();
        let manual = credentials.get(*id).cloned();
        let id = id.to_string();
        async move {
            let snapshot = fetch_provider(&client, &id, manual.as_deref()).await;
            (id, snapshot)
        }
    });
    let fetched = join_all(futures).await;
    let previous_all = state.providers.read().await.clone();

    let final_providers: Vec<ProviderSnapshot> = if only.is_some() && ids.len() == 1 {
        let mut existing = previous_all;
        for (id, snapshot) in fetched {
            let previous = existing.iter().find(|provider| provider.id == id);
            let merged = preserve_last_good(snapshot, previous);
            if let Some(slot) = existing.iter_mut().find(|provider| provider.id == id) {
                *slot = merged;
            } else {
                existing.push(merged);
            }
        }
        existing
    } else {
        let fetched: Vec<(String, ProviderSnapshot)> = fetched;
        catalog::PROVIDERS
            .iter()
            .map(|meta| {
                let previous = previous_all.iter().find(|provider| provider.id == meta.id);
                fetched
                    .iter()
                    .find(|(id, _)| id == meta.id)
                    .map(|(_, snapshot)| preserve_last_good(snapshot.clone(), previous))
                    .unwrap_or_else(|| {
                        previous
                            .cloned()
                            .unwrap_or_else(|| crate::providers::unconfigured(meta.id))
                    })
            })
            .collect()
    };

    if final_providers.iter().any(|provider| provider.is_ok()) {
        state.record_history(&final_providers).await;
    }
    state.replace_providers(final_providers).await;
}

/// Refreshes one or all providers and returns the new snapshot payload. In demo
/// mode no network request is made; the renderer supplies its own demo data.
pub async fn refresh_and_payload(state: &AppState, only: Option<&str>) -> SnapshotPayload {
    let _guard = state.refresh_lock.lock().await;
    refresh_locked(state, only).await;
    state.payload().await
}

/// Returns the current snapshot without waiting for a network refresh. A forced
/// request still refreshes synchronously; the startup refresh is scheduled in
/// the background so opening a window never has to wait for slow providers.
pub async fn get_snapshot_payload(state: &AppState, force: bool) -> SnapshotPayload {
    if force {
        let _guard = state.refresh_lock.lock().await;
        refresh_locked(state, None).await;
    }
    state.payload().await
}
