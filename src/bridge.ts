import type {
  AppView,
  OpenCodeAccountResult,
  ProviderId,
  Settings,
  SnapshotPayload,
} from './types'

export const isTauri =
  typeof window !== 'undefined' &&
  ('__TAURI_INTERNALS__' in window || '__TAURI__' in window)

async function invoke<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  const { invoke: call } = await import('@tauri-apps/api/core')
  return call<T>(command, args)
}

async function listen<T>(event: string, handler: (payload: T) => void): Promise<() => void> {
  const { listen: subscribe } = await import('@tauri-apps/api/event')
  return subscribe<T>(event, (eventPayload) => handler(eventPayload.payload))
}

export async function getView(): Promise<AppView> {
  if (!isTauri) return 'showcase'
  const view = await invoke<string>('ui_view')
  return view === 'hud' ? 'hud' : 'dashboard'
}

export async function getSnapshot(force = false): Promise<SnapshotPayload> {
  return invoke<SnapshotPayload>('snapshot_get', { force })
}

export async function refreshQuota(providerId?: ProviderId): Promise<SnapshotPayload> {
  return invoke<SnapshotPayload>('quota_refresh', { provider: providerId ?? null })
}

export async function updateSettings(settings: Settings): Promise<SnapshotPayload> {
  return invoke<SnapshotPayload>('settings_update', { settings })
}

export async function saveToken(providerId: ProviderId, token: string): Promise<SnapshotPayload> {
  return invoke<SnapshotPayload>('token_save', { providerId, token })
}

export async function clearToken(providerId: ProviderId): Promise<SnapshotPayload> {
  return invoke<SnapshotPayload>('token_clear', { providerId })
}

export async function saveOpenCodeAccount(
  accountId: string | null,
  label: string,
  token: string,
): Promise<OpenCodeAccountResult> {
  return invoke<OpenCodeAccountResult>('opencode_account_save', { accountId, label, token })
}

export async function removeOpenCodeAccount(accountId: string): Promise<SnapshotPayload> {
  return invoke<SnapshotPayload>('opencode_account_remove', { accountId })
}

export async function openSettings(providerId?: ProviderId): Promise<void> {
  await invoke<void>('open_settings', { providerId: providerId ?? null })
}

export async function openDashboard(): Promise<void> {
  await invoke<void>('open_dashboard')
}

export async function hudResize(width: number, height: number): Promise<void> {
  await invoke<void>('hud_resize', { width, height })
}

export async function hudUsesFixedLayout(): Promise<boolean> {
  return invoke<boolean>('hud_uses_fixed_layout')
}

export async function hudFrameRect(
  x: number,
  y: number,
  width: number,
  height: number,
): Promise<boolean> {
  return invoke<boolean>('hud_frame_rect', { x, y, width, height })
}

export async function hudCursorOverCapsule(
  x: number,
  y: number,
  width: number,
  height: number,
): Promise<boolean | null> {
  return invoke<boolean | null>('hud_cursor_over_capsule', { x, y, width, height })
}

export async function hudSetTransitionMask(masked: boolean): Promise<boolean> {
  return invoke<boolean>('hud_set_transition_mask', { masked })
}

export async function hudDragStart(): Promise<void> {
  await invoke<void>('hud_drag_start')
}

export async function hudDragUpdate(): Promise<void> {
  await invoke<void>('hud_drag_update')
}

export async function hudDragEnd(): Promise<void> {
  await invoke<void>('hud_drag_end')
}

export async function windowMinimize(): Promise<void> {
  await invoke<void>('window_minimize')
}

export async function windowToggleMaximize(): Promise<boolean> {
  return invoke<boolean>('window_toggle_maximize')
}

export async function windowClose(): Promise<void> {
  await invoke<void>('window_close')
}

export async function takePendingSettings(): Promise<{ providerId?: ProviderId | null } | null> {
  return invoke<{ providerId?: ProviderId | null } | null>('take_pending_settings')
}

export function onSnapshot(handler: (payload: SnapshotPayload) => void): Promise<() => void> {
  return listen<SnapshotPayload>('quota-snapshot', handler)
}

export function onOpenSettings(
  handler: (payload: { providerId?: ProviderId | null }) => void,
): Promise<() => void> {
  return listen<{ providerId?: ProviderId | null }>('ui-open-settings', handler)
}
