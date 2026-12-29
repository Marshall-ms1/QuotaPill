use std::sync::atomic::{AtomicI8, AtomicU64, Ordering};
use std::time::Duration;

use tauri::{AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, Position, Size, WebviewWindow};

use crate::state::{AppState, HudDragOrigin};

static TRANSITION_MASK_GENERATION: AtomicU64 = AtomicU64::new(0);
static HUD_BACKEND_X11: AtomicI8 = AtomicI8::new(-1);
const TRANSITION_MASK_TIMEOUT: Duration = Duration::from_millis(2000);
const TRANSITION_MASK_RESTORE: Duration = Duration::from_millis(2000);
const HUD_FIXED_WIDTH: f64 = 664.0;
const HUD_FIXED_HEIGHT: f64 = 640.0;

#[derive(Clone, Copy, Debug)]
struct Rect {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

#[derive(Clone, Copy, Debug)]
struct ScreenGeometry {
    work: Rect,
    monitor: Rect,
    scale: f64,
}

fn screen_geometry(window: &WebviewWindow) -> Result<ScreenGeometry, String> {
    let monitor = window
        .current_monitor()
        .map_err(|error| error.to_string())?
        .or_else(|| window.primary_monitor().ok().flatten())
        .ok_or_else(|| "找不到可用显示器".to_string())?;
    let work = monitor.work_area();
    let position = monitor.position();
    let size = monitor.size();
    Ok(ScreenGeometry {
        work: Rect {
            x: work.position.x as f64,
            y: work.position.y as f64,
            width: work.size.width as f64,
            height: work.size.height as f64,
        },
        monitor: Rect {
            x: position.x as f64,
            y: position.y as f64,
            width: size.width as f64,
            height: size.height as f64,
        },
        scale: monitor.scale_factor(),
    })
}

fn dock_position(
    edge: &str,
    content_width: f64,
    content_height: f64,
    margin: f64,
    work: Rect,
    monitor: Rect,
) -> (f64, f64) {
    let monitor_center_x = monitor.x + monitor.width / 2.0;
    let monitor_center_y = monitor.y + monitor.height / 2.0;
    let (mut x, mut y) = match edge {
        "left" => (
            work.x + margin,
            monitor_center_y - content_height / 2.0,
        ),
        "top" => (
            monitor_center_x - content_width / 2.0,
            work.y + margin,
        ),
        "bottom" => (
            monitor_center_x - content_width / 2.0,
            work.y + work.height - content_height - margin,
        ),
        _ => (
            work.x + work.width - content_width - margin,
            monitor_center_y - content_height / 2.0,
        ),
    };
    let min_x = work.x + margin;
    let max_x = (work.x + work.width - content_width - margin).max(min_x);
    let min_y = work.y + margin;
    let max_y = (work.y + work.height - content_height - margin).max(min_y);
    x = x.clamp(min_x, max_x);
    y = y.clamp(min_y, max_y);
    (x, y)
}

fn logical_from_physical(value: f64, scale: f64) -> i32 {
    if scale > 0.0 {
        (value / scale).round() as i32
    } else {
        value.round() as i32
    }
}

fn log_hud_geometry(
    window: &WebviewWindow,
    edge: &str,
    offset: f64,
    width: f64,
    height: f64,
    scale: f64,
) {
    if std::env::var("AI_USE_DEBUG").ok().as_deref() != Some("1") {
        return;
    }
    if let (Ok(size), Ok(position)) = (window.outer_size(), window.outer_position()) {
        eprintln!(
            "QuotaPill geometry: edge={edge} offset={offset:.3} requested={width}x{height} scale={scale} actual={}x{} at {},{}",
            size.width, size.height, position.x, position.y
        );
    }
}

fn is_x11_backend(window: &WebviewWindow) -> bool {
    let cached = HUD_BACKEND_X11.load(Ordering::Acquire);
    if cached >= 0 {
        return cached == 1;
    }
    #[cfg(target_os = "linux")]
    {
        let target = window.clone();
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        let queued = window.run_on_main_thread(move || {
            use gtk::prelude::*;
            let _ = target;
            let x11 = gtk::gdk::Display::default()
                .map(|display| display.type_().name() == "GdkX11Display")
                .unwrap_or(false);
            let _ = tx.send(x11);
        });
        if queued.is_ok() {
            if let Ok(x11) = rx.recv_timeout(TRANSITION_MASK_TIMEOUT) {
                HUD_BACKEND_X11.store(if x11 { 1 } else { 0 }, Ordering::Release);
                return x11;
            }
        }
    }
    false
}

pub fn uses_fixed_layout(window: &WebviewWindow) -> bool {
    is_x11_backend(window)
}

fn fixed_window_dimensions(geometry: &ScreenGeometry) -> (f64, f64) {
    let logical_work_width = (geometry.work.width / geometry.scale).max(1.0);
    let logical_work_height = (geometry.work.height / geometry.scale).max(1.0);
    let width = HUD_FIXED_WIDTH.min((logical_work_width - 2.0).max(120.0));
    let height = HUD_FIXED_HEIGHT.min((logical_work_height - 2.0).max(120.0));
    (width, height)
}

fn apply_input_shape(
    window: &WebviewWindow,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
) -> Result<bool, String> {
    let target = window.clone();
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    window
        .run_on_main_thread(move || {
            #[cfg(target_os = "linux")]
            {
                use gtk::gdk::cairo::{RectangleInt, Region};
                use gtk::prelude::*;
                if let Ok(gtk_window) = target.gtk_window() {
                    if let Some(gdk_window) = gtk_window.window() {
                        let region = if width >= 0.5 && height >= 0.5 {
                            Region::create_rectangle(&RectangleInt::new(
                                x.round() as i32,
                                y.round() as i32,
                                width.round().max(1.0) as i32,
                                height.round().max(1.0) as i32,
                            ))
                        } else {
                            Region::create()
                        };
                        gdk_window.input_shape_combine_region(&region, 0, 0);
                        let _ = tx.send(true);
                        return;
                    }
                }
            }
            let _ = tx.send(false);
        })
        .map_err(|error| error.to_string())?;
    rx.recv_timeout(TRANSITION_MASK_TIMEOUT)
        .map_err(|_| "等待 HUD 输入区域设置超时".to_string())
}

/// The fixed-size HUD window must not intercept clicks in its transparent
/// margins. Start with an empty input shape; the renderer reports the visible
/// frame rectangle as soon as it has laid out.
pub fn initialize_click_through(window: &WebviewWindow) {
    if uses_fixed_layout(window) {
        let _ = apply_input_shape(window, 0.0, 0.0, 0.0, 0.0);
    }
}

pub fn set_frame_rect(
    window: &WebviewWindow,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
) -> Result<bool, String> {
    let x = if x.is_finite() { x.max(0.0) } else { 0.0 };
    let y = if y.is_finite() { y.max(0.0) } else { 0.0 };
    let width = if width.is_finite() { width.max(0.0) } else { 0.0 };
    let height = if height.is_finite() { height.max(0.0) } else { 0.0 };
    apply_input_shape(window, x, y, width, height)
}

pub fn cursor_over_rect(
    window: &WebviewWindow,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
) -> Result<Option<bool>, String> {
    if !x.is_finite() || !y.is_finite() || !width.is_finite() || !height.is_finite() {
        return Ok(None);
    }
    let Ok(cursor) = window.cursor_position() else {
        return Ok(None);
    };
    let Ok(position) = window.outer_position() else {
        return Ok(None);
    };
    let Ok(scale) = window.scale_factor() else {
        return Ok(None);
    };
    let left = position.x as f64 + x * scale;
    let top = position.y as f64 + y * scale;
    let inside = cursor.x >= left
        && cursor.x < left + width * scale
        && cursor.y >= top
        && cursor.y < top + height * scale;
    if std::env::var("AI_USE_DEBUG").ok().as_deref() == Some("1") {
        eprintln!(
            "QuotaPill hover probe: rect=({x:.1},{y:.1},{width:.1},{height:.1}) scale={scale} cursor=({:.1},{:.1}) window=({},{}) inside={inside}",
            cursor.x, cursor.y, position.x, position.y
        );
    }
    Ok(Some(inside))
}

fn apply_window_opacity_now(window: &WebviewWindow, opacity: f64) -> Result<bool, String> {
    let target = window.clone();
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    window
        .run_on_main_thread(move || {
            #[cfg(target_os = "linux")]
            {
                use gtk::prelude::*;
                if let Ok(gtk_window) = target.gtk_window() {
                    if let Some(gdk_window) = gtk_window.window() {
                        if gdk_window.display().type_().name() == "GdkX11Display" {
                            gdk_window.set_opacity(opacity.clamp(0.0, 1.0));
                            let _ = tx.send(true);
                            return;
                        }
                    }
                }
            }
            let _ = tx.send(false);
        })
        .map_err(|error| error.to_string())?;
    rx.recv_timeout(TRANSITION_MASK_TIMEOUT)
        .map_err(|_| "等待窗口透明度设置超时".to_string())
}

/// Composites the HUD window at zero opacity while its geometry changes. The
/// window server can briefly show an unpainted black rectangle (or stale
/// WebKit content) after a resize; hiding the whole window through the
/// compositor prevents those frames from becoming visible. The restore timer
/// guarantees the window cannot stay invisible if the renderer fails midway.
pub fn set_transition_mask(window: &WebviewWindow, masked: bool) -> Result<bool, String> {
    let generation = TRANSITION_MASK_GENERATION
        .fetch_add(1, Ordering::SeqCst)
        .wrapping_add(1);
    if !masked {
        return apply_window_opacity_now(window, 1.0);
    }
    if !apply_window_opacity_now(window, 0.0)? {
        return Ok(false);
    }
    let app = window.app_handle().clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(TRANSITION_MASK_RESTORE).await;
        if TRANSITION_MASK_GENERATION.load(Ordering::SeqCst) == generation {
            if let Some(hud) = app.get_webview_window("hud") {
                let _ = apply_window_opacity_now(&hud, 1.0);
            }
        }
    });
    Ok(true)
}

