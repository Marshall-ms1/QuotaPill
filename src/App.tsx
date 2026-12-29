import { useCallback, useEffect, useState } from 'react'

import * as bridge from './bridge'
import { Dashboard } from './components/Dashboard'
import { Hud } from './components/Hud'
import { SettingsModal } from './components/SettingsModal'
import { useAiUseData } from './hooks/useAiUseData'
import type { HudEdge, ProviderId } from './types'

export default function App() {
  const data = useAiUseData()
  const [settingsOpen, setSettingsOpen] = useState(false)
  const [settingsProvider, setSettingsProvider] = useState<ProviderId | null>(null)

  useEffect(() => {
    document.documentElement.dataset.view = data.view
  }, [data.view])

  useEffect(() => {
    if (!bridge.isTauri || data.view !== 'dashboard') return
    let cancelled = false
    let unlisten: (() => void) | null = null
    void bridge
      .onOpenSettings((payload) => {
        if (cancelled) return
        setSettingsProvider(payload.providerId ?? null)
        setSettingsOpen(true)
      })
      .then((stop) => {
        if (cancelled) stop()
        else unlisten = stop
      })
      .catch(() => {
        // Event permissions are optional for the rest of the UI.
      })
    return () => {
      cancelled = true
      unlisten?.()
    }
  }, [data.view])

  useEffect(() => {
    if (!bridge.isTauri || !data.ready || data.view !== 'dashboard') return
    void bridge
      .takePendingSettings()
      .then((pending) => {
        if (!pending) return
        setSettingsProvider(pending.providerId ?? null)
        setSettingsOpen(true)
      })
      .catch(() => {
        // No pending request; this is the normal path.
      })
  }, [data.ready, data.view])

  const openSettings = useCallback((providerId?: ProviderId) => {
    setSettingsProvider(providerId ?? null)
    setSettingsOpen(true)
  }, [])

  const closeSettings = useCallback(() => {
    setSettingsOpen(false)
    setSettingsProvider(null)
  }, [])

  const handleHudOpenSettings = useCallback(
    (providerId?: ProviderId) => {
      if (bridge.isTauri) {
        void bridge.openSettings(providerId).catch(() => {
          // The dashboard window may be unavailable; the HUD detail stays open.
        })
        return
      }
      openSettings(providerId)
    },
    [openSettings],
  )

  const handleHudOpenDashboard = useCallback(() => {
    if (bridge.isTauri) {
      void bridge.openDashboard().catch(() => {})
    } else {
      const scroller = document.querySelector('.dashboard-scroll')
      if (scroller) {
        scroller.scrollTo({ top: 0, behavior: 'smooth' })
      } else {
        window.scrollTo({ top: 0, behavior: 'smooth' })
      }
    }
  }, [])

  const handleHudResize = useCallback((width: number, height: number) => {
    void bridge.hudResize(width, height).catch(() => {
      // A transient resize error should never take the HUD down.
    })
  }, [])

  const handleHudFrameRect = useCallback(
    async (x: number, y: number, width: number, height: number): Promise<boolean> => {
      try {
        return await bridge.hudFrameRect(x, y, width, height)
      } catch {
        // The shape is refreshed on the next layout change or retry.
        return false
      }
    },
    [],
  )

  const handleEdgeChange = useCallback(
    (edge: HudEdge) => {
      void data.updateSettings({ hudEdge: edge })
    },
    [data.updateSettings],
  )

  const handleRefreshProvider = useCallback(
    (providerId: ProviderId) => data.refreshProvider(providerId),
    [data.refreshProvider],
  )

  const bootScreen = (
    <div className="boot-screen">
      <div className="boot-spinner" />
      <p>正在刷新各平台额度…</p>
      <small>首次启动需要等待平台接口返回，之后会先显示上次结果。</small>
    </div>
  )

  if (!data.ready) {
    if (bridge.isTauri) return null
    return bootScreen
  }

  if (
    bridge.isTauri &&
    data.view !== 'hud' &&
    !data.isDemo &&
    data.refreshedAt === null &&
    data.providers.every((provider) => provider.status === 'unconfigured')
  ) {
    return bootScreen
  }

  const hud = (mode: 'desktop' | 'web') => (
    <Hud
      histories={data.histories}
      mode={mode}
      now={data.now}
      onEdgeChange={mode === 'web' ? handleEdgeChange : undefined}
      onOpenDashboard={handleHudOpenDashboard}
      onOpenSettings={handleHudOpenSettings}
      onRefresh={handleRefreshProvider}
      onFrameRect={mode === 'desktop' ? handleHudFrameRect : undefined}
      onResize={mode === 'desktop' ? handleHudResize : undefined}
      providers={data.providers}
      refreshing={data.refreshing}
      settings={data.settings}
    />
  )

  const settings = settingsOpen ? (
    <SettingsModal data={data} initialProviderId={settingsProvider} onClose={closeSettings} />
  ) : null

  if (data.view === 'hud') {
    return hud('desktop')
  }

  if (data.view === 'showcase') {
    return (
      <>
        <Dashboard data={data} onOpenSettings={openSettings} />
        {!data.settings.hudHidden ? hud('web') : null}
        {settings}
      </>
    )
  }

  return (
    <>
      <Dashboard data={data} onOpenSettings={openSettings} />
      {settings}
    </>
  )
}
