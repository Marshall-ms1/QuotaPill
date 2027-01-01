import { useMemo } from 'react'
import {
  ExternalLink,
  RefreshCw,
  Settings2,
  ShieldCheck,
  TriangleAlert,
  X,
} from 'lucide-react'

import type { HistoryMap, Meter, ProviderId, ProviderSnapshot } from '../types'
import { chartSeries, computePacing } from '../lib/pacing'
import { estimateLabel, rateLabel } from '../lib/insights'
import {
  clampPercent,
  formatMoney,
  formatPercent,
  formatReset,
  formatUpdated,
  meterBigValue,
  meterValue,
  primaryMeter,
  resolveSeverity,
} from '../lib/format'
import { BrandIcon } from './BrandIcon'
import { MiniChart } from './MiniChart'
import { Ring } from './Ring'

interface QuotaDetailProps {
  provider: ProviderSnapshot
  histories: HistoryMap
  now: number
  compact?: boolean
  showHeroRing?: boolean
  refreshing?: boolean
  onClose?: () => void
  onOpenSettings?: (providerId: ProviderId) => void
  onOpenDashboard?: () => void
  onRefresh?: (providerId: ProviderId) => void
}

function amountUsage(meter: Meter): string | null {
  if (meter.used === null || meter.limit === null) return null
  const unit = meter.unit === 'credits' ? 'credits' : meter.unit === 'requests' ? '次请求' : meter.unit ?? ''
  const used = Number.isInteger(meter.used) ? meter.used : meter.used.toFixed(1)
  const limit = Number.isInteger(meter.limit) ? meter.limit : meter.limit.toFixed(1)
  return `已用 ${used} / ${limit} ${unit}`.trim()
}