/// Sizes and docks the HUD window according to the renderer's last reported
/// logical size and the saved edge. Along the edge the HUD is centered on the
/// monitor (including the area under the top bar) and then clamped to the work
/// area so it never overlaps panels.
pub fn position_hud(window: &WebviewWindow, state: &AppState) -> Result<(), String> {
    let (edge, offset, width, height) = {
        let mut hud = state.hud.lock().map_err(|_| "HUD 状态锁异常".to_string())?;
        hud.suppress_until = std::time::Instant::now() + Duration::from_millis(500);
        (hud.edge.clone(), hud.offset, hud.width, hud.height)
    };
    let geometry = screen_geometry(window)?;
    let scale = geometry.scale;
    let fixed_layout = uses_fixed_layout(window);
    let (window_width, window_height) = if fixed_layout {
        fixed_window_dimensions(&geometry)
    } else {
        (width, height)
    };
    let content_width = window_width * scale;
    let content_height = window_height * scale;
    let margin = 1.0 * scale;
    let (x, y) = dock_position(
        &edge,
        content_width,
        content_height,
        margin,
        geometry.work,
        geometry.monitor,
    );
    let target_x = x.round() as i32;
    let target_y = y.round() as i32;
    let logical_width = window_width.round().max(1.0) as i32;
    let logical_height = window_height.round().max(1.0) as i32;

    // On X11, set the position and size in one request. Calling Tauri's
    // set_size() and set_position() separately makes GTK emit two configure
    // events: the window first moves with its old height, then resizes. With
    // the HUD centered on the screen edge that produces a visible one-frame
    // vertical jump when the detail card opens or closes.
    #[cfg(target_os = "linux")]
    {
        use gtk::prelude::*;

        let target = window.clone();
        let queued = window.run_on_main_thread(move || {
            if let Ok(gtk_window) = target.gtk_window() {
                if let Some(gdk_window) = gtk_window.window() {
                    if gdk_window.display().type_().name() == "GdkX11Display" {
                        gdk_window.move_resize(
                            logical_from_physical(target_x as f64, scale),
                            logical_from_physical(target_y as f64, scale),
                            logical_width,
                            logical_height,
                        );
                        return;
                    }
                }
            }
            // Native Wayland or an unexpected backend: keep the Tauri path.
            let _ = target.set_size(Size::Logical(LogicalSize::new(
                window_width,
                window_height,
            )));
            let _ = target.set_position(Position::Physical(PhysicalPosition::new(
                target_x, target_y,
            )));
        });
        if queued.is_ok() {
            log_hud_geometry(
                window,
                &edge,
                offset,
                window_width,
                window_height,
                scale,
            );
            return Ok(());
        }
    }

    window
        .set_size(Size::Logical(LogicalSize::new(
            window_width,
            window_height,
        )))
        .map_err(|error| error.to_string())?;
    window
        .set_position(Position::Physical(PhysicalPosition::new(
            target_x, target_y,
        )))
        .map_err(|error| error.to_string())?;
    log_hud_geometry(
        window,
        &edge,
        offset,
        window_width,
        window_height,
        scale,
    );
    Ok(())
}

