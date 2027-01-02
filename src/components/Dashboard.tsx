import { useEffect, useMemo, useState } from 'react'
import {
  Clock3,
  Gauge,
  KeyRound,
  Layers,
  Lock,
  RefreshCw,
  Sparkles,
  TriangleAlert,
} from 'lucide-react'

import type { AiUseData } from '../hooks/useAiUseData'
import type { Meter, ProviderId, ProviderSnapshot } from '../types'
import { providerOrder } from '../lib/catalog'
import { formatDuration, formatUpdated, primaryMeter, resolveSeverity } from '../lib/format'
import { DockPreview } from './DockPreview'
import { ProviderCard } from './ProviderCard'
import { QuotaDetail } from './QuotaDetail'
import { Titlebar } from './Titlebar'

interface DashboardProps {
  data: AiUseData
  onOpenSettings: (providerId?: ProviderId) => void
}

interface ConnectedMeter {
  provider: ProviderSnapshot
  meter: Meter
  remaining: number
}

export function Dashboard({ data, onOpenSettings }: DashboardProps) {
  const [detailId, setDetailId] = useState<string | null>(null)
  const providers = useMemo(() => providerOrder(data.providers), [data.providers])
  const detailProvider = providers.find((provider) => provider.id === detailId) ?? null

  useEffect(() => {
    if (detailId && !providers.some((provider) => provider.id === detailId)) {
      setDetailId(null)
    }
  }, [detailId, providers])

  useEffect(() => {
    if (!detailProvider) return
    const previousOverflow = document.body.style.overflow
    document.body.style.overflow = 'hidden'
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === 'Escape') setDetailId(null)
    }
    window.addEventListener('keydown', onKeyDown)
    return () => {
      document.body.style.overflow = previousOverflow
      window.removeEventListener('keydown', onKeyDown)
    }
  }, [detailProvider])

  const connected = providers.filter((provider) => provider.status === 'ok')
  const allUnconfigured = !data.isDemo && providers.length > 0 && providers.every((provider) => provider.status === 'unconfigured')

  const percentMeters = useMemo<ConnectedMeter[]>(() => {
    const entries: ConnectedMeter[] = []
    for (const provider of providers) {
      if (provider.status !== 'ok') continue
      const meter = primaryMeter(provider)
      if (!meter || meter.kind !== 'percent' || meter.unlimited) continue
      entries.push({ provider, meter, remaining: meter.remainingPercent ?? 0 })
    }
    return entries
  }, [providers])

  const averageRemaining =
    percentMeters.length > 0
      ? percentMeters.reduce((sum, entry) => sum + entry.remaining, 0) / percentMeters.length
      : null

  const lowest = useMemo(
    () => [...percentMeters].sort((left, right) => left.remaining - right.remaining)[0] ?? null,
    [percentMeters],
  )
  const lowestSeverity = lowest ? resolveSeverity(lowest.provider, lowest.meter) : null

  const nextReset = useMemo(() => {
    const candidates: Array<{ provider: ProviderSnapshot; meter: Meter; at: number }> = []
    for (const provider of providers) {
      if (provider.status !== 'ok') continue
      for (const meter of provider.meters) {
        if (meter.kind !== 'percent' || meter.unlimited || !meter.resetsAt) continue
        const at = Date.parse(meter.resetsAt)
        if (Number.isFinite(at) && at > data.now) candidates.push({ provider, meter, at })
      }
    }
    candidates.sort((left, right) => left.at - right.at)
    return candidates[0] ?? null
  }, [data.now, providers])

  const handleOpenProvider = (provider: ProviderSnapshot) => {
    if (provider.status === 'unconfigured') {
      onOpenSettings(provider.id as ProviderId)
      return
    }
    setDetailId(provider.id)
  }

  return (
    <div className="dashboard-shell">
      <Titlebar data={data} onOpenSettings={() => onOpenSettings()} />

      <div className="dashboard-scroll">
      <main className="dashboard-main">
        <section className="hero">
          <div className="hero-copy">
            <div className="eyebrow hero-eyebrow">
              <span className="live-dot" />
              LOCAL-FIRST QUOTA INTELLIGENCE
            </div>
            <h1>
              所有 AI 额度，
              <br />
              <span className="gradient-text">一眼看清。</span>
            </h1>
            <p className="hero-lead">
              把 Claude Code、Codex、Cursor、GitHub Copilot、OpenCode Go、DeepSeek 和
              CodeBuddy 的剩余额度，收进一条贴在屏幕边缘的圆环 HUD。本地读取，直达官方接口。
            </p>
            <div className="hero-actions">
              <button className="button primary" onClick={() => onOpenSettings()} type="button">
                <KeyRound size={15} />
                管理连接
              </button>
              <button
                className="button ghost"
                disabled={data.refreshing}
                onClick={() => void data.refresh()}
                type="button"
              >
                <RefreshCw className={data.refreshing ? 'spin' : undefined} size={15} />
                {data.refreshing ? '正在刷新…' : '立即刷新'}
              </button>
              {data.isDemo ? (
                <span className="hero-note">
                  <Sparkles size={13} />
                  演示数据 · 关闭演示模式后接入真实额度
                </span>
              ) : (
                <span className="hero-note">
                  <Lock size={13} />
                  {formatUpdated(data.refreshedAt, data.now)}
                </span>
              )}
            </div>
          </div>
          <DockPreview
            busy={data.settingsBusy}
            onChangeEdge={(edge) => void data.updateSettings({ hudEdge: edge })}
            providers={providers}
            settings={data.settings}
          />
        </section>

        <section aria-label="额度概况" className="stats-grid">
          <div className="stat-card">
            <div className="stat-icon violet">
              <Layers size={17} />
            </div>
            <div className="stat-label">已连接平台 / 账号</div>
            <div className="stat-value">
              {connected.length}
              <small> / {providers.length}</small>
            </div>
            <div className="stat-sub">本机凭据自动读取</div>
          </div>
          <div className="stat-card">
            <div className="stat-icon teal">
              <Gauge size={17} />
            </div>
            <div className="stat-label">平均剩余额度</div>
            <div className="stat-value">
              {averageRemaining === null ? '—' : `${Math.round(averageRemaining)}%`}
            </div>
            <div className="stat-sub">
              {percentMeters.length > 0
                ? `按 ${percentMeters.length} 个主要额度窗口计算`
                : '等待读取百分比额度'}
            </div>
          </div>
          <div className={`stat-card ${lowestSeverity ? `accent-${lowestSeverity.key}` : ''}`}>
            <div
              className="stat-icon"
              style={{
                color: lowestSeverity?.key === 'critical' ? '#FF6B6B' : lowestSeverity?.key === 'watch' ? '#F5B94A' : '#9FB0FF',
                background:
                  lowestSeverity?.key === 'critical'
                    ? 'rgba(255,107,107,.1)'
                    : lowestSeverity?.key === 'watch'
                      ? 'rgba(245,185,74,.1)'
                      : 'rgba(159,176,255,.1)',
              }}
            >
              <TriangleAlert size={17} />
            </div>
            <div className="stat-label">{lowest ? `最低剩余 · ${lowest.provider.name}` : '最低剩余额度'}</div>
            <div
              className="stat-value"
              style={{ color: lowest ? lowestSeverity?.color : undefined }}
            >
              {lowest ? `${Math.round(lowest.remaining)}%` : '—'}
            </div>
            <div className="stat-sub">
              {lowest
                ? `${lowest.meter.label}窗口 · 最需要关注`
                : '所有主要额度窗口都在等待数据'}
            </div>
          </div>
          <div className="stat-card">
            <div className="stat-icon amber">
              <Clock3 size={17} />
            </div>
            <div className="stat-label">下一次重置</div>
            <div className="stat-value stat-value-time">
              {nextReset ? formatDuration((nextReset.at - data.now) / 1000) : '—'}
            </div>
            <div className="stat-sub">
              {nextReset ? `${nextReset.provider.name} · ${nextReset.meter.label}窗口` : '暂时没有重置时间'}
            </div>
          </div>
        </section>

        {allUnconfigured ? (
          <section className="empty-callout">
            <div className="empty-callout-icon">
              <KeyRound size={22} />
            </div>
            <div className="empty-callout-copy">
              <div className="eyebrow">FIRST RUN</div>
              <h2>连接你的第一个平台</h2>
              <p>
                本机会自动读取 Claude Code、Codex、Cursor、OpenCode Go、GitHub CLI 和
                CodeBuddy 的登录状态，也可以手动粘贴一枚令牌。凭据不会离开这台电脑。
              </p>
            </div>
            <div className="empty-callout-actions">
              <button className="button primary" onClick={() => onOpenSettings()} type="button">
                打开凭据设置
              </button>
              <button
                className="button ghost"
                onClick={() => void data.updateSettings({ demoMode: true })}
                type="button"
              >
                先看看演示模式
              </button>
            </div>
          </section>
        ) : null}

        <section className="providers-section">
          <div className="section-heading">
            <div>
              <div className="eyebrow">PROVIDER QUOTA</div>
              <h2>平台额度</h2>
              <p>点击卡片查看窗口明细、消耗速率和 24 小时趋势。</p>
            </div>
            <div aria-label="状态图例" className="legend">
              <span>
                <i style={{ background: '#5EEAD4' }} />
                充足
              </span>
              <span>
                <i style={{ background: '#F5B94A' }} />
                注意
              </span>
              <span>
                <i style={{ background: '#FF6B6B' }} />
                即将用尽
              </span>
              <span>
                <i style={{ background: '#5F6470' }} />
                未连接
              </span>
            </div>
          </div>
          <div className="provider-grid">
            {providers.map((provider) => (
              <ProviderCard
                histories={data.histories}
                key={provider.id}
                now={data.now}
                onOpen={handleOpenProvider}
                provider={provider}
              />
            ))}
          </div>
        </section>

        <footer className="dashboard-footer">
          <span>
            <Lock size={12} />
            数据只保存在本机 · 请求直达官方接口
          </span>
          <span>
            {data.isDemo ? '演示数据' : formatUpdated(data.refreshedAt, data.now)} · v{data.appVersion}
          </span>
        </footer>
      </main>
      </div>

      {detailProvider ? (
        <div
          className="drawer-layer"
          onMouseDown={(event) => {
            if (event.target === event.currentTarget) setDetailId(null)
          }}
        >
          <aside
            aria-label={`${detailProvider.name} 额度详情`}
            aria-modal="true"
            className="provider-drawer"
            role="dialog"
          >
            <QuotaDetail
              histories={data.histories}
              now={data.now}
              onClose={() => setDetailId(null)}
              onOpenSettings={(providerId) => {
                setDetailId(null)
                onOpenSettings(providerId)
              }}
              onRefresh={(providerId) => {
                void data.refreshProvider(providerId)
              }}
              provider={detailProvider}
              refreshing={data.refreshing}
              showHeroRing={true}
            />
          </aside>
        </div>
      ) : null}

      {data.error ? (
        <div className="toast error" role="alert">
          <TriangleAlert size={16} />
          <span>{data.error}</span>
          <button aria-label="关闭错误提示" onClick={data.dismissError} type="button">
            ×
          </button>
        </div>
      ) : null}
    </div>
  )
}
