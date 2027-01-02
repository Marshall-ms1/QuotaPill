use std::collections::HashMap;

use futures::future::join_all;

use crate::catalog;
use crate::models::{ProviderSnapshot, SnapshotPayload};
use crate::providers::{self, claude, codebuddy, codex, copilot, cursor, deepseek, opencode_go};
use crate::state::AppState;

async fn fetch_provider(
    client: &reqwest::Client,
    id: &str,
    label: Option<&str>,
    manual: Option<&str>,
) -> ProviderSnapshot {
    match catalog::base_provider_id(id) {
        "claude" => claude::fetch(client, manual).await,
        "codex" => codex::fetch(client, manual).await,
        "cursor" => cursor::fetch(client, manual).await,
        "copilot" => copilot::fetch(client, manual).await,
        "opencode-go" => opencode_go::fetch_account(client, id, label, manual).await,
        "deepseek" => deepseek::fetch(client, manual).await,
        "codebuddy" => codebuddy::fetch(client, manual).await,
        _ => providers::error_snapshot(id, None, "未知平台"),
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

/// Rebuilds the provider list in catalog order using the current credentials,
/// labels and whichever snapshots were fetched. Accounts that are no longer
/// configured simply disappear; newly added accounts start as unconfigured
/// slots.
async fn rebuild_locked(
    state: &AppState,
    credentials: &HashMap<String, String>,
    labels: &HashMap<String, String>,
    fetched: &HashMap<String, ProviderSnapshot>,
) -> Vec<ProviderSnapshot> {
    let previous_all = state.providers.read().await.clone();
    let mut output = Vec::new();
    for id in catalog::configured_provider_ids(credentials) {
        let label = labels.get(&id).map(String::as_str);
        let previous = previous_all.iter().find(|provider| provider.id == id);
        let mut snapshot = match fetched.get(&id) {
            Some(snapshot) => preserve_last_good(snapshot.clone(), previous),
            None => previous
                .cloned()
                .unwrap_or_else(|| providers::unconfigured_instance(&id, label)),
        };
        providers::apply_account_identity(&mut snapshot, label);
        output.push(snapshot);
    }
    output
}

/// Must be called while holding `state.refresh_lock`.
async fn refresh_locked(state: &AppState, only: Option<&str>) {
    let settings = state.settings.read().await.clone();
    if settings.demo_mode {
        return;
    }
    let credentials = state.credentials.read().await.clone();
    let labels = state.labels.read().await.clone();
    let targets: Vec<String> = match only {
        Some(id) if catalog::is_provider_instance_id(id) => vec![id.to_string()],
        Some(_) => Vec::new(),
        None => catalog::configured_provider_ids(&credentials),
    };

    let futures = targets.iter().map(|id| {
        let client = state.http.clone();
        let manual = credentials.get(id).cloned();
        let label = labels.get(id).cloned();
        let id = id.clone();
        async move {
            let snapshot =
                fetch_provider(&client, &id, label.as_deref(), manual.as_deref()).await;
            (id, snapshot)
        }
    });
    let fetched: HashMap<String, ProviderSnapshot> = join_all(futures).await.into_iter().collect();

    let final_providers = rebuild_locked(state, &credentials, &labels, &fetched).await;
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

/// Rebuilds provider slots from the configured credentials without any network
/// request. Used after removing an account or renaming it.
pub async fn sync_and_payload(state: &AppState) -> SnapshotPayload {
    let _guard = state.refresh_lock.lock().await;
    let credentials = state.credentials.read().await.clone();
    let labels = state.labels.read().await.clone();
    let final_providers =
        rebuild_locked(state, &credentials, &labels, &HashMap::new()).await;
    if final_providers.iter().any(|provider| provider.is_ok()) {
        state.record_history(&final_providers).await;
    }
    state.replace_providers(final_providers).await;
    state.payload().await
}