/// After a user drag, dock the HUD to the center of the nearest screen edge of
/// the monitor it currently overlaps.
pub async fn snap_to_nearest_edge(app: AppHandle) {
    let Some(window) = app.get_webview_window("hud") else {
        return;
    };
    let state = app.state::<AppState>();
    let Ok(geometry) = screen_geometry(&window) else {
        return;
    };
    let work = geometry.work;
    // The HUD window is intentionally larger than its visible content so the
    // content can change without resizing the window. The pointer is still on
    // the capsule after a drag, so use its position to pick the nearest edge.
    let fallback = window
        .outer_position()
        .ok()
        .zip(window.outer_size().ok())
        .map(|(position, size)| {
            (
                position.x as f64 + size.width as f64 / 2.0,
                position.y as f64 + size.height as f64 / 2.0,
            )
        });
    let (center_x, center_y) = window
        .cursor_position()
        .map(|cursor| (cursor.x, cursor.y))
        .ok()
        .or(fallback)
        .unwrap_or((work.x + work.width / 2.0, work.y + work.height / 2.0));
    let distances = [
        ("left", center_x - work.x),
        ("right", work.x + work.width - center_x),
        ("top", center_y - work.y),
        ("bottom", work.y + work.height - center_y),
    ];
    let edge = distances
        .into_iter()
        .min_by(|left, right| left.1.partial_cmp(&right.1).unwrap_or(std::cmp::Ordering::Equal))
        .map(|(edge, _)| edge)
        .unwrap_or("right");
    {
        if let Ok(mut hud) = state.hud.lock() {
            hud.edge = edge.to_string();
            hud.offset = 0.5;
        }
    }
    let mut settings = state.settings().await;
    let edge_changed = settings.hud_edge != edge;
    if edge_changed {
        settings.hud_edge = edge.to_string();
        state.update_settings(settings).await;
    }
    let _ = position_hud(&window, &state);
    if edge_changed {
        let payload = state.payload().await;
        let _ = app.emit("quota-snapshot", payload);
    }
}

