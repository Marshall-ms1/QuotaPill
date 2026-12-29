import type { CSSProperties, ReactNode } from 'react'

import { clampPercent } from '../lib/format'

function withAlpha(color: string, alpha: number): string {
  const match = /^#([0-9a-f]{6})$/i.exec(color)
  if (!match) return color
  const value = parseInt(match[1], 16)
  const red = (value >> 16) & 255
  const green = (value >> 8) & 255
  const blue = value & 255
  return `rgba(${red}, ${green}, ${blue}, ${alpha})`
}

interface RingProps {
  size: number
  stroke: number
  percent: number
  color: string
  track?: string
  children?: ReactNode
  className?: string
  style?: CSSProperties
  glow?: boolean
  dashed?: boolean
  transition?: boolean
}

export function Ring({
  size,
  stroke,
  percent,
  color,
  track = 'rgba(255, 255, 255, 0.09)',
  children,
  className,
  style,
  glow = true,
  dashed = false,
  transition = true,
}: RingProps) {
  const value = clampPercent(percent)
  const radius = (size - stroke) / 2
  const circumference = 2 * Math.PI * radius
  const offset = circumference * (1 - value / 100)
  const dashOffset = dashed ? circumference * 0.94 : offset

  return (
    <span
      className={`ring ${className ?? ''}`}
      style={{ width: size, height: size, ...style }}
    >
      <svg
        aria-hidden="true"
        height={size}
        style={{
          filter: glow && !dashed && value > 0 ? `drop-shadow(0 0 ${stroke * 0.85}px ${withAlpha(color, 0.35)})` : undefined,
        }}
        viewBox={`0 0 ${size} ${size}`}
        width={size}
      >
        <circle
          cx={size / 2}
          cy={size / 2}
          fill="none"
          r={radius}
          stroke={track}
          strokeDasharray={dashed ? `${stroke * 0.55} ${stroke * 1.25}` : undefined}
          strokeLinecap="round"
          strokeWidth={stroke}
        />
        {!dashed && (
          <circle
            className="ring-progress"
            cx={size / 2}
            cy={size / 2}
            fill="none"
            r={radius}
            stroke={color}
            strokeDasharray={circumference}
            strokeDashoffset={dashOffset}
            strokeLinecap="round"
            strokeWidth={stroke}
            style={{
              transform: `rotate(-90deg)`,
              transformOrigin: '50% 50%',
              transition: transition
                ? 'stroke-dashoffset 700ms cubic-bezier(0.22, 1, 0.36, 1), stroke 300ms ease'
                : undefined,
            }}
          />
        )}
      </svg>
      {children ? <span className="ring-content">{children}</span> : null}
    </span>
  )
}

export { withAlpha }
