import { PROVIDER_CATALOG, opencodeAccountAccent } from './catalog'
import type { HistoryMap, HistorySample, Meter, ProviderId, ProviderSnapshot } from '../types'

const MINUTE = 60_000
const HOUR = 60 * MINUTE
const DAY = 24 * HOUR

function mulberry32(seed: number): () => number {
  let state = seed >>> 0
  return () => {
    state += 0x6d2b79f5
    let value = state
    value = Math.imul(value ^ (value >>> 15), value | 1)
    value ^= value + Math.imul(value ^ (value >>> 7), value | 61)
    return ((value ^ (value >>> 14)) >>> 0) / 4294967296
  }
}

function hash(text: string): number {
  let value = 2166136261
  for (let index = 0; index < text.length; index += 1) {
    value ^= text.charCodeAt(index)
    value = Math.imul(value, 16777619)
  }
  return value >>> 0
}

function percentMeter(
  id: string,
  label: string,
  usedPercent: number,
  resetsInMs: number,
  now: number,
  windowSeconds: number,
  extra: Partial<Meter> = {},
): Meter {
  return {
    id,
    label,
    kind: 'percent',
    usedPercent,
    remainingPercent: Math.max(0, Math.min(100, 100 - usedPercent)),
    used: extra.used ?? null,
    limit: extra.limit ?? null,
    unit: extra.unit ?? null,
    resetsAt: now + resetsInMs > 0 ? new Date(now + resetsInMs).toISOString() : null,
    windowSeconds,
    balance: null,
    currency: null,
    note: extra.note ?? null,
    unlimited: false,
  }
}

function historyForKey(
  key: string,
  kind: 'percent' | 'balance',
  usedPercent: number,
  balance: number | null,
  now: number,
): HistorySample[] {
  const random = mulberry32(hash(key))
  const points = 49
  const samples: HistorySample[] = []
  if (kind === 'balance') {
    const current = balance ?? 0
    const spent = 4.2
    const start = current + spent
    for (let index = 0; index < points; index += 1) {
      const progress = index / (points - 1)
      const recentShare = progress < 0.72 ? (progress / 0.72) * 0.4 : 0.4 + ((progress - 0.72) / 0.28) * 0.6
      const noise = (random() - 0.5) * 0.04 * Math.sin(progress * Math.PI)
      samples.push({
        t: now - DAY + progress * DAY,
        v: Math.max(0, start - spent * recentShare + noise),
      })
    }
    samples[samples.length - 1].v = current
    return samples
  }

  const delta = Math.min(usedPercent * 0.65, 44)
  const start = Math.max(0, usedPercent - delta)
  for (let index = 0; index < points; index += 1) {
    const progress = index / (points - 1)
    const recentShare = progress < 0.72 ? (progress / 0.72) * 0.4 : 0.4 + ((progress - 0.72) / 0.28) * 0.6
    // A small non-negative wiggle keeps the curve alive without faking a reset.
    const wiggle = progress >= 1 ? 0 : random() * 0.18 * Math.sin(progress * Math.PI)
    samples.push({
      t: now - DAY + progress * DAY,
      v: Math.min(usedPercent, start + delta * recentShare + wiggle),
    })
  }
  samples[samples.length - 1].v = usedPercent
  return samples
}

export interface DemoData {
  providers: ProviderSnapshot[]
  histories: HistoryMap
  refreshedAt: string
}

