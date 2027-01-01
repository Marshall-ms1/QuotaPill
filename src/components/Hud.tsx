import {
  useCallback,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type PointerEvent as ReactPointerEvent,
} from 'react'
import { ChevronDown, Plus } from 'lucide-react'

import * as bridge from '../bridge'
import type {
  HistoryMap,
  HudEdge,
  Meter,
  ProviderId,
  ProviderSnapshot,
  Settings,
} from '../types'
import {
  formatMoney,
  formatPercent,
  meterValue,
  primaryMeter,
  resolveSeverity,
} from '../lib/format'
import { providerBaseId } from '../lib/catalog'
import { BrandIcon } from './BrandIcon'
import { QuotaDetail } from './QuotaDetail'
import { Ring } from './Ring'

type HudMode = 'desktop' | 'web'

interface HudProps {
  mode: HudMode
  providers: ProviderSnapshot[]
  histories: HistoryMap
  settings: Settings
  now: number
  refreshing?: boolean
  onResize?: (width: number, height: number) => void
  onFrameRect?: (
    x: number,
    y: number,
    width: number,
    height: number,
  ) => boolean | void | Promise<boolean | void>
  onRefresh?: (providerId: ProviderId) => void | Promise<void>
  onOpenSettings?: (providerId?: ProviderId) => void
  onOpenDashboard?: () => void
  onEdgeChange?: (edge: HudEdge) => void
}

interface Placement {
  edge: HudEdge
  offset: number
}

interface FrameSize {
  width: number
  height: number
}

type FramePhase = 'idle' | 'hiding' | 'waiting' | 'revealing'

interface OverlayState {
  selectedId: string | null
  expandedAll: boolean
}

const FRAME_FADE_OUT_MS = 60
const FRAME_MASK_SETTLE_MS = 45
const FRAME_REVEAL_SETTLE_MS = 90
const FRAME_REVEAL_FALLBACK_MS = 180
const FRAME_REVEAL_DONE_MS = 200

function sleep(milliseconds: number): Promise<void> {
  return new Promise((resolve) => window.setTimeout(resolve, milliseconds))
}

function nextFrame(): Promise<void> {
  return new Promise((resolve) => window.requestAnimationFrame(() => resolve()))
}

function edgeOrientation(edge: HudEdge): 'vertical' | 'horizontal' {
  return edge === 'left' || edge === 'right' ? 'vertical' : 'horizontal'
}

function clamp(value: number, minimum: number, maximum: number): number {
  return Math.min(Math.max(value, minimum), Math.max(minimum, maximum))
}

function hudValue(provider: ProviderSnapshot, meter: Meter | null, severityColor: string) {
  if (provider.status === 'unconfigured') {
    return { text: '—', color: 'rgba(255,255,255,.38)' }
  }
  if (provider.status === 'error' && !meter) {
    return { text: '!', color: severityColor }
  }
  if (!meter) {
    return { text: '—', color: 'rgba(255,255,255,.38)' }
  }
  if (meter.kind === 'balance') {
    return { text: formatMoney(meter.balance, meter.currency), color: severityColor }
  }
  return {
    text: meter.unlimited ? '∞' : formatPercent(meter.remainingPercent),
    color: severityColor,
  }
}

function tightestProvider(providers: ProviderSnapshot[]): ProviderSnapshot | null {
  let best: ProviderSnapshot | null = null
  let bestPercent = Number.POSITIVE_INFINITY
  let firstOk: ProviderSnapshot | null = null
  for (const provider of providers) {
    if (provider.status !== 'ok') continue
    firstOk ??= provider
    const meter = primaryMeter(provider)
    if (!meter) continue
    const percent =
      meter.kind === 'percent' && !meter.unlimited ? (meter.remainingPercent ?? 0) : Number.POSITIVE_INFINITY
    if (percent < bestPercent) {
      best = provider
      bestPercent = percent
    }
  }
  return best ?? firstOk
}

