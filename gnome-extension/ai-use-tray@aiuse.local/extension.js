import Clutter from 'gi://Clutter';
import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import St from 'gi://St';

import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import * as PanelMenu from 'resource:///org/gnome/shell/ui/panelMenu.js';
import {Extension} from 'resource:///org/gnome/shell/extensions/extension.js';

const UUID = 'ai-use-tray@aiuse.local';
const APP_ID = 'com.aiuse.hud';
const STATE_FILE = 'tray-state.json';
const MARKER_FILE = 'tray-extension.json';
const ITEM_WIDTH = 86;
const MAX_COLUMNS = 3;

function appCacheDir() {
    return GLib.build_filenamev([GLib.get_user_cache_dir(), APP_ID]);
}

function statePath() {
    return GLib.build_filenamev([appCacheDir(), STATE_FILE]);
}

function markerPath() {
    return GLib.build_filenamev([appCacheDir(), MARKER_FILE]);
}

function socketPath() {
    const override = GLib.getenv('AI_USE_TRAY_SOCKET');
    if (override)
        return override;
    const runtime = GLib.getenv('XDG_RUNTIME_DIR');
    const base = runtime && runtime.length > 0
        ? runtime
        : GLib.get_user_cache_dir();
    return GLib.build_filenamev([base, APP_ID, 'ipc.sock']);
}

function pidAlive(pid) {
    if (!Number.isInteger(pid) || pid <= 0)
        return false;
    return GLib.file_test(`/proc/${pid}`, GLib.FileTest.EXISTS);
}

function currentPid() {
    try {
        const [ok, bytes] = GLib.file_get_contents('/proc/self/stat');
        if (!ok || !bytes)
            return 0;
        return Number.parseInt(new TextDecoder().decode(bytes), 10) || 0;
    } catch (_error) {
        return 0;
    }
}

export default class AiUseTrayExtension extends Extension {
    enable() {
        this._destroyed = false;
        this._button = null;
        this._pill = null;
        this._popover = null;
        this._state = null;
        this._stateRaw = null;
        this._monitor = null;
        this._livenessId = 0;
        this._loadId = 0;
        this._debugOpenId = 0;

        this._buildUi();
        this._watchState();
        this._loadState();
        // Only advertise the grouped tray after the UI and state wiring
        // succeeded, so a broken extension never suppresses the app's
        // regular tray icons.
        this._writeMarker();

        this._livenessId = GLib.timeout_add_seconds(
            GLib.PRIORITY_DEFAULT, 2, () => {
                if (this._state &&
                    (this._state.grouped === false ||
                     !pidAlive(this._state.pid)))
                    this._hide();
                return GLib.SOURCE_CONTINUE;
            });

        // Ask a running app to re-sync its tray state for the grouped mode.
        this._sendCommand('tray-sync');
    }

    disable() {
        this._clearMarker();
        this._sendCommand('tray-sync');
        this._destroyed = true;

        for (const id of [this._livenessId, this._loadId, this._debugOpenId]) {
            if (id)
                GLib.source_remove(id);
        }
        this._livenessId = 0;
        this._loadId = 0;
        this._debugOpenId = 0;

        if (this._monitor) {
            this._monitor.cancel();
            this._monitor = null;
        }
        if (this._button) {
            if (this._button.menu.isOpen)
                this._button.menu.close();
            this._button.destroy();
            this._button = null;
        }
        this._pill = null;
        this._popover = null;
        this._state = null;
        this._stateRaw = null;
    }

    _buildUi() {
        this._button = new PanelMenu.Button(0.5, 'QuotaPill', false);
        this._button.add_style_class_name('ai-use-tray-button');

        this._pill = new St.BoxLayout({
            style_class: 'ai-use-pill',
            y_align: Clutter.ActorAlign.CENTER,
        });
        this._button.add_child(this._pill);

        this._popover = new St.BoxLayout({
            style_class: 'ai-use-popover',
            orientation: Clutter.Orientation.VERTICAL,
            x_expand: true,
        });
        this._button.menu.box.add_child(this._popover);
        this._button.visible = false;

        Main.panel.addToStatusArea('ai-use-tray', this._button, 1, 'right');
    }

    _writeMarker() {
        try {
            GLib.mkdir_with_parents(appCacheDir(), 0o700);
            const marker = JSON.stringify({
                uuid: UUID,
                pid: currentPid(),
                version: 1,
            });
            GLib.file_set_contents(markerPath(), marker);
        } catch (error) {
            logError(error, 'QuotaPill Tray: could not write extension marker');
        }
    }

    _clearMarker() {
        try {
            GLib.unlink(markerPath());
        } catch (_error) {
            // Already gone.
        }
    }

