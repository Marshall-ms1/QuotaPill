use std::f64::consts::TAU;
use std::path::{Path, PathBuf};

use base64::Engine as _;
use serde::Serialize;
use tauri::image::Image;
use tauri::menu::{IsMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::{AppHandle, Wry};

use crate::catalog;
use crate::providers::credentials::home_dir;
use crate::models::{Meter, ProviderSnapshot, SnapshotPayload};

pub const TRAY_ID: &str = "ai-use-tray";
pub const EXTENSION_UUID: &str = "ai-use-tray@aiuse.local";
const APP_CACHE_ID: &str = "com.aiuse.hud";
const STATE_FILE: &str = "tray-state.json";
const MARKER_FILE: &str = "tray-extension.json";

fn primary_meter(provider: &ProviderSnapshot) -> Option<&Meter> {
    if let Some(id) = provider.primary_meter_id.as_deref() {
        if let Some(meter) = provider.meters.iter().find(|meter| meter.id == id) {
            return Some(meter);
        }
    }
    provider
        .meters
        .iter()
        .find(|meter| meter.kind == "percent" && !meter.unlimited)
        .or_else(|| provider.meters.first())
}

fn money(amount: f64, currency: Option<&str>) -> String {
    match currency.unwrap_or("") {
        "CNY" | "RMB" => format!("¥{amount:.2}"),
        "USD" => format!("${amount:.2}"),
        "EUR" => format!("€{amount:.2}"),
        "GBP" => format!("£{amount:.2}"),
        other if !other.is_empty() => format!("{amount:.2} {other}"),
        _ => format!("{amount:.2}"),
    }
}

fn percent_text(meter: &Meter) -> String {
    if meter.unlimited {
        "不限量".into()
    } else {
        format!("剩余 {:.0}%", meter.remaining_percent.unwrap_or(0.0))
    }
}

fn provider_value(provider: &ProviderSnapshot) -> Option<String> {
    if provider.status == "error" {
        return Some("读取异常".into());
    }
    let meter = primary_meter(provider)?;
    if meter.kind == "balance" {
        return Some(money(meter.balance.unwrap_or(0.0), meter.currency.as_deref()));
    }
    Some(percent_text(meter))
}

fn provider_text(provider: &ProviderSnapshot) -> String {
    match provider_value(provider) {
        Some(value) => format!("{} · {value}", provider.name),
        None => format!("{} · 已连接", provider.name),
    }
}

fn sort_key(provider: &ProviderSnapshot) -> (u8, f64) {
    if provider.status == "error" {
        return (3, 0.0);
    }
    match primary_meter(provider) {
        Some(meter) if meter.kind == "percent" && !meter.unlimited => {
            (0, meter.remaining_percent.unwrap_or(0.0))
        }
        Some(meter) if meter.kind == "balance" => (1, 0.0),
        Some(_) => (2, 0.0),
        None => (2, 0.0),
    }
}

fn configured_providers(payload: &SnapshotPayload) -> Vec<&ProviderSnapshot> {
    if payload.settings.demo_mode {
        return Vec::new();
    }
    let mut providers: Vec<&ProviderSnapshot> = payload
        .providers
        .iter()
        .filter(|provider| provider.status != "unconfigured")
        .collect();
    providers.sort_by(|left, right| {
        sort_key(left)
            .partial_cmp(&sort_key(right))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    providers
}

/// Configured providers the user wants to see in the taskbar/tray, keeping
/// the same tightest-first order as the tray icons.
pub fn visible_providers(payload: &SnapshotPayload) -> Vec<&ProviderSnapshot> {
    configured_providers(payload)
        .into_iter()
        .filter(|provider| {
            let base = catalog::base_provider_id(&provider.id);
            !payload
                .settings
                .tray_hidden_providers
                .iter()
                .any(|id| catalog::base_provider_id(id) == base)
        })
        .collect()
}

pub fn tooltip_text(payload: &SnapshotPayload) -> String {
    if payload.settings.demo_mode {
        return "QuotaPill · 演示模式（不请求平台接口）".into();
    }
    let configured = configured_providers(payload);
    let providers = visible_providers(payload);
    if providers.is_empty() {
        return if configured.is_empty() {
            "QuotaPill · 尚未连接任何平台".into()
        } else {
            "QuotaPill · 任务栏未显示任何平台".into()
        };
    }
    let mut lines = vec!["QuotaPill".to_string()];
    lines.extend(providers.iter().map(|provider| provider_text(provider)));
    lines.join("\n")
}

pub fn short_name(provider_id: &str) -> &'static str {
    match provider_id {
        "claude" => "Claude",
        "codex" => "Codex",
        "cursor" => "Cursor",
        "copilot" => "Copilot",
        "opencode-go" => "OpenCode",
        "deepseek" => "DeepSeek",
        "codebuddy" => "CodeBuddy",
        _ => "QuotaPill",
    }
}

/// Short label used by the grouped GNOME pill panel and other compact places.
pub fn provider_short_name(provider: &ProviderSnapshot) -> String {
    if let Some(index) = catalog::opencode_account_index(&provider.id) {
        return catalog::opencode_account_short_name(index, provider.account.as_deref());
    }
    short_name(&provider.id).to_string()
}

fn compact_value(provider: &ProviderSnapshot) -> String {
    if provider.status == "error" {
        return "异常".into();
    }
    let Some(meter) = primary_meter(provider) else {
        return "—".into();
    };
    if meter.kind == "balance" {
        return money(meter.balance.unwrap_or(0.0), meter.currency.as_deref());
    }
    if meter.unlimited {
        return "∞".into();
    }
    format!("{:.0}%", meter.remaining_percent.unwrap_or(0.0))
}

pub fn app_cache_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("XDG_CACHE_HOME").filter(|value| !value.is_empty()) {
        PathBuf::from(dir).join(APP_CACHE_ID)
    } else {
        home_dir().join(".cache").join(APP_CACHE_ID)
    }
}

pub fn tray_state_path() -> PathBuf {
    app_cache_dir().join(STATE_FILE)
}

pub fn extension_marker_path() -> PathBuf {
    app_cache_dir().join(MARKER_FILE)
}

/// Whether the bundled GNOME Shell extension is loaded and alive. The
/// extension writes a marker containing the GNOME Shell PID on enable and
/// removes it on disable; a stale marker from a dead Shell process is ignored.
pub fn extension_active() -> bool {
    if !cfg!(target_os = "linux") {
        return false;
    }
    extension_active_at(&app_cache_dir())
}

fn extension_active_at(dir: &Path) -> bool {
    #[derive(serde::Deserialize)]
    struct Marker {
        uuid: String,
        pid: u32,
    }
    let Ok(text) = std::fs::read_to_string(dir.join(MARKER_FILE)) else {
        return false;
    };
    let Ok(marker) = serde_json::from_str::<Marker>(&text) else {
        return false;
    };
    marker.uuid == EXTENSION_UUID && marker.pid > 1 && pid_alive(marker.pid)
}

fn pid_alive(pid: u32) -> bool {
    Path::new(&format!("/proc/{pid}")).is_dir()
}

/// Whether the taskbar should be rendered by the GNOME Shell extension
/// instead of individual notification-area icons.
pub fn grouped_mode(payload: &SnapshotPayload, extension_active: bool) -> bool {
    payload.settings.tray_grouped && extension_active
}

/// Individual tray icons that should exist. In grouped mode the extension
/// draws the pill, so no standalone icons are registered.
pub fn desired_tray_icons(
    payload: &SnapshotPayload,
    extension_active: bool,
) -> Vec<(String, TrayIconSpec)> {
    if grouped_mode(payload, extension_active) {
        return Vec::new();
    }
    let mut icons: Vec<(String, TrayIconSpec)> = visible_providers(payload)
        .into_iter()
        .map(|provider| {
            (
                provider_tray_id(&provider.id),
                provider_icon(provider),
            )
        })
        .collect();
    if icons.is_empty() {
        icons.push((TRAY_ID.to_string(), icon_spec(payload)));
    }
    icons
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TrayStateProvider {
    pub id: String,
    pub name: String,
    pub short_name: String,
    pub value_text: String,
    pub status: String,
    pub icon: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TrayState {
    pub version: u8,
    pub pid: u32,
    pub grouped: bool,
    pub demo: bool,
    pub hud_hidden: bool,
    pub providers: Vec<TrayStateProvider>,
    pub fallback: TrayStateProvider,
}

fn state_provider(provider: &ProviderSnapshot) -> TrayStateProvider {
    let spec = provider_icon(provider);
    TrayStateProvider {
        id: provider.id.clone(),
        name: provider.name.clone(),
        short_name: provider_short_name(provider),
        value_text: compact_value(provider),
        status: provider.status.clone(),
        icon: icon_png_base64(&spec),
    }
}

fn fallback_state_provider(payload: &SnapshotPayload) -> TrayStateProvider {
    let spec = icon_spec(payload);
    let configured_count = payload
        .providers
        .iter()
        .filter(|provider| provider.status != "unconfigured")
        .count();
    let value_text = if payload.settings.demo_mode {
        "演示模式"
    } else if configured_count == 0 {
        "未连接"
    } else {
        "已隐藏"
    };
    TrayStateProvider {
        id: "ai".into(),
        name: "QuotaPill".into(),
        short_name: "QuotaPill".into(),
        value_text: value_text.into(),
        status: "ok".into(),
        icon: icon_png_base64(&spec),
    }
}

/// Builds the state consumed by the GNOME Shell extension.
pub fn build_state(payload: &SnapshotPayload) -> TrayState {
    let providers = visible_providers(payload)
        .into_iter()
        .map(state_provider)
        .collect();
    TrayState {
        version: 1,
        pid: std::process::id(),
        grouped: payload.settings.tray_grouped,
        demo: payload.settings.demo_mode,
        hud_hidden: payload.settings.hud_hidden,
        providers,
        fallback: fallback_state_provider(payload),
    }
}

/// Writes the extension state atomically so the file monitor never sees a
/// partial JSON document.
pub fn write_state(payload: &SnapshotPayload) -> Result<(), String> {
    let dir = app_cache_dir();
    std::fs::create_dir_all(&dir).map_err(|error| error.to_string())?;
    let state = build_state(payload);
    let data = serde_json::to_vec(&state).map_err(|error| error.to_string())?;
    let path = tray_state_path();
    let temporary = path.with_extension("json.tmp");
    std::fs::write(&temporary, data).map_err(|error| error.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&temporary, std::fs::Permissions::from_mode(0o600));
    }
    std::fs::rename(&temporary, &path).map_err(|error| error.to_string())
}

fn parse_hex(value: &str) -> [u8; 3] {
    let hex = value.trim().trim_start_matches('#');
    if hex.len() != 6 {
        return [94, 234, 212];
    }
    let parse = |slice: &str| u8::from_str_radix(slice, 16).ok();
    match (parse(&hex[0..2]), parse(&hex[2..4]), parse(&hex[4..6])) {
        (Some(red), Some(green), Some(blue)) => [red, green, blue],
        _ => [94, 234, 212],
    }
}

const ICON_SIZE: usize = 64;
const SAMPLES: usize = 4;
const ICON_BG: [u8; 3] = [9, 10, 14];
const ICON_TRACK: [u8; 3] = [48, 49, 53];
const DISC_RADIUS: f64 = 30.2;
const RING_RADIUS: f64 = 26.4;
const RING_STROKE: f64 = 4.9;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TraySymbol {
    Claude,
    Codex,
    Cursor,
    Copilot,
    OpenCode,
    DeepSeek,
    CodeBuddy,
    Ai,
}

impl TraySymbol {
    fn from_provider(id: &str) -> Self {
        match catalog::base_provider_id(id) {
            "claude" => Self::Claude,
            "codex" => Self::Codex,
            "cursor" => Self::Cursor,
            "copilot" => Self::Copilot,
            "opencode-go" => Self::OpenCode,
            "deepseek" => Self::DeepSeek,
            "codebuddy" => Self::CodeBuddy,
            _ => Self::Ai,
        }
    }

    fn mask(self) -> &'static [u8] {
        match self {
            Self::Claude => CLAUDE_MASK,
            Self::Codex => CODEX_MASK,
            Self::Cursor => CURSOR_MASK,
            Self::Copilot => COPILOT_MASK,
            Self::OpenCode => OPENCODE_MASK,
            Self::DeepSeek => DEEPSEEK_MASK,
            Self::CodeBuddy => CODEBUDDY_MASK,
            Self::Ai => AI_MASK,
        }
    }
}

const CLAUDE_MASK: &[u8] = include_bytes!("../icons/tray/claude.mask");
const CODEX_MASK: &[u8] = include_bytes!("../icons/tray/codex.mask");
const CURSOR_MASK: &[u8] = include_bytes!("../icons/tray/cursor.mask");
const COPILOT_MASK: &[u8] = include_bytes!("../icons/tray/copilot.mask");
const OPENCODE_MASK: &[u8] = include_bytes!("../icons/tray/opencode-go.mask");
const DEEPSEEK_MASK: &[u8] = include_bytes!("../icons/tray/deepseek.mask");
const CODEBUDDY_MASK: &[u8] = include_bytes!("../icons/tray/codebuddy.mask");
const AI_MASK: &[u8] = include_bytes!("../icons/tray/ai.mask");

/// Everything needed to paint the miniature HUD ring in the system tray.
pub struct TrayIconSpec {
    symbol: TraySymbol,
    percent: f64,
    color: [u8; 3],
    logo_color: [u8; 3],
}

fn severity_color(remaining: f64, accent: [u8; 3]) -> [u8; 3] {
    if remaining <= 15.0 {
        [255, 107, 107]
    } else if remaining <= 35.0 {
        [245, 185, 74]
    } else {
        accent
    }
}

pub fn provider_tray_id(provider_id: &str) -> String {
    format!("{TRAY_ID}-{provider_id}")
}

/// Renders one authorized provider as its own miniature HUD ring.
pub fn provider_icon(provider: &ProviderSnapshot) -> TrayIconSpec {
    let symbol = TraySymbol::from_provider(&provider.id);
    let accent = parse_hex(&provider.accent);
    let meter = primary_meter(provider);
    let percent = meter.map_or(0.0, |meter| {
        if meter.kind == "balance" || meter.unlimited {
            100.0
        } else {
            meter.remaining_percent.unwrap_or(0.0).clamp(0.0, 100.0)
        }
    });

    if provider.status == "error" {
        let alert = [245, 185, 74];
        return TrayIconSpec {
            symbol,
            percent,
            color: alert,
            logo_color: alert,
        };
    }
    if provider.status != "ok" {
        return TrayIconSpec {
            symbol,
            percent: 0.0,
            color: [95, 100, 112],
            logo_color: accent,
        };
    }
    match meter {
        Some(meter) if meter.kind == "balance" || meter.unlimited => TrayIconSpec {
            symbol,
            percent: 100.0,
            color: accent,
            logo_color: accent,
        },
        Some(_) => TrayIconSpec {
            symbol,
            percent,
            color: severity_color(percent, accent),
            logo_color: accent,
        },
        None => TrayIconSpec {
            symbol,
            percent: 0.0,
            color: [95, 100, 112],
            logo_color: accent,
        },
    }
}

/// Used only when no provider is authorized, so the tray menu remains reachable.
pub fn icon_spec(payload: &SnapshotPayload) -> TrayIconSpec {
    if payload.settings.demo_mode {
        return TrayIconSpec {
            symbol: TraySymbol::Ai,
            percent: 100.0,
            color: [141, 157, 255],
            logo_color: [235, 238, 250],
        };
    }
    TrayIconSpec {
        symbol: TraySymbol::Ai,
        percent: 0.0,
        color: [95, 100, 112],
        logo_color: [190, 196, 208],
    }
}

fn point_in_circle(dx: f64, dy: f64, cx: f64, cy: f64, radius: f64) -> bool {
    let x = dx - cx;
    let y = dy - cy;
    x * x + y * y <= radius * radius
}

fn draw_base(pixels: &mut [u8], percent: f64, ring_color: [u8; 3]) {
    let center = ICON_SIZE as f64 / 2.0;
    let sweep = percent.clamp(0.0, 100.0) / 100.0 * TAU;
    let cap = RING_STROKE / 2.0;
    let end_x = RING_RADIUS * sweep.sin();
    let end_y = -RING_RADIUS * sweep.cos();

    for y in 0..ICON_SIZE {
        for x in 0..ICON_SIZE {
            let mut covered = 0u32;
            let mut total = [0u32; 3];
            for sy in 0..SAMPLES {
                for sx in 0..SAMPLES {
                    let dx = x as f64 + (sx as f64 + 0.5) / SAMPLES as f64 - center;
                    let dy = y as f64 + (sy as f64 + 0.5) / SAMPLES as f64 - center;
                    let radius = (dx * dx + dy * dy).sqrt();
                    if radius > DISC_RADIUS {
                        continue;
                    }
                    let mut color = ICON_BG;
                    if (radius - RING_RADIUS).abs() <= cap {
                        color = ICON_TRACK;
                        if sweep > 0.0 {
                            let angle = dx.atan2(-dy).rem_euclid(TAU);
                            let in_arc = angle <= sweep
                                || point_in_circle(dx, dy, 0.0, -RING_RADIUS, cap)
                                || point_in_circle(dx, dy, end_x, end_y, cap);
                            if in_arc {
                                color = ring_color;
                            }
                        }
                    }
                    covered += 1;
                    total[0] += color[0] as u32;
                    total[1] += color[1] as u32;
                    total[2] += color[2] as u32;
                }
            }
            if covered > 0 {
                let index = (y * ICON_SIZE + x) * 4;
                pixels[index] = (total[0] / covered) as u8;
                pixels[index + 1] = (total[1] / covered) as u8;
                pixels[index + 2] = (total[2] / covered) as u8;
                pixels[index + 3] = (covered * 255 / (SAMPLES * SAMPLES) as u32) as u8;
            }
        }
    }
}

fn overlay_mask(pixels: &mut [u8], mask: &[u8], color: [u8; 3]) {
    for (index, &alpha) in mask.iter().take(ICON_SIZE * ICON_SIZE).enumerate() {
        if alpha == 0 {
            continue;
        }
        let pixel = index * 4;
        let inverse = 255 - alpha as u32;
        for channel in 0..3 {
            pixels[pixel + channel] = ((color[channel] as u32 * alpha as u32
                + pixels[pixel + channel] as u32 * inverse
                + 127)
                / 255) as u8;
        }
    }
}

/// Draws the 64px tray icon: a dark disc, a progress ring, and either the
/// tightest provider's brand mark or a fallback "AI" / "!" glyph. The label is
/// deliberately not set because some panels render `XAyatanaLabel` as a long
/// inline text; complete values remain available in the menu and tooltip.
fn icon_pixels(spec: &TrayIconSpec) -> Vec<u8> {
    let mut pixels = vec![0u8; ICON_SIZE * ICON_SIZE * 4];
    draw_base(&mut pixels, spec.percent, spec.color);
    overlay_mask(&mut pixels, spec.symbol.mask(), spec.logo_color);
    pixels
}

pub fn make_icon(spec: &TrayIconSpec) -> Image<'static> {
    let pixels = icon_pixels(spec);
    Image::new_owned(pixels, ICON_SIZE as u32, ICON_SIZE as u32)
}

