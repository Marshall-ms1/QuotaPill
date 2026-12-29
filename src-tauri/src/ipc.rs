//! Minimal local IPC for the bundled GNOME Shell tray extension.
//!
//! The extension sends one-line commands over a Unix socket in the user
//! runtime directory. It never carries credentials; it only triggers UI and
//! refresh actions that the menu could already perform.

use std::path::PathBuf;

use tauri::{AppHandle, Manager};

use crate::state::AppState;

fn runtime_app_dir() -> PathBuf {
    if let Some(runtime) = std::env::var_os("XDG_RUNTIME_DIR").filter(|value| !value.is_empty()) {
        PathBuf::from(runtime).join("com.aiuse.hud")
    } else {
        crate::tray::app_cache_dir()
    }
}

pub fn socket_path() -> PathBuf {
    runtime_app_dir().join("ipc.sock")
}

pub fn spawn(app: AppHandle) {
    #[cfg(unix)]
    tauri::async_runtime::spawn(async move {
        use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
        use tokio::net::UnixListener;

        let path = socket_path();
        if let Some(parent) = path.parent() {
            if let Err(error) = std::fs::create_dir_all(parent) {
                eprintln!("QuotaPill: could not create tray IPC directory: {error}");
                return;
            }
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = std::fs::set_permissions(parent, std::fs::Permissions::from_mode(0o700));
            }
        }
        let _ = std::fs::remove_file(&path);
        let listener = match UnixListener::bind(&path) {
            Ok(listener) => listener,
            Err(error) => {
                eprintln!("QuotaPill: could not bind tray IPC socket: {error}");
                return;
            }
        };
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
        }

        loop {
            match listener.accept().await {
                Ok((stream, _peer)) => {
                    let app = app.clone();
                    tauri::async_runtime::spawn(async move {
                        let (reader, mut writer) = stream.into_split();
                        let mut lines = BufReader::new(reader).lines();
                        while let Ok(Some(line)) = lines.next_line().await {
                            let handled = handle_command(&app, line.trim()).await;
                            let reply: &[u8] = if handled { b"ok\n" } else { b"error\n" };
                            if writer.write_all(reply).await.is_err() {
                                break;
                            }
                            let _ = writer.flush().await;
                        }
                    });
                }
                Err(error) => {
                    eprintln!("QuotaPill: tray IPC listener stopped: {error}");
                    break;
                }
            }
        }
    });

    #[cfg(not(unix))]
    let _ = app;
}

async fn handle_command(app: &AppHandle, command: &str) -> bool {
    match command {
        "open" => {
            crate::show_dashboard(app);
            true
        }
        "refresh" => {
            let _ = crate::refresh_and_emit(app, None).await;
            true
        }
        "toggle-hud" => {
            let state = app.state::<AppState>();
            let mut settings = state.settings().await;
            settings.hud_hidden = !settings.hud_hidden;
            crate::update_settings_and_emit(app, settings).await.is_ok()
        }
        "tray-sync" => {
            let payload = app.state::<AppState>().payload().await;
            crate::update_trays(app, &payload);
            true
        }
        "quit" => {
            app.exit(0);
            true
        }
        _ => false,
    }
}
