pub mod catalog;
pub mod history;
pub mod hud;
pub mod ipc;
pub mod models;
pub mod providers;
pub mod refresh;
pub mod state;
pub mod tray;
pub mod util;

use std::time::Duration;
use std::collections::HashSet;

use reqwest::Client;
use tauri::menu::MenuEvent;
use tauri::tray::TrayIconBuilder;
use tauri::{
    AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent,
};
use tauri_plugin_autostart::ManagerExt as AutostartManagerExt;

use crate::models::{OpenCodeAccountResult, PendingSettings, Settings, SnapshotPayload};
use crate::state::AppState;

static TRAY_SYNC_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

async fn refresh_and_emit(app: &AppHandle, provider: Option<String>) -> SnapshotPayload {
    let state = app.state::<AppState>();
    let payload = refresh::refresh_and_payload(&state, provider.as_deref()).await;
    let _ = app.emit("quota-snapshot", &payload);
    update_trays(app, &payload);
    payload
}

fn ensure_dashboard(app: &AppHandle) -> tauri::Result<WebviewWindow> {
    if let Some(window) = app.get_webview_window("dashboard") {
        return Ok(window);
    }
    WebviewWindowBuilder::new(app, "dashboard", WebviewUrl::App("index.html".into()))
        .title("QuotaPill")
        .inner_size(1280.0, 860.0)
        .min_inner_size(1040.0, 700.0)
        .resizable(true)
        .decorations(false)
        .shadow(true)
        .center()
        .visible(false)
        .background_color(tauri::window::Color(7, 8, 12, 255))
        .build()
}

fn show_dashboard(app: &AppHandle) {
    match ensure_dashboard(app) {
        Ok(window) => {
            let _ = window.show();
            let _ = window.unminimize();
            let _ = window.set_focus();
        }
        Err(error) => eprintln!("QuotaPill: could not open the dashboard window: {error}"),
    }
}

fn apply_hud_visibility(app: &AppHandle, state: &AppState, visible: bool) {
    if let Some(window) = app.get_webview_window("hud") {
        if visible {
            let _ = window.show();
            let _ = hud::position_hud(&window, state);
        } else {
            let _ = window.hide();
        }
    }
}

fn configure_hud_window(window: &WebviewWindow) {
    // Keep the HUD present on every workspace. On Linux X11 this adds the
    // sticky state; Dock window type also helps compositors treat it as a
    // panel without a client-side frame or shadow.
    let _ = window.set_visible_on_all_workspaces(true);
    #[cfg(target_os = "linux")]
    {
        use gtk::prelude::*;
        if let Ok(gtk_window) = window.gtk_window() {
            gtk_window.set_decorated(false);
            gtk_window.set_skip_taskbar_hint(true);
            gtk_window.set_skip_pager_hint(true);
            gtk_window.set_type_hint(gtk::gdk::WindowTypeHint::Dock);
        }
    }
    hud::initialize_click_through(window);
}

async fn update_settings_and_emit(app: &AppHandle, next: Settings) -> Result<SnapshotPayload, String> {
    let state = app.state::<AppState>();
    let before = state.settings().await;

    // Apply the only OS-level setting first. If the OS refuses it, leave the
    // saved settings untouched so the UI can stay in sync with reality.
    if before.launch_at_login != next.launch_at_login {
        let outcome = if next.launch_at_login {
            app.autolaunch().enable()
        } else {
            app.autolaunch().disable()
        };
        if let Err(error) = outcome {
            return Err(format!("无法更新开机自动启动设置：{error}"));
        }
    }

    let after = state.update_settings(next).await;

    if let Some(window) = app.get_webview_window("hud") {
        if before.always_on_top != after.always_on_top {
            let _ = window.set_always_on_top(after.always_on_top);
        }
        if before.hud_hidden != after.hud_hidden {
            apply_hud_visibility(app, &state, !after.hud_hidden);
        }
        if before.hud_edge != after.hud_edge {
            if let Ok(mut geometry) = state.hud.lock() {
                geometry.edge = after.hud_edge.clone();
                geometry.offset = 0.5;
            }
            let _ = hud::position_hud(&window, &state);
        }
    }

    state.settings_notify.notify_one();

    if before.demo_mode && !after.demo_mode {
        Ok(refresh_and_emit(app, None).await)
    } else {
        let payload = state.payload().await;
        let _ = app.emit("quota-snapshot", &payload);
        update_trays(app, &payload);
        Ok(payload)
    }
}