    _watchState() {
        try {
            GLib.mkdir_with_parents(appCacheDir(), 0o700);
            const dir = Gio.File.new_for_path(appCacheDir());
            this._monitor = dir.monitor_directory(
                Gio.FileMonitorFlags.WATCH_MOVES, null);
            this._monitor.connect('changed', (_monitor, file, otherFile) => {
                // The app writes atomically: tmp file first, then renames it
                // over tray-state.json. With WATCH_MOVES that arrives as
                // RENAMED(file=tmp, other=tray-state.json), so check both.
                if (file?.get_basename() === STATE_FILE ||
                    otherFile?.get_basename() === STATE_FILE)
                    this._queueStateLoad();
            });
        } catch (error) {
            logError(error, 'QuotaPill Tray: could not watch tray state');
        }
    }

    _queueStateLoad() {
        if (this._loadId)
            GLib.source_remove(this._loadId);
        this._loadId = GLib.timeout_add(GLib.PRIORITY_DEFAULT, 80, () => {
            this._loadId = 0;
            this._loadState();
            return GLib.SOURCE_REMOVE;
        });
    }

    _loadState() {
        if (this._destroyed)
            return;

        let raw = null;
        let state = null;
        try {
            const [ok, bytes] = GLib.file_get_contents(statePath());
            if (ok && bytes) {
                raw = new TextDecoder().decode(bytes);
                state = JSON.parse(raw);
            }
        } catch (_error) {
            state = null;
        }

        if (!state || typeof state !== 'object' || state.version !== 1) {
            this._state = null;
            this._stateRaw = null;
            this._hide();
            return;
        }
        if (!Array.isArray(state.providers))
            state.providers = [];

        if (state.grouped === false || !pidAlive(state.pid)) {
            this._hide();
            return;
        }

        const changed = raw !== this._stateRaw;
        this._state = state;
        this._stateRaw = raw;
        if (changed)
            this._render(state);
        this._show();
        this._maybeDebugOpen();
    }

    _render(state) {
        if (!this._button)
            return;
        const entries = state.providers.length > 0
            ? state.providers
            : (state.fallback ? [state.fallback] : []);
        const summary = entries
            .map(item => `${item.name ?? item.shortName ?? 'QuotaPill'} ${item.valueText ?? ''}`.trim())
            .join(' · ');
        this._button.accessible_name = summary
            ? `QuotaPill · ${summary}`
            : 'QuotaPill';
        this._refreshPill(entries);
        this._refreshPopover(entries, state);
    }

    _refreshPill(entries) {
        this._pill.destroy_all_children();
        for (const item of entries) {
            const gicon = this._iconFrom(item);
            if (!gicon)
                continue;
            const icon = new St.Icon({
                gicon,
                style_class: 'ai-use-pill-icon',
                y_align: Clutter.ActorAlign.CENTER,
            });
            this._pill.add_child(icon);
        }
    }

    _refreshPopover(entries, state) {
        this._popover.destroy_all_children();

        const grid = new St.BoxLayout({
            style_class: 'ai-use-grid',
            orientation: Clutter.Orientation.VERTICAL,
            x_expand: true,
        });
        const columns = Math.max(1, Math.min(MAX_COLUMNS, entries.length));
        for (let index = 0; index < entries.length; index += columns) {
            const row = new St.BoxLayout({
                style_class: 'ai-use-row',
                orientation: Clutter.Orientation.HORIZONTAL,
                x_align: Clutter.ActorAlign.CENTER,
                x_expand: true,
            });
            for (let column = 0;
                column < columns && index + column < entries.length;
                column++)
                row.add_child(this._buildProviderItem(entries[index + column]));
            grid.add_child(row);
        }
        this._popover.add_child(grid);

        this._popover.add_child(new St.Widget({
            style_class: 'ai-use-separator',
            x_expand: true,
            height: 1,
        }));

        const actions = new St.BoxLayout({
            style_class: 'ai-use-actions',
            orientation: Clutter.Orientation.HORIZONTAL,
            x_align: Clutter.ActorAlign.CENTER,
            x_expand: true,
        });
        actions.add_child(this._buildAction(
            'view-app-grid-symbolic', '总览', 'open'));
        actions.add_child(this._buildAction(
            'view-refresh-symbolic', '刷新', 'refresh'));
        actions.add_child(this._buildAction(
            state.hudHidden ? 'view-reveal-symbolic' : 'view-conceal-symbolic',
            state.hudHidden ? '显示 HUD' : '隐藏 HUD', 'toggle-hud'));
        actions.add_child(this._buildAction(
            'application-exit-symbolic', '退出', 'quit'));
        this._popover.add_child(actions);
    }

