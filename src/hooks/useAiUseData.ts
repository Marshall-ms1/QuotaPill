import { useCallback, useEffect, useMemo, useRef, useState } from 'react'

import * as bridge from '../bridge'
import { PROVIDER_CATALOG, providerBaseId } from '../lib/catalog'
import { createDemoData } from '../lib/demo'
import {
  DEFAULT_SETTINGS,
  REFRESH_OPTIONS,
  type AppView,
  type BaseProviderId,
  type HistoryMap,
  type ProviderId,
  type ProviderSnapshot,
  type Settings,
  type SnapshotPayload,
} from '../types'

const LOCAL_SETTINGS_KEY = 'ai-use-local-settings-v1'

function errorMessage(error: unknown): string {
  if (typeof error === 'string') return error
  if (error instanceof Error) return error.message
  return String(error ?? '未知错误')
}

function sanitizeSettings(input: Settings): Settings {
  const refreshMinutes = REFRESH_OPTIONS.includes(
    input.refreshMinutes as (typeof REFRESH_OPTIONS)[number],
  )
    ? input.refreshMinutes
    : DEFAULT_SETTINGS.refreshMinutes
  const hidden = new Set(
    (Array.isArray(input.hudHiddenProviders) ? input.hudHiddenProviders : []).map((id) =>
      providerBaseId(id),
    ),
  )
  const trayHidden = new Set(
    (Array.isArray(input.trayHiddenProviders) ? input.trayHiddenProviders : []).map((id) =>
      providerBaseId(id),
    ),
  )
  const knownProviderIds = new Set<string>(PROVIDER_CATALOG.map((meta) => meta.id))
  const focusBase = input.hudFocusProvider ? providerBaseId(input.hudFocusProvider) : null
  return {
    ...DEFAULT_SETTINGS,
    ...input,
    refreshMinutes,
    hudEdge: ['left', 'right', 'top', 'bottom'].includes(input.hudEdge)
      ? input.hudEdge
      : DEFAULT_SETTINGS.hudEdge,
    hudHiddenProviders: PROVIDER_CATALOG.filter((meta) => hidden.has(meta.id)).map((meta) => meta.id),
    hudCompact: input.hudCompact === true,
    hudGlass: input.hudGlass !== false,
    trayHiddenProviders: PROVIDER_CATALOG.filter((meta) => trayHidden.has(meta.id)).map(
      (meta) => meta.id,
    ),
    trayGrouped: input.trayGrouped !== false,
    hudFocusProvider:
      focusBase && knownProviderIds.has(focusBase)
        ? (focusBase as BaseProviderId)
        : null,
  }
}

function loadLocalSettings(): Settings {
  try {
    const stored = window.localStorage.getItem(LOCAL_SETTINGS_KEY)
    if (!stored) return { ...DEFAULT_SETTINGS, demoMode: true, hudEdge: 'right' }
    const parsed = sanitizeSettings({ ...DEFAULT_SETTINGS, ...JSON.parse(stored) })
    return { ...parsed, demoMode: true }
  } catch {
    return { ...DEFAULT_SETTINGS, demoMode: true }
  }
}

function persistLocalSettings(settings: Settings): void {
  try {
    window.localStorage.setItem(LOCAL_SETTINGS_KEY, JSON.stringify(settings))
  } catch {
    // Local storage may be disabled; the preview still works for this session.
  }
}

export interface AiUseData {
  ready: boolean
  view: AppView
  settings: Settings
  providers: ProviderSnapshot[]
  histories: HistoryMap
  manualTokens: string[]
  refreshedAt: string | null
  appVersion: string
  dataDir: string
  platform: string
  trayExtensionActive: boolean
  now: number
  isDemo: boolean
  refreshing: boolean
  settingsBusy: boolean
  error: string | null
  refresh: () => Promise<void>
  updateSettings: (patch: Partial<Settings>) => Promise<void>
  saveToken: (providerId: ProviderId, token: string) => Promise<ProviderSnapshot | null>
  clearToken: (providerId: ProviderId) => Promise<ProviderSnapshot | null>
  saveOpenCodeAccount: (
    accountId: string | null,
    label: string,
    token: string,
  ) => Promise<ProviderSnapshot | null>
  removeOpenCodeAccount: (accountId: string) => Promise<void>
  refreshProvider: (providerId: ProviderId) => Promise<void>
  dismissError: () => void
}

