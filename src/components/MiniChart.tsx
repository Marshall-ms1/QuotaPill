import { useMemo, useState } from 'react'

import type { ChartSample } from '../lib/pacing'
import { formatClock } from '../lib/format'
import { withAlpha } from './Ring'

const BUCKETS = 30
const DAY = 24 * 60 * 60 * 1000

interface MiniChartProps {
  samples: ChartSample[]
  color: string
  kind: 'percent' | 'balance'
  now: number
  formatValue: (value: number) => string
}

interface Bucket {
  t: number
  v: number | null
}

export function MiniChart({ samples, color, kind, now, formatValue }: MiniChartProps) {
  const [hovered, setHovered] = useState<number | null>(null)

  const buckets = useMemo<Bucket[]>(() => {
    const start = now - DAY
    const result: Bucket[] = Array.from({ length: BUCKETS }, (_, index) => ({
      t: start + ((index + 1) / BUCKETS) * DAY,
      v: null,
    }))
    for (const sample of samples) {
      const position = (sample.t - start) / DAY
      if (position < 0 || position > 1) continue
      const index = Math.min(BUCKETS - 1, Math.floor(position * BUCKETS))
      const bucket = result[index]
      if (bucket.v === null || sample.t >= bucket.t - DAY / BUCKETS) {
        bucket.v = sample.v
      }
    }
    return result
  }, [now, samples])

  const stats = useMemo(() => {
    const values = buckets.map((bucket) => bucket.v).filter((value): value is number => value !== null)
    if (values.length < 2) return null
    const minimum = Math.min(...values)
    const maximum = Math.max(...values)
    let low = minimum
    let high = maximum
    if (kind === 'percent') {
      const pad = Math.max(2, (maximum - minimum) * 0.2)
      low = Math.max(0, minimum - pad)
      high = Math.min(100, maximum + pad)
    } else {
      const pad = Math.max(0.05, (maximum - minimum) * 0.2)
      low = Math.max(0, minimum - pad)
      high = maximum + pad
    }
    if (high - low < 0.0001) high = low + 1
    return { low, high }
  }, [buckets, kind])

  if (!stats) {
    return (
      <div className="spark-empty">
        <span className="spark-empty-line" />
        历史数据积累中
      </div>
    )
  }

  const hoveredBucket = hovered !== null ? buckets[hovered] : null

  return (
    <div className="spark-wrap" onMouseLeave={() => setHovered(null)}>
      <div
        aria-label={`过去 24 小时${kind === 'percent' ? '剩余额度' : '余额'}趋势`}
        className="spark-bars"
        role="img"
      >
        {buckets.map((bucket, index) => {
          const height =
            bucket.v === null
              ? 0
              : Math.max(7, Math.min(100, ((bucket.v - stats.low) / (stats.high - stats.low)) * 100))
          return (
            <span
              className={`spark-bar ${hovered === index ? 'is-hovered' : ''} ${
                index === buckets.length - 1 ? 'is-latest' : ''
              }`}
              key={bucket.t}
              onMouseEnter={() => setHovered(index)}
              style={{
                height: `${height}%`,
                opacity: bucket.v === null ? 0 : 1,
                background:
                  index === buckets.length - 1
                    ? `linear-gradient(to top, ${color}, ${withAlpha(color, 0.35)})`
                    : `linear-gradient(to top, ${withAlpha(color, 0.72)}, ${withAlpha(color, 0.12)})`,
              }}
            />
          )
        })}
      </div>
      {hoveredBucket?.v !== null && hoveredBucket?.v !== undefined ? (
        <div
          className="spark-tip"
          style={{
            left: `${Math.min(88, Math.max(12, ((hovered! + 0.5) / BUCKETS) * 100))}%`,
          }}
        >
          <span>{formatClock(hoveredBucket.t)}</span>
          <strong>{formatValue(hoveredBucket.v)}</strong>
        </div>
      ) : null}
    </div>
  )
}