export function QuotaDetail({
  provider,
  histories,
  now,
  compact = false,
  showHeroRing = false,
  refreshing = false,
  onClose,
  onOpenSettings,
  onOpenDashboard,
  onRefresh,
}: QuotaDetailProps) {
  const pacing = useMemo(() => computePacing(provider, histories, now), [histories, now, provider])
  const primary = primaryMeter(provider)
  const severity = resolveSeverity(provider, primary)
  const healthySeverity = provider.status === 'error' ? { ...severity, key: 'error' as const } : severity
  const subline =
    provider.account && !provider.name.includes(provider.account)
      ? provider.account
      : provider.source ?? (provider.status === 'unconfigured' ? '尚未连接' : '本机凭据')
  const chart = useMemo(
    () => (primary ? chartSeries(histories, provider.id, primary, now) : []),
    [histories, now, primary, provider.id],
  )

  const header = (
    <div className="qd-head">
      <div className="qd-identity">
        <span
          className="qd-badge"
          style={{
            color: provider.accent,
            borderColor: `${provider.accent}33`,
            background: `linear-gradient(145deg, ${provider.accent}22, rgba(255,255,255,0.02))`,
          }}
        >
          <BrandIcon id={provider.id} size={compact ? 18 : 21} />
        </span>
        <div className="qd-title">
          <div className="qd-name-row">
            <span className="qd-name">{provider.name}</span>
            {provider.plan ? <span className="qd-plan">{provider.plan}</span> : null}
          </div>
          <div className="qd-sub">
            {subline}
          </div>
        </div>
      </div>
      {onClose ? (
        <button aria-label="关闭详情" className="icon-button qd-close" onClick={onClose} type="button">
          <X size={16} />
        </button>
      ) : null}
    </div>
  )

  if (provider.status === 'unconfigured') {
    return (
      <div className={`quota-detail ${compact ? 'is-compact' : ''}`}>
        {header}
        <div className="qd-state">
          <Ring size={74} stroke={4} percent={0} color={provider.accent} dashed={true}>
            <BrandIcon id={provider.id} size={25} />
          </Ring>
          <div className="qd-state-title">连接 {provider.name}</div>
          <p>{provider.hint ?? '需要本机登录凭据或一枚令牌。'}</p>
          {onOpenSettings ? (
            <button
              className="button primary small"
              onClick={() => onOpenSettings(provider.id as ProviderId)}
              type="button"
            >
              配置凭据
            </button>
          ) : null}
        </div>
      </div>
    )
  }

  if (!primary) {
    return (
      <div className={`quota-detail ${compact ? 'is-compact' : ''}`}>
        {header}
        <div className="qd-state">
          <span className="qd-state-icon warning">
            <TriangleAlert size={28} />
          </span>
          <div className="qd-state-title">读取失败</div>
          <p>{provider.error ?? '这个平台没有返回可识别的额度数据。'}</p>
          <div className="qd-state-actions">
            {onRefresh ? (
              <button
                className="button primary small"
                disabled={refreshing}
                onClick={() => onRefresh(provider.id as ProviderId)}
                type="button"
              >
                <RefreshCw className={refreshing ? 'spin' : undefined} size={14} />
                重试
              </button>
            ) : null}
            {onOpenSettings ? (
              <button
                className="button ghost small"
                onClick={() => onOpenSettings(provider.id as ProviderId)}
                type="button"
              >
                检查凭据
              </button>
            ) : null}
          </div>
        </div>
      </div>
    )
  }

  const primaryPacing = pacing[primary.id]
  const primaryAmount = amountUsage(primary)
  const heroSub =
    primary.kind === 'balance'
      ? primary.note ?? '可用余额'
      : primary.unlimited
        ? primary.note ?? '当前套餐未报告额度上限'
        : [primaryAmount ?? `已用 ${formatPercent(primary.usedPercent)}`, `${primary.label}窗口`].join(' · ')
  const estimate = estimateLabel(primary, primaryPacing, now)
  const primaryColor = provider.status === 'error' ? '#F5B94A' : healthySeverity.color
  const ringPercent =
    primary.kind === 'balance' || primary.unlimited
      ? 100
      : primary.remainingPercent ?? 100 - (primary.usedPercent ?? 0)
  const showMeterRows =
    provider.meters.length > 1 || provider.meters.some((meter) => meter.kind !== 'balance')

  return (
    <div className={`quota-detail ${compact ? 'is-compact' : ''}`}>
      {header}
      {provider.status === 'error' ? (
        <div className="qd-warning">
          <TriangleAlert size={15} />
          <span>{provider.error ?? '读取失败，正在显示上一次成功的数据。'}</span>
        </div>
      ) : null}
      <div className="qd-hero">
        {showHeroRing ? (
          <Ring size={96} stroke={6} percent={ringPercent} color={primaryColor}>
            <BrandIcon id={provider.id} size={31} />
          </Ring>
        ) : null}
        <div className="qd-hero-main">
          <div className="qd-hero-label">
            <span>
              {primary.kind === 'balance'
                ? '账户余额'
                : primary.unlimited
                  ? '可用额度'
                  : '剩余额度'}
            </span>
            {!(primary.kind === 'balance' && primary.label === '账户余额') ? (
              <span className="qd-window-pill">{primary.label}</span>
            ) : null}
          </div>
          <div className="qd-hero-value" style={{ color: primaryColor }}>
            {meterBigValue(primary)}
          </div>
          <div className="qd-hero-sub">{heroSub}</div>
        </div>
        <span className="qd-status" style={{ color: primaryColor, borderColor: `${primaryColor}40` }}>
          <i style={{ background: primaryColor }} />
          {provider.status === 'error' ? '数据可能已过期' : severity.label}
        </span>
      </div>
      <div className="qd-pacing">
        <span>{rateLabel(primary, primaryPacing)}</span>
        {estimate ? <span>{estimate}</span> : null}
      </div>

      {showMeterRows ? (
        <div className="qd-section">
          <div className="qd-section-head">
            <span>额度窗口</span>
            <span>剩余 / 重置</span>
          </div>
          <div className="qd-meters">
            {provider.meters.map((meter) => {
              const meterSeverity = resolveSeverity(
                provider.status === 'error' ? { ...provider, status: 'ok' } : provider,
                meter,
              )
              const color = meterSeverity.color
              const rate = pacing[meter.id]
              const showBar = meter.kind === 'percent' && !meter.unlimited
              return (
                <div className="qd-meter" key={meter.id}>
                  <div className="qd-meter-head">
                    <span className="qd-meter-label">
                      <i style={{ background: color }} />
                      {meter.label}
                    </span>
                    <span className="qd-meter-value" style={{ color }}>
                      {meterValue(meter)}
                    </span>
                  </div>
                  {showBar ? (
                    <div className="qd-meter-track">
                      <span
                        style={{
                          width: `${clampPercent(meter.remainingPercent ?? 0)}%`,
                          background: `linear-gradient(90deg, ${color}88, ${color})`,
                        }}
                      />
                    </div>
                  ) : null}
                  <div className="qd-meter-foot">
                    <span>{rateLabel(meter, rate)}</span>
                    <span>
                      {meter.kind === 'percent' && !meter.unlimited
                        ? formatReset(meter.resetsAt, now)
                        : meter.note ?? '按实际用量计费'}
                    </span>
                  </div>
                </div>
              )
            })}
          </div>
        </div>
      ) : null}

      <div className="qd-chart">
        <div className="qd-section-head">
          <span>{primary.kind === 'balance' ? '24 小时余额趋势' : '24 小时剩余趋势'}</span>
          <span>过去 24 小时</span>
        </div>
        <MiniChart
          color={primaryColor}
          formatValue={(value) =>
            primary.kind === 'balance'
              ? formatMoney(value, primary.currency)
              : `${Math.round(value)}%`
          }
          kind={primary.kind}
          now={now}
          samples={chart}
        />
      </div>

      <div className="qd-foot">
        <div className="qd-source" title={provider.source ?? undefined}>
          <ShieldCheck size={13} />
          <span>{provider.source ?? '本机凭据'}</span>
          <i />
          <span>{formatUpdated(provider.updatedAt, now)}</span>
        </div>
        <div className="qd-actions">
          {onRefresh ? (
            <button
              aria-label="刷新这个平台"
              className="icon-button"
              disabled={refreshing}
              onClick={() => onRefresh(provider.id as ProviderId)}
              title="刷新这个平台"
              type="button"
            >
              <RefreshCw className={refreshing ? 'spin' : undefined} size={15} />
            </button>
          ) : null}
          {onOpenSettings ? (
            <button
              aria-label="管理凭据"
              className="icon-button"
              onClick={() => onOpenSettings(provider.id as ProviderId)}
              title="管理凭据"
              type="button"
            >
              <Settings2 size={15} />
            </button>
          ) : null}
          {onOpenDashboard ? (
            <button
              aria-label="在总览中打开"
              className="icon-button"
              onClick={onOpenDashboard}
              title="在总览中打开"
              type="button"
            >
              <ExternalLink size={15} />
            </button>
          ) : null}
        </div>
      </div>
    </div>
  )
}
