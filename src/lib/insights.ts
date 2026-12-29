import type { RateInfo } from './pacing'
import type { Meter } from '../types'
import { formatEta, formatMoney } from './format'

export function rateLabel(meter: Meter, rate: RateInfo | undefined): string {
  if (!rate?.available) return '速率积累中'
  const value = rate.ratePerHour ?? 0
  if (meter.kind === 'balance') {
    if (value <= 0.0001) return '近 6 小时余额平稳'
    return `近 6h 消耗 ${formatMoney(value, meter.currency)}/h`
  }
  if (value <= 0.005) return '近 6 小时用量平稳'
  return `近 6h 消耗 ${value >= 10 ? value.toFixed(1) : value.toFixed(2)}%/h`
}

export function estimateLabel(meter: Meter, rate: RateInfo | undefined, now: number): string | null {
  if (!rate?.available || !rate.etaSeconds) return null
  if (meter.kind === 'balance') return `预计 ${formatEta(rate.etaSeconds)}后余额用完`
  const resetAt = meter.resetsAt ? Date.parse(meter.resetsAt) : NaN
  if (Number.isFinite(resetAt) && resetAt > now) {
    if (rate.etaSeconds * 1000 >= resetAt - now) return '按当前速度，重置前不会耗尽'
  }
  return `按当前速度，预计 ${formatEta(rate.etaSeconds)}后耗尽`
}