    _buildProviderItem(item) {
        const content = new St.BoxLayout({
            style_class: 'ai-use-item-box',
            orientation: Clutter.Orientation.VERTICAL,
            x_align: Clutter.ActorAlign.CENTER,
        });

        const gicon = this._iconFrom(item);
        if (gicon) {
            content.add_child(new St.Icon({
                gicon,
                style_class: 'ai-use-ring',
                x_align: Clutter.ActorAlign.CENTER,
            }));
        }

        content.add_child(new St.Label({
            text: item.valueText ?? '—',
            style_class: item.status === 'error'
                ? 'ai-use-value ai-use-value-error'
                : 'ai-use-value',
            x_align: Clutter.ActorAlign.CENTER,
        }));
        content.add_child(new St.Label({
            text: item.shortName ?? item.name ?? 'QuotaPill',
            style_class: 'ai-use-name',
            x_align: Clutter.ActorAlign.CENTER,
        }));

        const button = new St.Button({
            style_class: 'ai-use-provider',
            can_focus: true,
            reactive: true,
            track_hover: true,
            width: ITEM_WIDTH,
            child: content,
            accessible_name:
                `${item.name ?? item.shortName ?? 'QuotaPill'} ${item.valueText ?? ''}`.trim(),
        });
        button.connect('clicked', () => {
            this._sendCommand('open');
            this._closeMenu();
        });
        return button;
    }

    _buildAction(iconName, label, command) {
        const content = new St.BoxLayout({
            style_class: 'ai-use-item-box',
            orientation: Clutter.Orientation.VERTICAL,
            x_align: Clutter.ActorAlign.CENTER,
        });
        const circle = new St.Bin({
            style_class: 'ai-use-action-circle',
            x_align: Clutter.ActorAlign.CENTER,
        });
        circle.set_child(new St.Icon({
            icon_name: iconName,
            style_class: 'ai-use-action-icon',
        }));
        content.add_child(circle);
        content.add_child(new St.Label({
            text: label,
            style_class: 'ai-use-action-label',
            x_align: Clutter.ActorAlign.CENTER,
        }));

        const button = new St.Button({
            style_class: 'ai-use-action',
            can_focus: true,
            reactive: true,
            track_hover: true,
            x_expand: true,
            child: content,
            accessible_name: label,
        });
        button.connect('clicked', () => {
            this._sendCommand(command);
            this._closeMenu();
        });
        return button;
    }

    _iconFrom(item) {
        if (!item || typeof item.icon !== 'string' || item.icon.length === 0)
            return null;
        try {
            const raw = GLib.base64_decode(item.icon);
            if (!raw || raw.length === 0)
                return null;
            return Gio.BytesIcon.new(new GLib.Bytes(raw));
        } catch (error) {
            logError(error, 'QuotaPill Tray: invalid provider icon');
            return null;
        }
    }

    _show() {
        if (this._button && !this._button.visible)
            this._button.visible = true;
    }

    _hide() {
        if (!this._button)
            return;
        this._closeMenu();
        if (this._button.visible)
            this._button.visible = false;
    }

    _closeMenu() {
        if (this._button && this._button.menu.isOpen)
            this._button.menu.close();
    }

    _maybeDebugOpen() {
        if (GLib.getenv('AI_USE_TRAY_TEST_OPEN') !== '1')
            return;
        if (this._debugOpenId)
            return;
        this._debugOpenId = GLib.timeout_add(GLib.PRIORITY_DEFAULT, 700, () => {
            this._debugOpenId = 0;
            if (this._destroyed || !this._button || !this._button.visible)
                return GLib.SOURCE_REMOVE;
            // Test harnesses start in the overview; close it before opening
            // the popover so the screenshot shows the normal desktop state.
            Main.overview.hide();
            // Recording the test with Mutter's ScreenCast adds a shell
            // indicator that is unrelated to this extension; hide it so
            // screenshots reflect a normal desktop.
            for (const role of ['screenRecording', 'screenSharing'])
                Main.panel.statusArea[role]?.hide();
            this._debugOpenId = GLib.timeout_add(
                GLib.PRIORITY_DEFAULT, 350, () => {
                    this._debugOpenId = 0;
                    if (!this._destroyed && this._button &&
                        this._button.visible &&
                        !this._button.menu.isOpen)
                        this._button.menu.open();
                    return GLib.SOURCE_REMOVE;
                });
            return GLib.SOURCE_REMOVE;
        });
    }

    _sendCommand(command) {
        if (this._destroyed)
            return;
        try {
            const client = new Gio.SocketClient();
            client.connect_async(
                Gio.UnixSocketAddress.new(socketPath()), null,
                (source, result) => {
                    try {
                        const connection = source.connect_finish(result);
                        const stream = connection.get_output_stream();
                        stream.write_all(
                            new TextEncoder().encode(`${command}\n`), null);
                        stream.flush(null);
                        connection.close(null);
                    } catch (_error) {
                        // The app is not running; nothing to notify.
                    }
                });
        } catch (_error) {
            // Invalid socket path or unavailable runtime directory.
        }
    }
}
