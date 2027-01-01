import { useMemo } from 'react'
import { ArrowUpRight, ShieldCheck, TriangleAlert } from 'lucide-react'

import type { HistoryMap, Meter, ProviderSnapshot } from '../types'
import {
  clampPercent,
  formatPercent,
  formatReset,
  meterBigValue,
  meterValue,
  primaryMeter,
  resolveSeverity,
} from '../lib/format'
import { estimateLabel, rateLabel } from '../lib/insights'
import { computePacing } from '../lib/pacing'
import { BrandIcon } from './BrandIcon'
import { Ring } from './Ring'

interface ProviderCardProps {
  provider: ProviderSnapshot
  histories: HistoryMap
  now: number
  onOpen: (provider: ProviderSnapshot) => void
}

function secondaryValue(meter: Meter): string {
  return meterValue(meter)
}

export function ProviderCard({ provider, histories, now, onOpen }: ProviderCardProps) {
  const pacing = useMemo(() => computePacing(provider, histories, now), [histories, now, provider])
  const primary = primaryMeter(provider)
  const severity = resolveSeverity(provider, primary)
  const statusLabel =
    provider.status === 'unconfigured' ? '未连接' : provider.status === 'error' ? '读取异常' : severity.label
  const tone = provider.status === 'unconfigured' ? 'offline' : provider.status === 'error' ? 'error' : severity.key
  const isOffline = provider.status === 'unconfigured'
  const hasData = Boolean(primary) && provider.status !== 'unconfigured'
  const subline =
    provider.account && !provider.name.includes(provider.account)
      ? provider.account
      : provider.source || provider.account || '本机凭据'
  const accent = provider.accent
  const ringColor = isOffline
    ? '#5D6270'
    : provider.status === 'error'
      ? '#F5B94A'
      : severity.color
  const ringPercent =
    !primary || isOffline
      ? 0
      : primary.kind === 'balance' || primary.unlimited
        ? 100
        : primary.remainingPercent ?? 0
  const secondary = primary
    ? provider.meters.filter((meter) => meter.id !== primary.id).slice(0, 2)
    : []
  const extraCount = primary ? Math.max(0, provider.meters.filter((meter) => meter.id !== primary.id).length - 2) : 0

  const onKeyDown = (event: React.KeyboardEvent<HTMLElement>) => {
    if (event.key === 'Enter' || event.key === ' ') {
      event.preventDefault()
      onOpen(provider)
    }
  }

  return (
    <article
      aria-label={`${provider.name}${statusLabel}，点击查看详情`}
      className={`provider-card tone-${tone} ${isOffline ? 'is-offline' : ''}`}
      data-provider={provider.id}
      onClick={() => onOpen(provider)}
      onKeyDown={onKeyDown}
      role="button"
      tabIndex={0}
    >
      <div className="pc-top">
        <span
          className="pc-badge"
          style={{
            color: isOffline ? 'rgba(255,255,255,.38)' : accent,
            background: isOffline
              ? 'rgba(255,255,255,.03)'
              : `linear-gradient(145deg, ${accent}26, rgba(255,255,255,.02))`,
            borderColor: isOffline ? 'rgba(255,255,255,.08)' : `${accent}33`,
          }}
        >
          <BrandIcon id={provider.id} size={21} />
        </span>
        <div className="pc-heading">
          <div className="pc-name-row">
            <span className="pc-name">{provider.name}</span>
            {provider.plan ? <span className="pc-plan">{provider.plan}</span> : null}
          </div>
          <div className="pc-sub">
            {isOffline
              ? '等待本机登录或令牌'
              : subline}
          </div>
        </div>
        <span className={`pc-status tone-${tone}`}>
          <i />
          {statusLabel}
        </span>
      </div>

      {isOffline ? (
        <div className="pc-offline">
          <Ring color={accent} dashed={true} percent={0} size={86} stroke={6} track="rgba(255,255,255,.08)">
            <span className="pc-offline-icon">
              <BrandIcon id={provider.id} size={27} />
            </span>
          </Ring>
          <div className="pc-offline-copy">
            <div className="pc-offline-title">连接这个平台</div>
            <p>{provider.hint ?? '需要本机登录或一枚访问令牌。'}</p>
            <span className="pc-link">
              配置凭据
              <ArrowUpRight size={13} />
            </span>
          </div>
        </div>
      ) : hasData && primary ? (
        <>
          <div className="pc-main">
            <Ring color={ringColor} percent={ringPercent} size={86} stroke={6}>
              <span className="pc-ring-icon" style={{ color: accent }}>
                <BrandIcon id={provider.id} size={27} />
              </span>
            </Ring>
            <div className="pc-main-copy">
              <div className="pc-main-label">
                {primary.kind === 'balance' ? (
                  <>
                    账户余额
                    {primary.label !== '账户余额' ? <span> · {primary.label}</span> : null}
                  </>
                ) : (
                  <>
                    {primary.unlimited ? '可用额度' : '剩余额度'}
                    <span> · {primary.label}</span>
                  </>
                )}
              </div>
              <div className="pc-value" style={{ color: ringColor }}>
                {meterBigValue(primary)}
              </div>
              <div className="pc-reset">
                {primary.kind === 'balance'
                  ? '随用随扣 · 无固定重置周期'
                  : primary.unlimited
                    ? primary.note ?? '当前套餐未报告上限'
                    : formatReset(primary.resetsAt, now)}
              </div>
              <div
                className="pc-pacing"
                title={
                  estimateLabel(primary, pacing[primary.id], now) ??
                  rateLabel(primary, pacing[primary.id])
                }
              >
                {rateLabel(primary, pacing[primary.id])}
              </div>
            </div>
          </div>

          {provider.status === 'error' ? (
            <div className="pc-warning" title={provider.error ?? undefined}>
              <TriangleAlert size={12} />
              <span>{provider.error ?? '读取失败，正在显示上一次成功的数据。'}</span>
            </div>
          ) : null}

          <div className="pc-extra">
            {secondary.length > 0
              ? secondary.map((meter) => {
                  const meterSeverity = resolveSeverity(
                    provider.status === 'error' ? { ...provider, status: 'ok' } : provider,
                    meter,
                  )
                  const showBar = meter.kind === 'percent' && !meter.unlimited
                  return (
                    <div className="pc-meter-row" key={meter.id}>
                      <span className="pc-meter-label">{meter.label}</span>
                      {showBar ? (
                        <span className="pc-mini-track">
                          <i
                            style={{
                              width: `${clampPercent(meter.remainingPercent ?? 0)}%`,
                              background: meterSeverity.color,
                            }}
                          />
                        </span>
                      ) : (
                        <span className="pc-mini-spacer" />
                      )}
                      <span className="pc-meter-value" style={{ color: meterSeverity.color }}>
                        {secondaryValue(meter)}
                      </span>
                    </div>
                  )
                })
              : primary.note
                ? <div className="pc-note">{primary.note}</div>
                : (
                  <div className="pc-note">
                    {primary.kind === 'percent' && primary.limit && primary.used !== null
                      ? `已用 ${Math.round(primary.used)} / ${Math.round(primary.limit)} ${
                          primary.unit === 'credits' ? 'credits' : '次请求'
                        }`
                      : `已用 ${formatPercent(primary.usedPercent)}`}
                  </div>
                )}
            {extraCount > 0 ? <div className="pc-note">另有 {extraCount} 个额度窗口</div> : null}
          </div>

          <div className="pc-foot">
            <span className="pc-source" title={provider.source ?? undefined}>
              <ShieldCheck size={12} />
              {provider.source ?? '本机凭据'}
            </span>
            <span className="pc-more">
              {primary.kind === 'balance' && provider.status !== 'error' ? '查看余额' : '查看详情'}
              <ArrowUpRight size={13} />
            </span>
          </div>
        </>
      ) : (
        <>
          <div className="pc-offline">
            <Ring color="#F5B94A" dashed={true} percent={0} size={86} stroke={6} track="rgba(245,185,74,.18)">
              <span className="pc-offline-icon warning">
                <TriangleAlert size={28} />
              </span>
            </Ring>
            <div className="pc-offline-copy">
              <div className="pc-offline-title">暂时读不到额度</div>
              <p>{provider.error ?? '这个平台没有返回可识别的额度数据。'}</p>
              <span className="pc-link">
                查看原因
                <ArrowUpRight size={13} />
              </span>
            </div>
          </div>
          <div className="pc-foot">
            <span className="pc-source">
              <ShieldCheck size={12} />
              {provider.source ?? '本机凭据'}
            </span>
            <span className="pc-more">
              重试 / 检查
              <ArrowUpRight size={13} />
            </span>
          </div>
        </>
      )}
    </article>
  )
}
