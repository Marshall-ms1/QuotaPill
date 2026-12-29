import type { CSSProperties } from 'react'

import appIcon from '../assets/app-icon.png'

export function AppMark({ size = 30, className, style }: { size?: number; className?: string; style?: CSSProperties }) {
  return (
    <img
      alt=""
      aria-hidden="true"
      className={className}
      draggable={false}
      height={size}
      src={appIcon}
      style={style}
      width={size}
    />
  )
}
