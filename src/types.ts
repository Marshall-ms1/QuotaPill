export type ProviderId = 'claude' | 'codex' | 'cursor' | 'copilot' | 'opencode-go' | 'deepseek'

export type ProviderStatus = 'ok' | 'unconfigured' | 'error'

export type MeterKind = 'percent' | 'balance'

export interface Meter {
  id: string
  label: string
  kind: MeterKind
  usedPercent: number | null
  remainingPercent: number | null
  used: number | null
  limit: number | null
  unit: string | null
  resetsAt: string | null
  windowSeconds: number | null
  balance: number | null
  currency: string | null
  note: string | null
  unlimited: boolean
}

export interface ProviderSnapshot {
  id: ProviderId | string
  name: string
  status: ProviderStatus
  plan: string | null
  account: string | null
  source: string | null
  error: string | null
  hint: string | null
  updatedAt: string | null
  primaryMeterId: string | null
  meters: Meter[]
  accent: string
}

export interface HistorySample {
  t: number
  v: number
}

export type HistoryMap = Record<string, HistorySample[]>

export type HudEdge = 'left' | 'right' | 'top' | 'bottom'

export interface Settings {
  refreshMinutes: number
  alwaysOnTop: boolean
  launchAtLogin: boolean
  demoMode: boolean
  hudEdge: HudEdge
  hudHidden: boolean
  showDisconnected: boolean
  hudHiddenProviders: ProviderId[]
  hudCompact: boolean
  hudFocusProvider: ProviderId | null
  hudGlass: boolean
  trayHiddenProviders: ProviderId[]
  trayGrouped: boolean
}

export interface SnapshotPayload {
  providers: ProviderSnapshot[]
  histories: HistoryMap
  settings: Settings
  manualTokens: string[]
  refreshedAt: string | null
  appVersion: string
  dataDir: string
  platform: string
  trayExtensionActive: boolean
}

export type AppView = 'hud' | 'dashboard' | 'showcase'

export interface ProviderMeta {
  id: ProviderId
  name: string
  accent: string
  hint: string
  tokenHint: string
  tokenPlaceholder: string
  envHint: string
}

export const DEFAULT_SETTINGS: Settings = {
  refreshMinutes: 5,
  alwaysOnTop: true,
  launchAtLogin: false,
  demoMode: false,
  hudEdge: 'right',
  hudHidden: false,
  showDisconnected: true,
  hudHiddenProviders: [],
  hudCompact: false,
  hudFocusProvider: null,
  hudGlass: true,
  trayHiddenProviders: [],
  trayGrouped: true,
}

export const REFRESH_OPTIONS = [1, 5, 15, 30, 60] as const
