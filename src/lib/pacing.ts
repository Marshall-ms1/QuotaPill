import type { HistoryMap, HistorySample, Meter, ProviderSnapshot } from '../types'

export interface RateInfo {
  /** For percent meters this is +used percentage points per hour. For balances it is spend per hour. */
  ratePerHour: number | null
  etaSeconds: number | null
  available: boolean
  spanMs: number
}

export type PacingMap = Record<string, RateInfo>

const SIX_HOURS = 6 * 60 * 60 * 1000
const MIN_SPAN_MS = 5 * 60 * 1000

function rateFromSamples(
  samples: HistorySample[] | undefined,
  meter: Meter,
  now: number,
): RateInfo {
  const empty: RateInfo = { ratePerHour: null, etaSeconds: null, available: false, spanMs: 0 }
  if (!samples || samples.length < 2) return empty
  const recent = samples
    .filter((sample) => sample.t >= now - SIX_HOURS && sample.t <= now + 60_000 && Number.isFinite(sample.v))
    .sort((left, right) => left.t - right.t)
  if (recent.length < 2) return empty

  const isBalance = meter.kind === 'balance'
  const segment: HistorySample[] = [recent[recent.length - 1]]
  for (let index = recent.length - 2; index >= 0; index -= 1) {
    const older = recent[index]
    const newer = segment[0]
    const resetDetected = isBalance
      ? newer.v > older.v + 0.01 // a top-up breaks the spending curve
      : older.v > newer.v + 0.75 // a quota reset breaks the usage curve
    if (resetDetected) break
    segment.unshift(older)
  }
  if (segment.length < 2) return empty
  const first = segment[0]
  const last = segment[segment.length - 1]
  const spanMs = last.t - first.t
  if (spanMs < MIN_SPAN_MS) return empty
  const hours = spanMs / 3_600_000
  const delta = isBalance ? first.v - last.v : last.v - first.v
  if (!Number.isFinite(delta)) return empty
  const ratePerHour = Math.max(0, delta / hours)
  let etaSeconds: number | null = null
  if (isBalance) {
    const balance = meter.balance ?? 0
    if (ratePerHour > 0.0001 && balance > 0) etaSeconds = (balance / ratePerHour) * 3600
  } else if (ratePerHour > 0.005) {
    const remaining = meter.remainingPercent ?? (meter.usedPercent !== null ? 100 - meter.usedPercent : null)
    if (remaining !== null && remaining > 0) etaSeconds = (remaining / ratePerHour) * 3600
  }
  return { ratePerHour, etaSeconds, available: true, spanMs }
}

export function computePacing(
  provider: ProviderSnapshot,
  histories: HistoryMap,
  now: number,
): PacingMap {
  const result: PacingMap = {}
  for (const meter of provider.meters) {
    const key = `${provider.id}:${meter.id}`
    result[meter.id] = rateFromSamples(histories[key], meter, now)
  }
  return result
}

export interface ChartSample {
  t: number
  v: number
}

/**
 * Normalises a meter's history for display: percent meters become the
 * remaining percentage, balances stay balances. Only the last 24 hours are kept.
 */
export function chartSeries(
  histories: HistoryMap,
  providerId: string,
  meter: Meter,
  now: number,
): ChartSample[] {
  const samples = histories[`${providerId}:${meter.id}`] ?? []
  return samples
    .filter((sample) => sample.t >= now - 24 * 60 * 60 * 1000 && sample.t <= now + 60_000)
    .map((sample) => ({
      t: sample.t,
      v: meter.kind === 'balance' ? sample.v : Math.max(0, Math.min(100, 100 - sample.v)),
    }))
    .sort((left, right) => left.t - right.t)
}