fn icon_png_base64(spec: &TrayIconSpec) -> String {
    let pixels = icon_pixels(spec);
    let mut png = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut png, ICON_SIZE as u32, ICON_SIZE as u32);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let result = encoder
            .write_header()
            .and_then(|mut writer| writer.write_image_data(&pixels));
        if let Err(error) = result {
            eprintln!("QuotaPill: could not encode tray icon: {error}");
            return String::new();
        }
    }
    base64::engine::general_purpose::STANDARD.encode(png)
}

pub fn build_menu(app: &AppHandle, payload: &SnapshotPayload) -> tauri::Result<Menu<Wry>> {
    let mut provider_items: Vec<MenuItem<Wry>> = Vec::new();
    let info_item: Option<MenuItem<Wry>>;
    let configured = configured_providers(payload);
    let providers = visible_providers(payload);
    if payload.settings.demo_mode {
        info_item = Some(MenuItem::with_id(
            app,
            "tray_info",
            "演示模式中 · 不显示真实额度",
            false,
            None::<&str>,
        )?);
    } else if configured.is_empty() {
        info_item = Some(MenuItem::with_id(
            app,
            "tray_info",
            "尚未连接任何平台",
            false,
            None::<&str>,
        )?);
    } else if providers.is_empty() {
        info_item = Some(MenuItem::with_id(
            app,
            "tray_info",
            "任务栏未显示任何平台",
            false,
            None::<&str>,
        )?);
    } else {
        info_item = None;
        for provider in providers {
            provider_items.push(MenuItem::with_id(
                app,
                format!("tray_provider:{}", provider.id),
                provider_text(provider),
                true,
                None::<&str>,
            )?);
        }
    }

    let provider_separator = PredefinedMenuItem::separator(app)?;
    let dashboard = MenuItem::with_id(app, "dashboard", "打开总览", true, None::<&str>)?;
    let refresh = MenuItem::with_id(app, "refresh", "立即刷新额度", true, None::<&str>)?;
    let toggle_label = if payload.settings.hud_hidden {
        "显示 HUD"
    } else {
        "隐藏 HUD"
    };
    let toggle = MenuItem::with_id(app, "toggle_hud", toggle_label, true, None::<&str>)?;
    let quit_separator = PredefinedMenuItem::separator(app)?;
    let quit = MenuItem::with_id(app, "quit", "退出 QuotaPill", true, None::<&str>)?;

    let mut items: Vec<&dyn IsMenuItem<Wry>> = Vec::new();
    for item in &provider_items {
        items.push(item);
    }
    if let Some(item) = &info_item {
        items.push(item);
    }
    items.push(&provider_separator);
    items.push(&dashboard);
    items.push(&refresh);
    items.push(&toggle);
    items.push(&quit_separator);
    items.push(&quit);
    Menu::with_items(app, &items)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::Settings;

    fn percent_provider(id: &str, accent: &str, remaining: f64) -> ProviderSnapshot {
        let meter = Meter::percent("primary", "Primary", 100.0 - remaining, None, None);
        ProviderSnapshot {
            id: id.into(),
            name: id.into(),
            status: "ok".into(),
            plan: None,
            account: None,
            source: None,
            error: None,
            hint: None,
            updated_at: None,
            primary_meter_id: Some("primary".into()),
            meters: vec![meter],
            accent: accent.into(),
        }
    }

    fn snapshot(providers: Vec<ProviderSnapshot>, demo: bool) -> SnapshotPayload {
        let mut settings = Settings::default();
        settings.demo_mode = demo;
        SnapshotPayload {
            providers,
            histories: Default::default(),
            settings,
            manual_tokens: Vec::new(),
            refreshed_at: None,
            app_version: "test".into(),
            data_dir: "/tmp".into(),
            platform: "linux".into(),
            tray_extension_active: false,
        }
    }

    #[test]
    fn each_provider_gets_its_own_progress_and_brand() {
        let cursor = provider_icon(&percent_provider("cursor", "#C7D2FE", 36.0));
        assert_eq!(cursor.symbol, TraySymbol::Cursor);
        assert!((cursor.percent - 36.0).abs() < 0.001);
        assert_eq!(cursor.color, [199, 210, 254]);
        assert_eq!(cursor.logo_color, [199, 210, 254]);

        let codex = provider_icon(&percent_provider("codex", "#42D3A5", 20.0));
        assert_eq!(codex.symbol, TraySymbol::Codex);
        assert!((codex.percent - 20.0).abs() < 0.001);
        assert_eq!(codex.color, [245, 185, 74]);
        assert_eq!(codex.logo_color, [66, 211, 165]);

        let codebuddy = provider_icon(&percent_provider("codebuddy", "#7C6CFF", 98.0));
        assert_eq!(codebuddy.symbol, TraySymbol::CodeBuddy);
        assert!((codebuddy.percent - 98.0).abs() < 0.001);
        assert_eq!(codebuddy.logo_color, [124, 108, 255]);
    }

    #[test]
    fn provider_icon_marks_an_unreadable_quota_as_a_warning() {
        let mut provider = percent_provider("cursor", "#C7D2FE", 36.0);
        provider.status = "error".into();
        provider.meters.clear();
        provider.primary_meter_id = None;
        let spec = provider_icon(&provider);
        assert_eq!(spec.symbol, TraySymbol::Cursor);
        assert_eq!(spec.percent, 0.0);
        assert_eq!(spec.color, [245, 185, 74]);
        assert_eq!(spec.logo_color, [245, 185, 74]);
    }

    #[test]
    fn fallback_icon_is_used_when_nothing_is_configured() {
        let spec = icon_spec(&snapshot(Vec::new(), false));
        assert_eq!(spec.symbol, TraySymbol::Ai);
        assert_eq!(spec.percent, 0.0);
        assert_eq!(spec.color, [95, 100, 112]);
    }

    #[test]
    fn tray_selection_filters_models_and_builds_group_state() {
        let codex = percent_provider("codex", "#42D3A5", 78.0);
        let cursor = percent_provider("cursor", "#C7D2FE", 36.0);
        let deepseek = ProviderSnapshot {
            id: "deepseek".into(),
            name: "DeepSeek".into(),
            primary_meter_id: Some("balance".into()),
            meters: vec![Meter::balance(
                "balance",
                "余额",
                8.85,
                Some("CNY".to_string()),
                None,
            )],
            ..percent_provider("deepseek", "#6C93FF", 100.0)
        };
        let mut payload = snapshot(vec![cursor, codex, deepseek], false);
        payload.settings.tray_hidden_providers = vec!["cursor".into(), "unknown".into()];

        let visible: Vec<&str> = visible_providers(&payload)
            .iter()
            .map(|provider| provider.id.as_str())
            .collect();
        assert_eq!(visible, vec!["codex", "deepseek"]);

        let state = build_state(&payload);
        assert_eq!(state.version, 1);
        assert_eq!(state.pid, std::process::id());
        assert!(state.grouped);
        assert!(!state.demo);
        assert_eq!(state.providers.len(), 2);
        assert_eq!(state.providers[0].short_name, "Codex");
        assert_eq!(state.providers[0].value_text, "78%");
        assert_eq!(state.providers[1].short_name, "DeepSeek");
        assert_eq!(state.providers[1].value_text, "¥8.85");
        assert_eq!(state.fallback.short_name, "QuotaPill");
        let icon = base64::engine::general_purpose::STANDARD
            .decode(&state.providers[0].icon)
            .expect("state icon should be base64");
        assert_eq!(&icon[..8], b"\x89PNG\r\n\x1a\n");
        let reader = png::Decoder::new(std::io::Cursor::new(icon))
            .read_info()
            .expect("state icon should be a PNG");
        assert_eq!((reader.info().width, reader.info().height), (64, 64));

        // With the extension active the icons are merged into its pill.
        assert!(desired_tray_icons(&payload, true).is_empty());
        let separate = desired_tray_icons(&payload, false);
        assert_eq!(
            separate
                .iter()
                .map(|(id, _)| id.as_str())
                .collect::<Vec<_>>(),
            vec!["ai-use-tray-codex", "ai-use-tray-deepseek"]
        );

        // Grouping turned off falls back to individual icons even when the
        // extension is active.
        payload.settings.tray_grouped = false;
        assert_eq!(desired_tray_icons(&payload, true).len(), 2);
        assert!(build_state(&payload).providers.len() == 2);

        // Hiding every configured provider leaves one reachable fallback icon.
        payload.settings.tray_hidden_providers =
            vec!["codex".into(), "cursor".into(), "deepseek".into()];
        let state = build_state(&payload);
        assert!(state.providers.is_empty());
        assert_eq!(state.fallback.value_text, "已隐藏");
        let fallback = desired_tray_icons(&payload, false);
        assert_eq!(fallback.len(), 1);
        assert_eq!(fallback[0].0, TRAY_ID);
    }

    #[test]
    fn tray_state_handles_demo_mode_and_error_values() {
        let demo = snapshot(vec![percent_provider("codex", "#42D3A5", 20.0)], true);
        let state = build_state(&demo);
        assert!(state.demo);
        assert!(state.providers.is_empty());
        assert_eq!(state.fallback.value_text, "演示模式");
        assert_eq!(desired_tray_icons(&demo, false)[0].0, TRAY_ID);

        let mut broken = percent_provider("codex", "#42D3A5", 20.0);
        broken.status = "error".into();
        broken.meters.clear();
        let payload = snapshot(vec![broken], false);
        let state = build_state(&payload);
        assert_eq!(state.providers[0].value_text, "异常");
        assert_eq!(state.fallback.value_text, "已隐藏");

        let unlimited = ProviderSnapshot {
            primary_meter_id: Some("primary".into()),
            meters: vec![{
                let mut meter = Meter::percent("primary", "Primary", 0.0, None, None);
                meter.unlimited = true;
                meter
            }],
            ..percent_provider("cursor", "#C7D2FE", 100.0)
        };
        assert_eq!(compact_value(&unlimited), "∞");
        let unknown = ProviderSnapshot {
            primary_meter_id: None,
            meters: Vec::new(),
            ..percent_provider("mystery", "#C7D2FE", 100.0)
        };
        assert_eq!(compact_value(&unknown), "—");
        assert_eq!(short_name("mystery"), "QuotaPill");
        assert_eq!(short_name("codebuddy"), "CodeBuddy");
    }

    #[test]
    fn multiple_opencode_accounts_keep_identity_and_share_visibility() {
        let base = ProviderSnapshot {
            id: "opencode-go".into(),
            name: "OpenCode Go".into(),
            ..percent_provider("opencode-go", "#FFC35C", 64.0)
        };
        let second = ProviderSnapshot {
            id: "opencode-go-2".into(),
            name: "OpenCode Go · 备用账号".into(),
            account: Some("备用账号".into()),
            accent: "#5AC8FA".into(),
            ..percent_provider("opencode-go-2", "#5AC8FA", 42.0)
        };
        let mut payload = snapshot(vec![base.clone(), second.clone()], false);

        let icons = desired_tray_icons(&payload, false);
        // Tray icons follow the existing tightest-first order.
        assert_eq!(
            icons.iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(),
            vec!["ai-use-tray-opencode-go-2", "ai-use-tray-opencode-go"]
        );
        let state = build_state(&payload);
        assert_eq!(state.providers.len(), 2);
        assert_eq!(state.providers[0].short_name, "备用账号");
        assert_eq!(state.providers[0].name, "OpenCode Go · 备用账号");
        assert_eq!(state.providers[0].value_text, "42%");
        assert_eq!(state.providers[1].short_name, "OpenCode");
        assert_eq!(state.providers[1].value_text, "64%");

        // Both accounts use the OpenCode logo but keep their own accent.
        let base_spec = provider_icon(&base);
        let second_spec = provider_icon(&second);
        assert_eq!(base_spec.symbol, TraySymbol::OpenCode);
        assert_eq!(second_spec.symbol, TraySymbol::OpenCode);
        assert_ne!(base_spec.logo_color, second_spec.logo_color);

        // Visibility is decided per model family: hiding OpenCode hides both
        // accounts, even if a legacy instance id appears in the setting.
        payload.settings.tray_hidden_providers = vec!["opencode-go-2".into()];
        assert!(visible_providers(&payload).is_empty());
        assert!(desired_tray_icons(&payload, false)[0].0 == TRAY_ID);
    }

    #[test]
    fn extension_marker_requires_a_live_matching_shell_process() {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|value| value.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!(
            "ai-use-tray-marker-{}-{stamp}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).expect("create marker test dir");
        let marker = dir.join(MARKER_FILE);
        let write = |uuid: &str, pid: u32| {
            std::fs::write(
                &marker,
                serde_json::json!({"uuid": uuid, "pid": pid, "version": 1}).to_string(),
            )
            .expect("write marker");
        };

        write(EXTENSION_UUID, std::process::id());
        assert!(extension_active_at(&dir));
        write("someone-else@local", std::process::id());
        assert!(!extension_active_at(&dir));
        write(EXTENSION_UUID, u32::MAX);
        assert!(!extension_active_at(&dir));
        std::fs::write(&marker, "not-json").expect("write invalid marker");
        assert!(!extension_active_at(&dir));
        std::fs::remove_file(&marker).expect("remove marker");
        assert!(!extension_active_at(&dir));
        let _ = std::fs::remove_dir(&dir);
    }
}