export function createDemoData(now: number, tick = 0): DemoData {
  const drift = Math.min(2.6, tick * 0.32)
  const accent = new Map<string, string>(
    PROVIDER_CATALOG.map((meta) => [meta.id as string, meta.accent]),
  )
  accent.set('opencode-go-2', opencodeAccountAccent(1))
  const providers: ProviderSnapshot[] = []
  const histories: HistoryMap = {}

  const add = (
    id: ProviderId,
    name: string,
    plan: string | null,
    account: string | null,
    source: string,
    primaryMeterId: string,
    meters: Meter[],
    secondsAgo = 18,
  ) => {
    providers.push({
      id,
      name,
      status: 'ok',
      plan,
      account,
      source,
      error: null,
      hint: null,
      updatedAt: new Date(now - secondsAgo * 1000).toISOString(),
      primaryMeterId,
      meters,
      accent: accent.get(id) ?? '#9CA3AF',
    })
    for (const meter of meters) {
      histories[`${id}:${meter.id}`] = historyForKey(
        `${id}:${meter.id}`,
        meter.kind,
        meter.usedPercent ?? 0,
        meter.balance,
        now,
      )
    }
  }

  const claudeUsed = 58 + drift * 0.7
  add(
    'claude',
    'Claude Code',
    'Max 5x',
    'm***@studio.dev',
    '本机 Claude Code 登录',
    'five_hour',
    [
      percentMeter('five_hour', '5 小时', claudeUsed, 2 * HOUR + 14 * MINUTE, now, 5 * 3600),
      percentMeter('weekly', '每周', 67 + drift * 0.25, 4 * DAY + 7 * HOUR, now, 7 * 86400),
      percentMeter('weekly-sonnet', '每周 · Sonnet', 36 + drift * 0.15, 4 * DAY + 7 * HOUR, now, 7 * 86400),
    ],
    14,
  )

  add(
    'codex',
    'Codex',
    'Plus',
    'd***@studio.dev',
    '本机 Codex 登录',
    'primary',
    [
      percentMeter('primary', '5 小时', 22 + drift * 0.5, 3 * HOUR + 40 * MINUTE, now, 5 * 3600),
      percentMeter('secondary', '每周', 44 + drift * 0.2, 5 * DAY + 2 * HOUR, now, 7 * 86400),
    ],
    21,
  )

  add(
    'cursor',
    'Cursor',
    'Pro',
    'd***@studio.dev',
    '本机 Cursor 登录',
    'included',
    [
      percentMeter('included', '月度额度', 91 + drift * 0.45, 19 * DAY, now, 30 * 86400),
      percentMeter('auto', 'Auto 模型', 72 + drift * 0.2, 19 * DAY, now, 30 * 86400),
      percentMeter('api', 'API 模型', 38 + drift * 0.15, 19 * DAY, now, 30 * 86400),
    ],
    9,
  )

  add(
    'copilot',
    'GitHub Copilot',
    'Pro',
    'octocat',
    'GitHub CLI 登录',
    'premium_interactions',
    [
      percentMeter('premium_interactions', 'Premium 请求', 34 + drift * 0.35, 11 * DAY + 6 * HOUR, now, 30 * 86400, {
        used: 102,
        limit: 300,
        unit: 'requests',
      }),
      percentMeter('chat', 'Chat', 12 + drift * 0.1, 11 * DAY + 6 * HOUR, now, 30 * 86400, {
        used: 600,
        limit: 5000,
        unit: 'requests',
      }),
      percentMeter('completions', 'Completions', 21 + drift * 0.1, 11 * DAY + 6 * HOUR, now, 30 * 86400, {
        used: 840,
        limit: 4000,
        unit: 'requests',
      }),
    ],
    27,
  )

  add(
    'opencode-go',
    'OpenCode Go',
    null,
    null,
    '本机 OpenCode Go 登录',
    'rolling',
    [
      percentMeter('rolling', '5 小时', 17 + drift * 0.4, 1 * HOUR + 25 * MINUTE, now, 5 * 3600),
      percentMeter('weekly', '每周', 31 + drift * 0.2, 3 * DAY + 1 * HOUR, now, 7 * 86400),
      percentMeter('monthly', '月度', 24 + drift * 0.1, 17 * DAY, now, 30 * 86400),
    ],
    12,
  )

  add(
    'opencode-go-2',
    'OpenCode Go · 备用账号',
    null,
    '备用账号',
    '手动令牌',
    'rolling',
    [
      percentMeter('rolling', '5 小时', 34 + drift * 0.35, 2 * HOUR + 40 * MINUTE, now, 5 * 3600),
      percentMeter('weekly', '每周', 58 + drift * 0.15, 4 * DAY + 5 * HOUR, now, 7 * 86400),
      percentMeter('monthly', '月度', 41 + drift * 0.1, 21 * DAY, now, 30 * 86400),
    ],
    16,
  )

  const deepseekBalance = 8.85 - Math.min(0.5, tick * 0.05)
  const deepseekMeter: Meter = {
    id: 'balance',
    label: '账户余额',
    kind: 'balance',
    usedPercent: null,
    remainingPercent: null,
    used: null,
    limit: null,
    unit: 'balance',
    resetsAt: null,
    windowSeconds: null,
    balance: deepseekBalance,
    currency: 'CNY',
    note: '充值余额 6.85 · 赠送余额 2.00',
    unlimited: false,
  }
  add(
    'deepseek',
    'DeepSeek',
    'API',
    null,
    '环境变量',
    'balance',
    [deepseekMeter],
    31,
  )
  histories['deepseek:balance'] = historyForKey('deepseek:balance', 'balance', 0, deepseekBalance, now)

  add(
    'codebuddy',
    'CodeBuddy',
    '企业版',
    '示例企业',
    '本机 CodeBuddy CLI 登录',
    'monthly',
    [
      percentMeter('monthly', '月度积分', 8.95 + drift * 0.35, 23 * DAY, now, 31 * 86400, {
        used: 268.4,
        limit: 3000,
        unit: 'credits',
      }),
    ],
    24,
  )

  return {
    providers,
    histories,
    refreshedAt: new Date(now - 5_000).toISOString(),
  }
}