export function useAiUseData(): AiUseData {
  const [view, setView] = useState<AppView>(() => (bridge.isTauri ? 'dashboard' : 'showcase'))
  const [ready, setReady] = useState(!bridge.isTauri)
  const [realSnapshot, setRealSnapshot] = useState<SnapshotPayload | null>(null)
  const [settings, setSettings] = useState<Settings>(() =>
    bridge.isTauri ? DEFAULT_SETTINGS : loadLocalSettings(),
  )
  const [demoTick, setDemoTick] = useState(0)
  const [demoAnchor, setDemoAnchor] = useState(() => Date.now())
  const [now, setNow] = useState(() => Date.now())
  const [refreshing, setRefreshing] = useState(false)
  const [settingsBusy, setSettingsBusy] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const settingsRef = useRef(settings)
  const refreshingRef = useRef(false)

  useEffect(() => {
    settingsRef.current = settings
  }, [settings])

  useEffect(() => {
    const timer = window.setInterval(() => setNow(Date.now()), 30_000)
    return () => window.clearInterval(timer)
  }, [])

  const applySnapshot = useCallback((snapshot: SnapshotPayload) => {
    setRealSnapshot(snapshot)
    const nextSettings = snapshot.settings
    settingsRef.current = nextSettings
    setSettings(nextSettings)
  }, [])

  useEffect(() => {
    if (!bridge.isTauri) return
    let disposed = false
    let unlisten: (() => void) | null = null
    void (async () => {
      try {
        const resolvedView = await bridge.getView()
        if (disposed) return
        setView(resolvedView)
        unlisten = await bridge.onSnapshot((snapshot) => {
          if (!disposed) applySnapshot(snapshot)
        })
        if (disposed) {
          unlisten()
          return
        }
        const snapshot = await bridge.getSnapshot(false)
        if (disposed) return
        applySnapshot(snapshot)
        setReady(true)
      } catch (caught) {
        if (!disposed) {
          setError(errorMessage(caught))
          setReady(true)
        }
      }
    })()
    return () => {
      disposed = true
      unlisten?.()
    }
  }, [applySnapshot])

  const isDemo = !bridge.isTauri || settings.demoMode

  const demo = useMemo(
    () => (isDemo ? createDemoData(demoAnchor, demoTick) : null),
    [demoAnchor, demoTick, isDemo],
  )

  const payload = useMemo<SnapshotPayload | null>(() => {
    if (!ready) return null
    if (isDemo && demo) {
      return {
        providers: demo.providers,
        histories: demo.histories,
        settings,
        manualTokens: realSnapshot?.manualTokens ?? [],
        refreshedAt: demo.refreshedAt,
        appVersion: realSnapshot?.appVersion ?? '0.1.22',
        dataDir: realSnapshot?.dataDir ?? '浏览器预览 · 临时数据',
        platform: realSnapshot?.platform ?? 'web',
        trayExtensionActive: realSnapshot?.trayExtensionActive ?? false,
      }
    }
    return (
      realSnapshot ?? {
        providers: [],
        histories: {},
        settings,
        manualTokens: [],
        refreshedAt: null,
        appVersion: '0.1.22',
        dataDir: '—',
        platform: 'web',
        trayExtensionActive: false,
      }
    )
  }, [demo, isDemo, ready, realSnapshot, settings])

  const refresh = useCallback(async () => {
    if (refreshingRef.current) return
    refreshingRef.current = true
    setRefreshing(true)
    setError(null)
    try {
      if (!bridge.isTauri || settingsRef.current.demoMode) {
        setDemoAnchor(Date.now())
        setDemoTick((value) => value + 1)
        setNow(Date.now())
        return
      }
      const snapshot = await bridge.refreshQuota()
      applySnapshot(snapshot)
      setNow(Date.now())
    } catch (caught) {
      setError(errorMessage(caught))
    } finally {
      refreshingRef.current = false
      setRefreshing(false)
    }
  }, [applySnapshot])

  const refreshProvider = useCallback(
    async (providerId: ProviderId) => {
      if (!bridge.isTauri || settingsRef.current.demoMode) {
        setDemoAnchor(Date.now())
        setDemoTick((value) => value + 1)
        return
      }
      try {
        setError(null)
        const snapshot = await bridge.refreshQuota(providerId)
        applySnapshot(snapshot)
      } catch (caught) {
        setError(errorMessage(caught))
      }
    },
    [applySnapshot],
  )

  const updateSettings = useCallback(
    async (patch: Partial<Settings>) => {
      const previous = settingsRef.current
      let next = sanitizeSettings({ ...previous, ...patch })
      if (!bridge.isTauri) {
        next = { ...next, demoMode: true }
        settingsRef.current = next
        setSettings(next)
        persistLocalSettings(next)
        return
      }
      settingsRef.current = next
      setSettings(next)
      setSettingsBusy(true)
      setError(null)
      try {
        const snapshot = await bridge.updateSettings(next)
        applySnapshot(snapshot)
      } catch (caught) {
        settingsRef.current = previous
        setSettings(previous)
        setError(errorMessage(caught))
      } finally {
        setSettingsBusy(false)
      }
    },
    [applySnapshot],
  )

  const saveToken = useCallback(
    async (providerId: ProviderId, token: string) => {
      if (!bridge.isTauri) {
        throw new Error('浏览器预览只展示演示数据，真实凭据请在 Tauri 桌面版中保存。')
      }
      setError(null)
      const snapshot = await bridge.saveToken(providerId, token)
      applySnapshot(snapshot)
      return snapshot.providers.find((provider) => provider.id === providerId) ?? null
    },
    [applySnapshot],
  )

  const clearToken = useCallback(
    async (providerId: ProviderId) => {
      if (!bridge.isTauri) {
        throw new Error('浏览器预览只展示演示数据，真实凭据请在 Tauri 桌面版中管理。')
      }
      setError(null)
      const snapshot = await bridge.clearToken(providerId)
      applySnapshot(snapshot)
      return snapshot.providers.find((provider) => provider.id === providerId) ?? null
    },
    [applySnapshot],
  )

  const saveOpenCodeAccount = useCallback(
    async (accountId: string | null, label: string, token: string) => {
      if (!bridge.isTauri) {
        throw new Error('浏览器预览只展示演示数据，真实凭据请在 Tauri 桌面版中保存。')
      }
      setError(null)
      const result = await bridge.saveOpenCodeAccount(accountId, label, token)
      applySnapshot(result.snapshot)
      return (
        result.snapshot.providers.find((provider) => provider.id === result.accountId) ?? null
      )
    },
    [applySnapshot],
  )

  const removeOpenCodeAccount = useCallback(
    async (accountId: string) => {
      if (!bridge.isTauri) {
        throw new Error('浏览器预览只展示演示数据，真实凭据请在 Tauri 桌面版中管理。')
      }
      setError(null)
      const snapshot = await bridge.removeOpenCodeAccount(accountId)
      applySnapshot(snapshot)
    },
    [applySnapshot],
  )

  return {
    ready,
    view,
    settings,
    providers: payload?.providers ?? [],
    histories: payload?.histories ?? {},
    manualTokens: payload?.manualTokens ?? [],
    refreshedAt: payload?.refreshedAt ?? null,
    appVersion: payload?.appVersion ?? '0.1.22',
    dataDir: payload?.dataDir ?? '—',
    platform: payload?.platform ?? 'web',
    trayExtensionActive: payload?.trayExtensionActive ?? false,
    now,
    isDemo,
    refreshing,
    settingsBusy,
    error,
    refresh,
    updateSettings,
    saveToken,
    clearToken,
    saveOpenCodeAccount,
    removeOpenCodeAccount,
    refreshProvider,
    dismissError: () => setError(null),
  }
}