#[tauri::command]
async fn ui_view(window: WebviewWindow) -> String {
    window.label().to_string()
}

#[tauri::command]
async fn snapshot_get(
    app: AppHandle,
    state: State<'_, AppState>,
    force: bool,
) -> Result<SnapshotPayload, String> {
    let payload = refresh::get_snapshot_payload(&state, force).await;
    let _ = app.emit("quota-snapshot", &payload);
    update_trays(&app, &payload);
    Ok(payload)
}

#[tauri::command]
async fn quota_refresh(app: AppHandle, provider: Option<String>) -> Result<SnapshotPayload, String> {
    if let Some(id) = &provider {
        if !catalog::is_provider_instance_id(id) {
            return Err("未知平台".into());
        }
    }
    Ok(refresh_and_emit(&app, provider).await)
}

#[tauri::command]
async fn settings_update(
    app: AppHandle,
    settings: Settings,
) -> Result<SnapshotPayload, String> {
    update_settings_and_emit(&app, settings).await
}

#[tauri::command]
async fn token_save(
    app: AppHandle,
    state: State<'_, AppState>,
    provider_id: String,
    token: String,
) -> Result<SnapshotPayload, String> {
    if !catalog::is_provider_instance_id(&provider_id) {
        return Err("未知平台".into());
    }
    let token = token.trim();
    if token.is_empty() {
        return Err("令牌不能为空".into());
    }
    if token.len() > 16_384 || token.chars().any(char::is_whitespace) {
        return Err("令牌格式不正确：不应包含空白字符或换行".into());
    }
    state.set_token(&provider_id, Some(token.to_string())).await;
    if state.settings().await.demo_mode {
        let payload = state.payload().await;
        let _ = app.emit("quota-snapshot", &payload);
        update_trays(&app, &payload);
        Ok(payload)
    } else {
        Ok(refresh_and_emit(&app, Some(provider_id)).await)
    }
}

#[tauri::command]
async fn token_clear(
    app: AppHandle,
    state: State<'_, AppState>,
    provider_id: String,
) -> Result<SnapshotPayload, String> {
    if !catalog::is_provider_instance_id(&provider_id) {
        return Err("未知平台".into());
    }
    state.set_token(&provider_id, None).await;
    if state.settings().await.demo_mode {
        let payload = state.payload().await;
        let _ = app.emit("quota-snapshot", &payload);
        update_trays(&app, &payload);
        Ok(payload)
    } else {
        Ok(refresh_and_emit(&app, Some(provider_id)).await)
    }
}

#[tauri::command]
async fn opencode_account_save(
    app: AppHandle,
    state: State<'_, AppState>,
    account_id: Option<String>,
    label: String,
    token: String,
) -> Result<OpenCodeAccountResult, String> {
    let (id, token_changed) = state.save_opencode_account(account_id, label, token).await?;
    let payload = if state.settings().await.demo_mode || !token_changed {
        let payload = refresh::sync_and_payload(&state).await;
        let _ = app.emit("quota-snapshot", &payload);
        update_trays(&app, &payload);
        payload
    } else {
        refresh_and_emit(&app, Some(id.clone())).await
    };
    Ok(OpenCodeAccountResult {
        account_id: id,
        snapshot: payload,
    })
}