/// Debounces `Moved` events: a pause in native window dragging triggers a snap.
pub fn schedule_hud_snap(app: AppHandle) {
    let state = app.state::<AppState>();
    let sequence = match state.hud.lock() {
        Ok(mut hud) => {
            if std::time::Instant::now() < hud.suppress_until {
                return;
            }
            hud.move_seq = hud.move_seq.wrapping_add(1);
            hud.move_seq
        }
        Err(_) => return,
    };
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_millis(550)).await;
        let state = app.state::<AppState>();
        let still_latest = state
            .hud
            .lock()
            .map(|hud| hud.move_seq == sequence)
            .unwrap_or(false);
        if still_latest {
            snap_to_nearest_edge(app).await;
        }
    });
}

/// Starts a pointer-driven drag using the real desktop cursor position. This
/// avoids relying on the window manager's move-drag request, which is
/// unreliable for borderless and dock-type X11 windows.
pub fn begin_drag(window: &WebviewWindow, state: &AppState) -> Result<(), String> {
    let cursor = window.cursor_position().map_err(|error| error.to_string())?;
    let position = window.outer_position().map_err(|error| error.to_string())?;
    let mut hud = state.hud.lock().map_err(|_| "HUD 状态锁异常".to_string())?;
    hud.drag_origin = Some(HudDragOrigin {
        cursor_x: cursor.x,
        cursor_y: cursor.y,
        window_x: position.x,
        window_y: position.y,
    });
    hud.suppress_until = std::time::Instant::now() + Duration::from_millis(900);
    Ok(())
}

