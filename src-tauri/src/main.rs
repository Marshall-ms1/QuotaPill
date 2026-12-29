fn main() {
    // Native Wayland forbids clients from positioning their own windows, which
    // breaks a screen-edge HUD. When XWayland is available (the normal case on
    // GNOME/KDE), prefer X11 so snapping and resizing work. Set GDK_BACKEND
    // explicitly or AI_USE_NATIVE_WAYLAND=1 to opt out.
    #[cfg(target_os = "linux")]
    if std::env::var_os("GDK_BACKEND").is_none()
        && std::env::var_os("AI_USE_NATIVE_WAYLAND").is_none()
        && std::env::var_os("WAYLAND_DISPLAY").is_some()
        && std::env::var_os("DISPLAY").is_some()
    {
        std::env::set_var("GDK_BACKEND", "x11");
    }
    ai_use_hud_lib::run();
}