#[tauri::command]
async fn opencode_account_remove(
    app: AppHandle,
    state: State<'_, AppState>,
    account_id: String,
) -> Result<SnapshotPayload, String> {
    state.remove_opencode_account(&account_id).await?;
    let payload = refresh::sync_and_payload(&state).await;
    let _ = app.emit("quota-snapshot", &payload);
    update_trays(&app, &payload);
    Ok(payload)
}

#[tauri::command]
async fn open_settings(app: AppHandle, provider_id: Option<String>) -> Result<(), String> {
    if let Some(id) = &provider_id {
        if !catalog::is_provider_instance_id(id) {
            return Err("未知平台".into());
        }
    }
    let dashboard_loaded = app.get_webview_window("dashboard").is_some();
    if !dashboard_loaded {
        // A fresh dashboard has not mounted its event listeners yet. Hand the
        // request over through state so the first render can consume it.
        app.state::<AppState>()
            .set_pending_settings(provider_id.clone());
    }
    show_dashboard(&app);
    if dashboard_loaded {
        let _ = app.emit(
            "ui-open-settings",
            serde_json::json!({ "providerId": provider_id }),
        );
    }
    Ok(())
}

#[tauri::command]
async fn open_dashboard(app: AppHandle) -> Result<(), String> {
    show_dashboard(&app);
    Ok(())
}

#[tauri::command]
async fn hud_resize(
    window: WebviewWindow,
    state: State<'_, AppState>,
    width: f64,
    height: f64,
) -> Result<(), String> {
    if window.label() != "hud" {
        return Err("只有 HUD 窗口可以调整尺寸".into());
    }
    if !width.is_finite() || !height.is_finite() {
        return Err("无效的 HUD 尺寸".into());
    }
    let width = width.clamp(40.0, 900.0);
    let height = height.clamp(40.0, 900.0);
    {
        let mut geometry = state.hud.lock().map_err(|_| "HUD 状态锁异常".to_string())?;
        geometry.width = width;
        geometry.height = height;
    }
    if std::env::var("AI_USE_DEBUG").ok().as_deref() == Some("1") {
        eprintln!("QuotaPill hud_resize: {width}x{height}");
    }
    if hud::uses_fixed_layout(&window) {
        return Ok(());
    }
    hud::position_hud(&window, &state)
}

#[tauri::command]
async fn hud_uses_fixed_layout(window: WebviewWindow) -> Result<bool, String> {
    if window.label() != "hud" {
        return Err("只有 HUD 窗口使用固定布局".into());
    }
    Ok(hud::uses_fixed_layout(&window))
}

#[tauri::command]
async fn hud_frame_rect(
    window: WebviewWindow,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
) -> Result<bool, String> {
    if window.label() != "hud" {
        return Err("只有 HUD 窗口可以更新输入区域".into());
    }
    hud::set_frame_rect(&window, x, y, width, height)
}

#[tauri::command]
async fn hud_cursor_over_capsule(
    window: WebviewWindow,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
) -> Result<Option<bool>, String> {
    if window.label() != "hud" {
        return Err("只有 HUD 窗口可以查询指针位置".into());
    }
    hud::cursor_over_rect(&window, x, y, width, height)
}

#[tauri::command]
async fn hud_drag_start(
    window: WebviewWindow,
    state: State<'_, AppState>,
) -> Result<(), String> {
    if window.label() != "hud" {
        return Err("只有 HUD 窗口可以拖动".into());
    }
    hud::begin_drag(&window, &state)
}

#[tauri::command]
async fn hud_set_transition_mask(window: WebviewWindow, masked: bool) -> Result<bool, String> {
    if window.label() != "hud" {
        return Err("只有 HUD 窗口可以切换过渡遮罩".into());
    }
    hud::set_transition_mask(&window, masked)
}

#[tauri::command]
async fn hud_drag_update(
    window: WebviewWindow,
    state: State<'_, AppState>,
) -> Result<(), String> {
    if window.label() != "hud" {
        return Err("只有 HUD 窗口可以拖动".into());
    }
    hud::update_drag(&window, &state)
}

