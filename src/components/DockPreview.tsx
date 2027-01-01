import { Move, PanelBottom, PanelLeft, PanelRight, PanelTop } from 'lucide-react'

import type { HudEdge, ProviderSnapshot, Settings } from '../types'
import { EDGE_LABELS, providerBaseId } from '../lib/catalog'
import { primaryMeter, resolveSeverity } from '../lib/format'
import { BrandIcon } from './BrandIcon'
import { Ring } from './Ring'

interface DockPreviewProps {
  providers: ProviderSnapshot[]
  settings: Settings
  busy?: boolean
  onChangeEdge: (edge: HudEdge) => void
}

const EDGE_OPTIONS: Array<{ edge: HudEdge; label: string; icon: typeof PanelLeft }> = [
  { edge: 'left', label: '左', icon: PanelLeft },
  { edge: 'right', label: '右', icon: PanelRight },
  { edge: 'top', label: '上', icon: PanelTop },
  { edge: 'bottom', label: '下', icon: PanelBottom },
]

export function DockPreview({ providers, settings, busy = false, onChangeEdge }: DockPreviewProps) {
  const hidden = new Set<string>(settings.hudHiddenProviders.map((id) => providerBaseId(id)))
  const shown = (settings.showDisconnected
    ? providers
    : providers.filter((provider) => provider.status === 'ok')
  ).filter((provider) => !hidden.has(providerBaseId(provider.id)))
  const rings = shown.map((provider) => {
    const meter = primaryMeter(provider)
    const severity = resolveSeverity(provider, meter)
    const color =
      provider.status === 'unconfigured'
        ? '#5D6270'
        : provider.status === 'error'
          ? '#F5B94A'
          : severity.color
    const percent =
      provider.status !== 'ok' || !meter
        ? 0
        : meter.kind === 'balance' || meter.unlimited
          ? 100
          : meter.remainingPercent ?? 0
    return { provider, color, percent }
  })
  // Keep the mini capsule inside the fixed preview stage when there are many
  // accounts (e.g. several OpenCode Go logins).
  const ringSize = Math.max(
    10,
    Math.min(23, Math.floor((158 - Math.max(0, rings.length - 1) * 2) / Math.max(1, rings.length))),
  )
  const ringStroke = ringSize >= 18 ? 2 : 1.5
  const ringIconSize = Math.max(6, Math.round(ringSize * 0.39))

  return (
    <aside className="dock-card">
      <div className="dock-head">
        <div>
          <div className="eyebrow">HUD 停靠</div>
          <div className="dock-title">屏幕边缘</div>
        </div>
        <span className="dock-current">{EDGE_LABELS[settings.hudEdge]}</span>
      </div>
      <div className="dock-stage" data-edge={settings.hudEdge}>
        <div className="dock-window">
          <div className="dock-window-dots">
            <span />
            <span />
            <span />
          </div>
          <div className="dock-window-lines">
            <i />
            <i />
            <i />
          </div>
        </div>
        <div className="dock-mini-capsule">
          {rings.length > 0 ? (
            rings.map(({ provider, color, percent }) => (
              <Ring
                color={color}
                dashed={provider.status === 'unconfigured'}
                glow={false}
                key={provider.id}
                percent={percent}
                size={ringSize}
                stroke={ringStroke}
                track="rgba(255,255,255,.16)"
              >
                <span
                  className="dock-mini-icon"
                  style={{
                    color:
                      provider.status === 'unconfigured'
                        ? 'rgba(255,255,255,.35)'
                        : provider.accent,
                  }}
                >
                  <BrandIcon id={provider.id} size={ringIconSize} />
                </span>
              </Ring>
            ))
          ) : (
            <span className="dock-mini-empty" />
          )}
        </div>
      </div>
      <div className="dock-caption">
        <Move size={13} />
        拖动 HUD 到任意边缘，自动吸附
      </div>
      <div aria-label="HUD 停靠边缘" className="dock-segment" role="group">
        {EDGE_OPTIONS.map(({ edge, label, icon: Icon }) => (
          <button
            aria-pressed={settings.hudEdge === edge}
            className={settings.hudEdge === edge ? 'is-active' : ''}
            disabled={busy}
            key={edge}
            onClick={() => onChangeEdge(edge)}
            type="button"
          >
            <Icon size={14} />
            {label}
          </button>
        ))}
      </div>
    </aside>
  )
}