function pickCompactFocus(
  providers: ProviderSnapshot[],
  preferredId: string | null,
): ProviderSnapshot | null {
  if (preferredId) {
    const matches = providers.filter((provider) => providerBaseId(provider.id) === preferredId)
    if (matches.length > 0) return tightestProvider(matches) ?? matches[0]
  }
  return tightestProvider(providers) ?? providers[0] ?? null
}

export function Hud({
  mode,
  providers,
  histories,
  settings,
  now,
  refreshing = false,
  onResize,
  onFrameRect,
  onRefresh,
  onOpenSettings,
  onOpenDashboard,
  onEdgeChange,
}: HudProps) {
  const [selectedId, setSelectedId] = useState<string | null>(null)
  const [hovered, setHovered] = useState(false)
  const [expandedAll, setExpandedAll] = useState(false)
  const [fixedLayout, setFixedLayout] = useState(
    () =>
      mode === 'desktop' &&
      typeof navigator !== 'undefined' &&
      /Linux/i.test(navigator.userAgent),
  )
  const [framePhase, setFramePhase] = useState<FramePhase>('idle')
  const [placement, setPlacement] = useState<Placement>({ edge: settings.hudEdge, offset: 0.5 })
  const [frameSize, setFrameSize] = useState<FrameSize>({ width: 0, height: 0 })
  const [viewport, setViewport] = useState(() => ({
    width: typeof window === 'undefined' ? 1280 : window.innerWidth,
    height: typeof window === 'undefined' ? 800 : window.innerHeight,
  }))
  const [dragPosition, setDragPosition] = useState<{ x: number; y: number } | null>(null)
  const glass = settings.hudGlass !== false

  const frameRef = useRef<HTMLDivElement>(null)
  const capsuleRef = useRef<HTMLDivElement>(null)
  const placementRef = useRef(placement)
  const dragRef = useRef<{
    pointerId: number
    startX: number
    startY: number
    originX: number
    originY: number
    moved: boolean
    desktop: boolean
  } | null>(null)
  const dragLoopActive = useRef(false)
  const dragFrame = useRef<number | null>(null)
  const lastResize = useRef({ width: 0, height: 0 })
  const resizeTimer = useRef<number | null>(null)
  const phaseRef = useRef<FramePhase>(framePhase)
  const pendingOverlay = useRef<OverlayState | null>(null)
  const queuedOverlay = useRef<OverlayState | null>(null)
  const revealTimer = useRef<number | null>(null)
  const rescheduleReveal = useRef<(() => void) | null>(null)
  const lastRect = useRef({ x: 0, y: 0, width: 0, height: 0 })
  const shapeRetryTimer = useRef<number | null>(null)
  const reportFrameRectRef = useRef<() => void>(() => {})

  placementRef.current = placement
  phaseRef.current = framePhase

  useEffect(() => {
    if (mode !== 'desktop') return
    let cancelled = false
    void bridge
      .hudUsesFixedLayout()
      .then((fixed) => {
        if (cancelled) return
        setFixedLayout(fixed)
        if (!fixed && typeof navigator !== 'undefined' && /Linux/i.test(navigator.userAgent)) {
          // Native Wayland falls back to the auto-sized window; clear any
          // input-shape restriction that may have been set before the query.
          void bridge.hudFrameRect(0, 0, 10000, 10000).catch(() => {})
        }
      })
      .catch(() => {})
    return () => {
      cancelled = true
    }
  }, [mode])

  // XShape input regions can cause the pointer to leave the HUD without
  // WebKit delivering a DOM mouseleave. While hover-expanded, poll the real
  // cursor position from the native side so a stuck hover state collapses.
  useEffect(() => {
    if (!fixedLayout || !hovered || mode !== 'desktop') return
    let cancelled = false
    const check = () => {
      const capsule = capsuleRef.current
      if (!capsule) return
      const rect = capsule.getBoundingClientRect()
      void bridge
        .hudCursorOverCapsule(rect.left, rect.top, rect.width, rect.height)
        .then((over) => {
          if (!cancelled && over === false) setHovered(false)
        })
        .catch(() => {})
    }
    check()
    const timer = window.setInterval(check, 60)
    return () => {
      cancelled = true
      window.clearInterval(timer)
    }
  }, [fixedLayout, hovered, mode])

  useEffect(() => {
    if (mode !== 'desktop') return
    const onBlur = () => setHovered(false)
    window.addEventListener('blur', onBlur)
    return () => window.removeEventListener('blur', onBlur)
  }, [mode])

  const applyOverlay = useCallback((next: OverlayState) => {
    setSelectedId(next.selectedId)
    setExpandedAll(next.expandedAll)
  }, [])

  const reportFrameRect = useCallback(() => {
    const frame = frameRef.current
    if (!frame || !onFrameRect) return
    const rect = frame.getBoundingClientRect()
    const previous = lastRect.current
    if (
      Math.abs(previous.x - rect.left) < 0.25 &&
      Math.abs(previous.y - rect.top) < 0.25 &&
      Math.abs(previous.width - rect.width) < 0.25 &&
      Math.abs(previous.height - rect.height) < 0.25
    ) {
      return
    }
    lastRect.current = {
      x: rect.left,
      y: rect.top,
      width: rect.width,
      height: rect.height,
    }
    const result = onFrameRect(rect.left, rect.top, rect.width, rect.height)
    void Promise.resolve(result)
      .then((applied) => {
        if (applied === false && shapeRetryTimer.current === null) {
          shapeRetryTimer.current = window.setTimeout(() => {
            shapeRetryTimer.current = null
            lastRect.current = { x: Number.NaN, y: Number.NaN, width: Number.NaN, height: Number.NaN }
            reportFrameRectRef.current()
          }, 200)
        }
      })
      .catch(() => {})
  }, [onFrameRect])

  reportFrameRectRef.current = reportFrameRect

  // The HUD window has to move vertically when the detail card opens: keeping
  // the capsule centered means the window top rises by half the extra height.
  // WebKit repaints a resized window one or more frames after X11 applies the
  // new geometry, and during that gap the old content sits at the new window's
  // top-left, which looks like the whole HUD jumping up and then back down.
  // Fade the old frame out, perform the geometry change while it is invisible,
  // then reveal the new layout once WebKit has had a frame to paint it. On
  // X11 the compositor also masks the entire window during that interval:
  // resizing an ARGB window can expose an opaque black rectangle for a frame
  // before WebKit has painted the new size.
  const requestOverlay = useCallback(
    (next: OverlayState) => {
      if (fixedLayout || mode !== 'desktop' || !onResize) {
        applyOverlay(next)
        return
      }
      const phase = phaseRef.current
      if (phase === 'idle') {
        pendingOverlay.current = next
        setFramePhase('hiding')
        return
      }
      if (phase === 'hiding') {
        pendingOverlay.current = next
        return
      }
      if (phase === 'waiting') {
        // The frame is already invisible; apply the change and let the resize
        // listener postpone the reveal until the new geometry has settled.
        applyOverlay(next)
        rescheduleReveal.current?.()
        return
      }
      queuedOverlay.current = next
    },
    [applyOverlay, fixedLayout, mode, onResize],
  )

  const measureFrame = useCallback(
    (immediate = false) => {
      const frame = frameRef.current
      if (!frame) return
      const width = frame.offsetWidth
      const height = frame.offsetHeight
      setFrameSize((previous) =>
        Math.abs(previous.width - width) < 0.5 && Math.abs(previous.height - height) < 0.5
          ? previous
          : { width, height },
      )
      if (fixedLayout) {
        reportFrameRect()
        return
      }
      if (mode !== 'desktop' || !onResize) return
      if (
        Math.abs(lastResize.current.width - width) < 0.5 &&
        Math.abs(lastResize.current.height - height) < 0.5
      ) {
        return
      }
      lastResize.current = { width, height }
      if (resizeTimer.current !== null) window.clearTimeout(resizeTimer.current)
      if (immediate) {
        resizeTimer.current = null
        onResize(width, height)
        return
      }
      resizeTimer.current = window.setTimeout(() => onResize(width, height), 30)
    },
    [fixedLayout, mode, onResize, reportFrameRect],
  )

  const visibleProviders = useMemo(() => {
    const filtered = settings.showDisconnected
      ? providers
      : providers.filter((provider) => provider.status === 'ok')
    const hidden = new Set<string>(settings.hudHiddenProviders.map((id) => providerBaseId(id)))
    return filtered.filter((provider) => !hidden.has(providerBaseId(provider.id)))
  }, [providers, settings.hudHiddenProviders, settings.showDisconnected])

  const edge = mode === 'web' ? placement.edge : settings.hudEdge
  const orientation = edgeOrientation(edge)
  const expanded = hovered || selectedId !== null
  const compactFocus = useMemo(
    () =>
      settings.hudCompact
        ? pickCompactFocus(visibleProviders, settings.hudFocusProvider)
        : null,
    [settings.hudCompact, settings.hudFocusProvider, visibleProviders],
  )
  const displayedProviders =
    settings.hudCompact && !expandedAll
      ? compactFocus
        ? [compactFocus]
        : []
      : visibleProviders
  const compactToggleVisible = settings.hudCompact && visibleProviders.length > 1
  const compactCollapsed =
    settings.hudCompact && !expandedAll && visibleProviders.length > 1
  const selectedProvider = useMemo(
    () => visibleProviders.find((provider) => provider.id === selectedId) ?? null,
    [selectedId, visibleProviders],
  )

  useEffect(() => {
    if (selectedId && !visibleProviders.some((provider) => provider.id === selectedId)) {
      setSelectedId(null)
    }
  }, [selectedId, visibleProviders])

  useEffect(() => {
    setExpandedAll(false)
    setSelectedId(null)
  }, [settings.hudCompact, settings.hudFocusProvider])

  useEffect(() => {
    if (mode !== 'web') return
    const previous = placementRef.current
    if (previous.edge !== settings.hudEdge) {
      const next = { edge: settings.hudEdge, offset: 0.5 }
      placementRef.current = next
      setPlacement(next)
    }
  }, [mode, settings.hudEdge])

  useEffect(() => {
    const frame = frameRef.current
    if (!frame) return
    const observer = new ResizeObserver(() => measureFrame())
    observer.observe(frame)
    measureFrame()
    // Fonts and the initial WebKit layout can settle after the first frame.
    const settleTimers = [
      window.setTimeout(() => measureFrame(), 220),
      window.setTimeout(() => measureFrame(), 800),
    ]
    return () => {
      observer.disconnect()
      settleTimers.forEach((timer) => window.clearTimeout(timer))
      if (resizeTimer.current !== null) window.clearTimeout(resizeTimer.current)
    }
  }, [measureFrame])

  useEffect(() => {
    if (mode !== 'desktop' || !fixedLayout) return
    const onResize = () => measureFrame(true)
    window.addEventListener('resize', onResize)
    return () => window.removeEventListener('resize', onResize)
  }, [fixedLayout, measureFrame, mode])

  // Report the new size in the same commit that opens or closes the detail
  // card. Relying only on ResizeObserver can leave a blurred WebKit window at
  // its old, much larger size until the next hover.
  useLayoutEffect(() => {
    measureFrame(true)
  }, [
    edge,
    expandedAll,
    fixedLayout,
    hovered,
    measureFrame,
    selectedId,
    settings.hudCompact,
    settings.hudFocusProvider,
    settings.hudHiddenProviders,
    visibleProviders.length,
  ])

  useEffect(() => {
    if (framePhase !== 'hiding') return
    let cancelled = false
    let masked = false
    let handedOff = false
    const unmask = () => {
      if (!masked) return
      masked = false
      void bridge.hudSetTransitionMask(false).catch(() => {})
    }
    const run = async () => {
      await sleep(FRAME_FADE_OUT_MS)
      if (cancelled) return
      if (mode === 'desktop' && onResize) {
        try {
          masked = await bridge.hudSetTransitionMask(true)
        } catch {
          masked = false
        }
      }
      if (cancelled) {
        unmask()
        return
      }
      if (masked) {
        await sleep(FRAME_MASK_SETTLE_MS)
        if (cancelled) {
          unmask()
          return
        }
      }
      const next = pendingOverlay.current
      pendingOverlay.current = null
      if (!next) {
        unmask()
        if (!cancelled) setFramePhase('idle')
        return
      }
      handedOff = true
      applyOverlay(next)
      setFramePhase('waiting')
    }
    void run()
    return () => {
      cancelled = true
      if (!handedOff) unmask()
    }
  }, [applyOverlay, framePhase, mode, onResize])

  useEffect(() => {
    if (framePhase !== 'waiting') return
    let cancelled = false
    let sequence = 0
    const reveal = async (current: number) => {
      // Two frames ensure WebKit has actually painted the resized layout
      // before the compositor opacity mask is lifted.
      await nextFrame()
      if (cancelled || sequence !== current) return
      await nextFrame()
      if (cancelled || sequence !== current) return
      try {
        await bridge.hudSetTransitionMask(false)
      } catch {
        // The Rust fallback timer restores the window if this call fails.
      }
      if (cancelled || sequence !== current) return
      setFramePhase('revealing')
    }
    const scheduleReveal = (delay: number) => {
      sequence += 1
      const current = sequence
      if (revealTimer.current !== null) window.clearTimeout(revealTimer.current)
      revealTimer.current = window.setTimeout(() => {
        revealTimer.current = null
        void reveal(current)
      }, delay)
    }
    // Wait for the window resize event (and a moment for WebKit to paint),
    // then reveal. The fallback covers transitions that do not resize at all,
    // such as switching between two providers whose detail cards are equal in
    // height.
    const onResize = () => scheduleReveal(FRAME_REVEAL_SETTLE_MS)
    rescheduleReveal.current = onResize
    window.addEventListener('resize', onResize)
    scheduleReveal(FRAME_REVEAL_FALLBACK_MS)
    return () => {
      cancelled = true
      sequence += 1
      rescheduleReveal.current = null
      window.removeEventListener('resize', onResize)
      if (revealTimer.current !== null) {
        window.clearTimeout(revealTimer.current)
        revealTimer.current = null
      }
      if (mode === 'desktop') {
        void bridge.hudSetTransitionMask(false).catch(() => {})
      }
    }
  }, [framePhase, mode])

  useEffect(() => {
    if (framePhase !== 'revealing') return
    if (mode === 'desktop') {
      void bridge.hudSetTransitionMask(false).catch(() => {})
    }
    const timer = window.setTimeout(() => {
      const queued = queuedOverlay.current
      queuedOverlay.current = null
      if (queued) {
        pendingOverlay.current = queued
        setFramePhase('hiding')
      } else {
        setFramePhase('idle')
      }
    }, FRAME_REVEAL_DONE_MS)
    return () => window.clearTimeout(timer)
  }, [framePhase, mode])

  useEffect(() => {
    if (mode !== 'web') return
    const update = () => setViewport({ width: window.innerWidth, height: window.innerHeight })
    window.addEventListener('resize', update)
    update()
    return () => window.removeEventListener('resize', update)
  }, [mode])

  useEffect(() => {
    if (!selectedId && !expandedAll && framePhase === 'idle') return
    const closeOverlays = () => {
      requestOverlay({ selectedId: null, expandedAll: false })
    }
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === 'Escape') closeOverlays()
    }
    window.addEventListener('keydown', onKeyDown)
    if (mode === 'web') {
      const onPointerDown = (event: PointerEvent) => {
        const frame = frameRef.current
        if (frame && event.target instanceof Node && !frame.contains(event.target)) {
          closeOverlays()
        }
      }
      document.addEventListener('pointerdown', onPointerDown, true)
      return () => {
        window.removeEventListener('keydown', onKeyDown)
        document.removeEventListener('pointerdown', onPointerDown, true)
      }
    }
    const onBlur = () => {
      window.setTimeout(() => {
        if (!document.hasFocus()) closeOverlays()
      }, 140)
    }
    window.addEventListener('blur', onBlur)
    return () => {
      window.removeEventListener('keydown', onKeyDown)
      window.removeEventListener('blur', onBlur)
    }
  }, [expandedAll, framePhase, mode, requestOverlay, selectedId])

  useEffect(() => {
    return () => {
      dragLoopActive.current = false
      if (dragFrame.current !== null) {
        cancelAnimationFrame(dragFrame.current)
        dragFrame.current = null
      }
      if (dragRef.current?.desktop) {
        dragRef.current = null
        void bridge.hudDragEnd().catch(() => {})
      }
      if (mode === 'desktop') {
        void bridge.hudSetTransitionMask(false).catch(() => {})
      }
      if (shapeRetryTimer.current !== null) {
        window.clearTimeout(shapeRetryTimer.current)
        shapeRetryTimer.current = null
      }
    }
  }, [mode])

  const webPosition = useMemo(() => {
    if (mode !== 'web' || frameSize.width === 0 || frameSize.height === 0) return null
    if (dragPosition) return dragPosition
    const margin = 6
    const width = frameSize.width
    const height = frameSize.height
    let x = 0
    let y = 0
    switch (placement.edge) {
      case 'left':
        x = margin
        y = placement.offset * viewport.height - height / 2
        break
      case 'top':
        x = placement.offset * viewport.width - width / 2
        y = margin
        break
      case 'bottom':
        x = placement.offset * viewport.width - width / 2
        y = viewport.height - height - margin
        break
      default:
        x = viewport.width - width - margin
        y = placement.offset * viewport.height - height / 2
        break
    }
    return {
      x: clamp(x, margin, viewport.width - width - margin),
      y: clamp(y, margin, viewport.height - height - margin),
    }
  }, [dragPosition, frameSize.height, frameSize.width, mode, placement, viewport])

  const scheduleDesktopDragFrame = () => {
    if (!dragLoopActive.current) return
    dragFrame.current = requestAnimationFrame(() => {
      dragFrame.current = null
      if (!dragLoopActive.current) return
      void bridge
        .hudDragUpdate()
        .catch(() => {})
        .finally(() => {
          if (dragLoopActive.current) scheduleDesktopDragFrame()
        })
    })
  }

  const handlePointerDown = (event: ReactPointerEvent<HTMLDivElement>) => {
    if (event.button !== 0) return
    const target = event.target as HTMLElement
    if (target.closest('.hud-item, .hud-expand')) return
    if (mode === 'desktop') {
      event.preventDefault()
      dragRef.current = {
        pointerId: event.pointerId,
        startX: event.clientX,
        startY: event.clientY,
        originX: 0,
        originY: 0,
        moved: true,
        desktop: true,
      }
      try {
        event.currentTarget.setPointerCapture(event.pointerId)
      } catch {
        // Pointer capture can fail if the pointer is already released.
      }
      void bridge
        .hudDragStart()
        .then(() => {
          if (!dragRef.current?.desktop) return
          dragLoopActive.current = true
          scheduleDesktopDragFrame()
        })
        .catch(() => {
          dragRef.current = null
        })
      return
    }
    const frame = frameRef.current
    if (!frame) return
    const rect = frame.getBoundingClientRect()
    dragRef.current = {
      pointerId: event.pointerId,
      startX: event.clientX,
      startY: event.clientY,
      originX: rect.left,
      originY: rect.top,
      moved: false,
      desktop: false,
    }
    event.currentTarget.setPointerCapture(event.pointerId)
    event.preventDefault()
  }

  const handlePointerMove = (event: ReactPointerEvent<HTMLDivElement>) => {
    const drag = dragRef.current
    if (!drag || drag.pointerId !== event.pointerId || drag.desktop) return
    const deltaX = event.clientX - drag.startX
    const deltaY = event.clientY - drag.startY
    if (Math.hypot(deltaX, deltaY) > 3) drag.moved = true
    setDragPosition({
      x: clamp(drag.originX + deltaX, 6, viewport.width - frameSize.width - 6),
      y: clamp(drag.originY + deltaY, 6, viewport.height - frameSize.height - 6),
    })
  }

  const finishDrag = (event: ReactPointerEvent<HTMLDivElement>) => {
    const drag = dragRef.current
    if (!drag || drag.pointerId !== event.pointerId) return
    if (drag.desktop) {
      dragRef.current = null
      dragLoopActive.current = false
      if (dragFrame.current !== null) {
        cancelAnimationFrame(dragFrame.current)
        dragFrame.current = null
      }
      void bridge.hudDragEnd().catch(() => {})
      return
    }
    dragRef.current = null
    if (!drag.moved) {
      setDragPosition(null)
      return
    }
    const deltaX = event.clientX - drag.startX
    const deltaY = event.clientY - drag.startY
    const left = clamp(drag.originX + deltaX, 6, viewport.width - frameSize.width - 6)
    const top = clamp(drag.originY + deltaY, 6, viewport.height - frameSize.height - 6)
    const centerX = left + frameSize.width / 2
    const centerY = top + frameSize.height / 2
    const distances: Array<[HudEdge, number]> = [
      ['left', centerX],
      ['right', viewport.width - centerX],
      ['top', centerY],
      ['bottom', viewport.height - centerY],
    ]
    const nextEdge = distances.reduce((best, entry) => (entry[1] < best[1] ? entry : best))[0]
    const next: Placement = { edge: nextEdge, offset: 0.5 }
    placementRef.current = next
    setPlacement(next)
    setDragPosition(null)
    onEdgeChange?.(nextEdge)
  }

  const itemElements = displayedProviders.map((provider) => {
    const meter = primaryMeter(provider)
    const severity = resolveSeverity(provider, meter)
    const ringColor =
      provider.status === 'unconfigured'
        ? '#4B5563'
        : provider.status === 'error'
          ? '#F5B94A'
          : severity.color
    const ringPercent =
      provider.status !== 'ok'
        ? provider.status === 'error' && meter
          ? meter.kind === 'balance' || meter.unlimited
            ? 100
            : meter.remainingPercent ?? 0
          : 0
        : meter?.kind === 'balance' || meter?.unlimited
          ? 100
          : (meter?.remainingPercent ?? 0)
    const value = hudValue(provider, meter, ringColor)
    const title =
      provider.status === 'unconfigured'
        ? `${provider.name} · 未连接`
        : provider.status === 'error'
          ? `${provider.name} · 读取异常`
          : meter
            ? `${provider.name} · ${meter.kind === 'balance' ? '余额 ' : '剩余 '}${meterValue(meter)}`
            : provider.name
    const interactionHint = compactCollapsed ? '点击展开全部平台' : '点击查看详情'
    return (
      <button
        aria-label={`${title}，${interactionHint}`}
        aria-pressed={selectedId === provider.id}
        className={`hud-item ${selectedId === provider.id ? 'is-selected' : ''} ${
          provider.status === 'unconfigured' ? 'is-offline' : ''
        }`}
        key={provider.id}
        onClick={() => {
          if (compactCollapsed) {
            requestOverlay({ selectedId: null, expandedAll: true })
            return
          }
          const target = framePhase === 'hiding' && pendingOverlay.current
          const targetSelectedId = target ? target.selectedId : selectedId
          const targetExpandedAll = target ? target.expandedAll : expandedAll
          requestOverlay({
            selectedId: targetSelectedId === provider.id ? null : provider.id,
            expandedAll: targetExpandedAll,
          })
        }}
        title={compactCollapsed ? `${title} · ${interactionHint}` : title}
        type="button"
      >
        <Ring
          color={ringColor}
          dashed={provider.status === 'unconfigured'}
          percent={ringPercent}
          size={42}
          stroke={3.2}
          track="rgba(255,255,255,.14)"
        >
          <span
            className="hud-icon"
            style={{
              color: provider.status === 'unconfigured' ? 'rgba(255,255,255,.34)' : provider.accent,
            }}
          >
            <BrandIcon id={provider.id} size={18} />
          </span>
        </Ring>
        <span className="hud-value" style={{ color: value.color }}>
          {value.text}
        </span>
      </button>
    )
  })

  const toggleExpandedAll = () => {
    const next = !expandedAll
    requestOverlay({
      selectedId: next ? selectedId : null,
      expandedAll: next,
    })
  }
  const controlRotation =
    orientation === 'vertical' ? (expandedAll ? 180 : 0) : expandedAll ? 90 : -90

  const capsule = (
    <div
      className={`hud-capsule ${expanded ? 'is-expanded' : ''}`}
      ref={capsuleRef}
      onMouseEnter={() => setHovered(true)}
      onMouseLeave={() => setHovered(false)}
      onLostPointerCapture={finishDrag}
      onPointerCancel={finishDrag}
      onPointerDown={handlePointerDown}
      onPointerMove={handlePointerMove}
      onPointerUp={finishDrag}
    >
      <span aria-hidden="true" className="hud-grip" />
      {itemElements.length > 0 ? (
        itemElements
      ) : (
        <button
          aria-label="打开设置"
          className="hud-item hud-empty-item"
          onClick={() => onOpenSettings?.()}
          title="没有可显示的平台，点击打开设置"
          type="button"
        >
          <span className="hud-empty-ring">
            <Plus size={17} />
          </span>
        </button>
      )}
      {compactToggleVisible ? (
        <button
          aria-expanded={expandedAll}
          aria-label={expandedAll ? '收起平台列表' : '展开全部平台'}
          className="hud-expand"
          onClick={toggleExpandedAll}
          title={expandedAll ? '收起平台列表' : '展开全部平台'}
          type="button"
        >
          <ChevronDown
            size={14}
            style={{ transform: `rotate(${controlRotation}deg)` }}
          />
        </button>
      ) : null}
    </div>
  )

  const detail = selectedProvider ? (
    <div className={`hud-detail ${mode === 'web' ? 'is-web' : ''}`} key={selectedProvider.id}>
      <QuotaDetail
        compact={true}
        histories={histories}
        now={now}
        onClose={() => requestOverlay({ selectedId: null, expandedAll })}
        onOpenDashboard={onOpenDashboard}
        onOpenSettings={onOpenSettings}
        onRefresh={onRefresh}
        provider={selectedProvider}
        refreshing={refreshing}
      />
    </div>
  ) : null

  const frameClass = `hud-frame${glass ? ' is-glass' : ''}${
    framePhase === 'hiding'
      ? ' is-hiding'
      : framePhase === 'waiting'
        ? ' is-waiting'
        : framePhase === 'revealing'
          ? ' is-revealing'
          : ''
  }`

  if (mode === 'desktop') {
    return (
      <div
        className={`hud-shell hud-desktop edge-${edge}${fixedLayout ? ' is-fixed' : ''}`}
        data-orientation={orientation}
        onMouseLeave={() => setHovered(false)}
      >
        <div className={frameClass} data-edge={edge} ref={frameRef}>
          {capsule}
          {detail}
        </div>
      </div>
    )
  }

  return (
    <div className="hud-floating" data-edge={edge}>
      <div
        className={frameClass}
        data-edge={edge}
        ref={frameRef}
        style={
          webPosition
            ? { left: `${webPosition.x}px`, top: `${webPosition.y}px`, position: 'absolute' }
            : { visibility: 'hidden', left: 0, top: 0, position: 'absolute' }
        }
      >
        {capsule}
        {detail}
      </div>
    </div>
  )
}