#[tauri::command]
async fn hud_drag_end(
    app: AppHandle,
    window: WebviewWindow,
    state: State<'_, AppState>,
) -> Result<(), String> {
    if window.label() != "hud" {
        return Err("只有 HUD 窗口可以拖动".into());
    }
    hud::finish_drag(&state);
    hud::snap_to_nearest_edge(app).await;
    Ok(())
}

#[tauri::command]
async fn window_minimize(window: WebviewWindow) -> Result<(), String> {
    if window.label() != "dashboard" {
        return Err("该窗口不能最小化".into());
    }
    window.minimize().map_err(|error| error.to_string())
}

#[tauri::command]
async fn window_toggle_maximize(window: WebviewWindow) -> Result<bool, String> {
    if window.label() != "dashboard" {
        return Err("该窗口不能最大化".into());
    }
    let maximized = window.is_maximized().map_err(|error| error.to_string())?;
    if maximized {
        window.unmaximize().map_err(|error| error.to_string())?;
    } else {
        window.maximize().map_err(|error| error.to_string())?;
    }
    window.is_maximized().map_err(|error| error.to_string())
}

#[tauri::command]
async fn window_close(window: WebviewWindow) -> Result<(), String> {
    if window.label() != "dashboard" {
        return Err("该窗口不能关闭".into());
    }
    window.close().map_err(|error| error.to_string())
}

#[tauri::command]
fn take_pending_settings(state: State<'_, AppState>) -> Option<PendingSettings> {
    state.take_pending_settings()
}

fn handle_tray_menu_event(app: &AppHandle, event: MenuEvent) {
    let id = event.id().as_ref();
    if id.starts_with("tray_provider:") {
        show_dashboard(app);
        return;
    }
    match id {
        "toggle_hud" => {
            let app = app.clone();
            tauri::async_runtime::spawn(async move {
                let state = app.state::<AppState>();
                let mut settings = state.settings().await;
                settings.hud_hidden = !settings.hud_hidden;
                let _ = update_settings_and_emit(&app, settings).await;
            });
        }
        "dashboard" => show_dashboard(app),
        "refresh" => {
            let app = app.clone();
            tauri::async_runtime::spawn(async move {
                let _ = refresh_and_emit(&app, None).await;
            });
        }
        "quit" => app.exit(0),
        _ => {}
    }
}

fn update_trays(app: &AppHandle, payload: &SnapshotPayload) {
    if let Err(error) = sync_trays(app, payload) {
        eprintln!("QuotaPill: tray icons are unavailable: {error}");
    }
}

fn sync_trays(app: &AppHandle, payload: &SnapshotPayload) -> tauri::Result<()> {
    let _guard = TRAY_SYNC_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let extension_active = tray::extension_active();
    if extension_active {
        if let Err(error) = tray::write_state(payload) {
            eprintln!("QuotaPill: could not write grouped tray state: {error}");
        }
    }
    let desired = tray::desired_tray_icons(payload, extension_active);

    let tooltip = tray::tooltip_text(payload);
    let mut desired_ids = HashSet::new();
    for (id, spec) in desired {
        desired_ids.insert(id.clone());
        let icon = tray::make_icon(&spec);
        let menu = tray::build_menu(app, payload)?;
        if let Some(existing) = app.tray_by_id(&id) {
            let _ = existing.set_menu(Some(menu));
            let _ = existing.set_icon(Some(icon));
            let _ = existing.set_tooltip(Some(tooltip.clone()));
        } else {
            TrayIconBuilder::with_id(id)
                .tooltip(tooltip.clone())
                .menu(&menu)
                .show_menu_on_left_click(true)
                .icon(icon)
                .build(app)?;
        }
    }

    let mut known: Vec<String> = vec![tray::TRAY_ID.to_string()];
    known.extend(
        catalog::all_provider_instance_ids()
            .iter()
            .map(|id| tray::provider_tray_id(id)),
    );
    for id in known {
        if !desired_ids.contains(&id) && app.tray_by_id(&id).is_some() {
            app.remove_tray_by_id(&id);
        }
    }
    Ok(())
}

