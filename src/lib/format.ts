import type { Meter, ProviderSnapshot } from '../types'

export function clampPercent(value: number): number {
  if (!Number.isFinite(value)) return 0
  return Math.min(100, Math.max(0, value))
}

export function formatPercent(value: number | null | undefined, digits = 0): string {
  if (value === null || value === undefined || !Number.isFinite(value)) return '—'
  return `${value.toFixed(digits)}%`
}

export function currencySymbol(currency: string | null | undefined): string {
  switch (currency) {
    case 'CNY':
    case 'RMB':
      return '¥'
    case 'USD':
      return '$'
    case 'EUR':
      return '€'
    case 'GBP':
      return '£'
    default:
      return currency ? `${currency} ` : ''
  }
}

export function formatMoney(value: number | null | undefined, currency?: string | null, digits = 2): string {
  if (value === null || value === undefined || !Number.isFinite(value)) return '—'
  return `${currencySymbol(currency)}${value.toFixed(digits)}`
}

export function formatDuration(seconds: number): string {
  if (!Number.isFinite(seconds) || seconds <= 0) return '不到 1 分钟'
  const totalMinutes = Math.max(1, Math.round(seconds / 60))
  const days = Math.floor(totalMinutes / (24 * 60))
  const hours = Math.floor((totalMinutes % (24 * 60)) / 60)
  const minutes = totalMinutes % 60
  if (days > 0) {
    return hours > 0 ? `${days} 天 ${hours} 小时` : `${days} 天`
  }
  if (hours > 0) {
    return minutes > 0 ? `${hours} 小时 ${minutes} 分` : `${hours} 小时`
  }
  return `${minutes} 分钟`
}

export function formatReset(resetsAt: string | null | undefined, now: number): string {
  if (!resetsAt) return '未提供重置时间'
  const target = Date.parse(resetsAt)
  if (!Number.isFinite(target)) return '未提供重置时间'
  const diff = target - now
  if (diff <= 0) return '即将重置'
  return `${formatDuration(diff / 1000)}后重置`
}

export function formatAbsoluteTime(iso: string | null | undefined): string {
  if (!iso) return '—'
  const date = new Date(iso)
  if (Number.isNaN(date.getTime())) return '—'
  return new Intl.DateTimeFormat('zh-CN', {
    month: 'short',
    day: 'numeric',
    hour: '2-digit',
    minute: '2-digit',
    hour12: false,
  }).format(date)
}

export function formatUpdated(updatedAt: string | null | undefined, now: number): string {
  if (!updatedAt) return '尚未刷新'
  const timestamp = Date.parse(updatedAt)
  if (!Number.isFinite(timestamp)) return '尚未刷新'
  const seconds = Math.max(0, (now - timestamp) / 1000)
  if (seconds < 45) return '刚刚刷新'
  if (seconds < 3600) return `${Math.max(1, Math.round(seconds / 60))} 分钟前刷新`
  if (seconds < 86400) return `${Math.round(seconds / 3600)} 小时前刷新`
  return `${Math.round(seconds / 86400)} 天前刷新`
}

export function formatClock(timestamp: number): string {
  return new Intl.DateTimeFormat('zh-CN', {
    hour: '2-digit',
    minute: '2-digit',
    hour12: false,
  }).format(new Date(timestamp))
}

export function formatEta(seconds: number | null | undefined): string {
  if (seconds === null || seconds === undefined || !Number.isFinite(seconds) || seconds <= 0) {
    return '—'
  }
  if (seconds < 3600) return `约 ${Math.max(1, Math.ceil(seconds / 60))} 分钟`
  if (seconds < 86400) {
    const hours = Math.floor(seconds / 3600)
    const minutes = Math.round((seconds % 3600) / 60)
    return minutes > 0 ? `约 ${hours} 小时 ${minutes} 分` : `约 ${hours} 小时`
  }
  const days = Math.floor(seconds / 86400)
  const hours = Math.floor((seconds % 86400) / 3600)
  return hours > 0 ? `约 ${days} 天 ${hours} 小时` : `约 ${days} 天`
}

export function meterValue(meter: Meter): string {
  if (meter.unlimited) return '不限量'
  if (meter.kind === 'balance') return formatMoney(meter.balance, meter.currency)
  return formatPercent(meter.remainingPercent ?? (meter.usedPercent !== null ? 100 - meter.usedPercent : null))
}

export function meterBigValue(meter: Meter): string {
  if (meter.unlimited) return '∞'
  if (meter.kind === 'balance') return formatMoney(meter.balance, meter.currency)
  return formatPercent(meter.remainingPercent ?? (meter.usedPercent !== null ? 100 - meter.usedPercent : null))
}

export function meterSubline(meter: Meter, now: number): string {
  if (meter.kind === 'balance') return meter.note ?? '可用余额'
  if (meter.unlimited) return meter.note ?? '当前套餐未报告上限'
  const used = meter.usedPercent !== null ? `已用 ${formatPercent(meter.usedPercent)}` : ''
  const reset = meter.resetsAt ? formatReset(meter.resetsAt, now) : ''
  return [used, reset].filter(Boolean).join(' · ')
}

export type SeverityKey = 'healthy' | 'watch' | 'critical' | 'balance' | 'unlimited' | 'offline' | 'error'

export interface Severity {
  key: SeverityKey
  label: string
  color: string
}

export function primaryMeter(provider: ProviderSnapshot): Meter | null {
  if (provider.meters.length === 0) return null
  if (provider.primaryMeterId) {
    const found = provider.meters.find((meter) => meter.id === provider.primaryMeterId)
    if (found) return found
  }
  return (
    provider.meters.find((meter) => meter.kind === 'percent' && !meter.unlimited) ??
    provider.meters[0] ??
    null
  )
}

export function resolveSeverity(provider: ProviderSnapshot, meter: Meter | null): Severity {
  if (provider.status === 'unconfigured') {
    return { key: 'offline', label: '未连接', color: '#5F6470' }
  }
  if (provider.status === 'error') {
    return { key: 'error', label: '读取异常', color: '#F5B94A' }
  }
  if (!meter) {
    return { key: 'offline', label: '暂无数据', color: '#5F6470' }
  }
  if (meter.unlimited) {
    return { key: 'unlimited', label: '不限量', color: provider.accent }
  }
  if (meter.kind === 'balance') {
    return { key: 'balance', label: '可用余额', color: provider.accent }
  }
  const remaining = meter.remainingPercent ?? 100
  if (remaining <= 15) {
    return { key: 'critical', label: '即将用尽', color: '#FF6B6B' }
  }
  if (remaining <= 35) {
    return { key: 'watch', label: '注意', color: '#F5B94A' }
  }
  return { key: 'healthy', label: '充足', color: provider.accent }
}

export function maskEmail(value: string | null | undefined): string {
  if (!value) return ''
  const trimmed = value.trim()
  const at = trimmed.indexOf('@')
  if (at <= 1) return trimmed
  return `${trimmed.slice(0, 1)}***${trimmed.slice(at)}`
}