/// One frame of the custom drag. Cursor and window positions are physical
/// pixels, so this is independent of the current monitor scale factor.
pub fn update_drag(window: &WebviewWindow, state: &AppState) -> Result<(), String> {
    let origin = {
        let hud = state.hud.lock().map_err(|_| "HUD 状态锁异常".to_string())?;
        hud.drag_origin.clone()
    };
    let Some(origin) = origin else {
        return Ok(());
    };
    let cursor = window.cursor_position().map_err(|error| error.to_string())?;
    let next_x = origin.window_x as f64 + (cursor.x - origin.cursor_x);
    let next_y = origin.window_y as f64 + (cursor.y - origin.cursor_y);
    window
        .set_position(Position::Physical(PhysicalPosition::new(
            next_x.round() as i32,
            next_y.round() as i32,
        )))
        .map_err(|error| error.to_string())?;
    if let Ok(mut hud) = state.hud.lock() {
        hud.suppress_until = std::time::Instant::now() + Duration::from_millis(900);
    }
    Ok(())
}

pub fn finish_drag(state: &AppState) {
    if let Ok(mut hud) = state.hud.lock() {
        hud.drag_origin = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: f64, y: f64, width: f64, height: f64) -> Rect {
        Rect {
            x,
            y,
            width,
            height,
        }
    }

    #[test]
    fn dock_position_centers_along_the_whole_monitor() {
        let work = rect(0.0, 80.0, 3120.0, 2000.0);
        let monitor = rect(0.0, 0.0, 3120.0, 2080.0);

        let (x, y) = dock_position("left", 160.0, 600.0, 2.0, work, monitor);
        assert_eq!(x, 2.0);
        assert_eq!(y, 740.0);

        let (x, y) = dock_position("right", 160.0, 600.0, 2.0, work, monitor);
        assert_eq!(x, 2958.0);
        assert_eq!(y, 740.0);

        let (x, y) = dock_position("top", 160.0, 600.0, 2.0, work, monitor);
        assert_eq!(x, 1480.0);
        assert_eq!(y, 82.0);

        let (x, y) = dock_position("bottom", 160.0, 600.0, 2.0, work, monitor);
        assert_eq!(x, 1480.0);
        assert_eq!(y, 1478.0);
    }

    #[test]
    fn dock_position_clamps_an_oversized_hud_into_the_work_area() {
        let work = rect(0.0, 80.0, 800.0, 400.0);
        let monitor = rect(0.0, 0.0, 800.0, 520.0);
        let (x, y) = dock_position("left", 700.0, 600.0, 2.0, work, monitor);
        assert_eq!(x, 2.0);
        assert_eq!(y, 82.0);
    }

    #[test]
    fn gdk_coordinates_are_logical() {
        assert_eq!(logical_from_physical(2.0, 1.0), 2);
        assert_eq!(logical_from_physical(2.0, 2.0), 1);
        assert_eq!(logical_from_physical(124.0, 2.0), 62);
        assert_eq!(logical_from_physical(10.0, 0.0), 10);
    }
}