async fn poll_loop(app: AppHandle) {
    loop {
        let state = app.state::<AppState>();
        let minutes = state.settings.read().await.refresh_minutes;
        tokio::select! {
            _ = tokio::time::sleep(Duration::from_secs(minutes * 60)) => {
                let demo = state.settings.read().await.demo_mode;
                if !demo {
                    let _ = refresh_and_emit(&app, None).await;
                }
            }
            _ = state.settings_notify.notified() => {}
        }
    }
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            // A login-startup instance should not pop open the dashboard if
            // another copy is already running.
            if args.iter().any(|arg| arg == "--autostart") {
                return;
            }
            let handle = app.clone();
            let _ = app.run_on_main_thread(move || show_dashboard(&handle));
        }))
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec!["--autostart"]),
        ))
        .setup(|app| {
            let config_dir = std::env::var_os("AI_USE_HOME")
                .filter(|value| !value.is_empty())
                .map(std::path::PathBuf::from)
                .unwrap_or(app.path().app_config_dir()?);
            let http = Client::builder()
                .user_agent("QuotaPill-HUD/0.1")
                .timeout(Duration::from_secs(20))
                .build()?;
            let state = AppState::new(http, config_dir);
            let first_run = state.first_run;
            let initial_settings = tauri::async_runtime::block_on(state.settings());
            app.manage(state);
            app.handle().on_menu_event(handle_tray_menu_event);

            if let Some(window) = app.get_webview_window("hud") {
                let _ = window.set_always_on_top(initial_settings.always_on_top);
                configure_hud_window(&window);
                if !initial_settings.hud_hidden {
                    let _ = window.show();
                    let state_ref = app.state::<AppState>();
                    let _ = hud::position_hud(&window, &state_ref);
                }
            }

            #[cfg(target_os = "macos")]
            {
                let menu = tauri::menu::Menu::default(app.handle())?;
                app.set_menu(menu)?;
            }

            let initial_payload = {
                let state_ref = app.state::<AppState>();
                tauri::async_runtime::block_on(state_ref.payload())
            };
            ipc::spawn(app.handle().clone());
            update_trays(app.handle(), &initial_payload);

            // Populate the snapshot (and the on-disk cache) without blocking
            // the first window paint. Cached providers from the previous run
            // are already available to the renderer.
            let startup_handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                let state = startup_handle.state::<AppState>();
                if !state.settings().await.demo_mode {
                    let _ = refresh_and_emit(&startup_handle, None).await;
                }
            });

            let autostart = std::env::args().any(|argument| argument == "--autostart");
            if first_run || !autostart {
                show_dashboard(app.handle());
            }

            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                poll_loop(handle).await;
            });

            Ok(())
        })
        .on_window_event(|window, event| match (window.label(), event) {
            ("hud", WindowEvent::Moved(_)) => {
                hud::schedule_hud_snap(window.app_handle().clone());
            }
            _ => {}
        })
        .invoke_handler(tauri::generate_handler![
            ui_view,
            snapshot_get,
            quota_refresh,
            settings_update,
            token_save,
            token_clear,
            opencode_account_save,
            opencode_account_remove,
            open_settings,
            open_dashboard,
            hud_resize,
            hud_uses_fixed_layout,
            hud_frame_rect,
            hud_cursor_over_capsule,
            hud_set_transition_mask,
            hud_drag_start,
            hud_drag_update,
            hud_drag_end,
            window_minimize,
            window_toggle_maximize,
            window_close,
            take_pending_settings
        ])
        .run(tauri::generate_context!())
        .expect("error while running QuotaPill");
}
