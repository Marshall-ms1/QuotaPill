import type { CSSProperties } from 'react'

import { BRAND_PATHS } from '../brandPaths'
import { providerBaseId } from '../lib/catalog'

interface BrandIconProps {
  id: string
  size?: number
  className?: string
  style?: CSSProperties
}

const FALLBACK =
  'M12 2a10 10 0 1 0 0 20 10 10 0 0 0 0-20Zm0 5.2a4.8 4.8 0 1 1 0 9.6 4.8 4.8 0 0 1 0-9.6Z'

// CodeBuddy's mark uses a cut-out cat face, so it needs the even-odd fill rule.
const BRAND_FILL_RULES: Record<string, 'evenodd' | 'nonzero'> = {
  codebuddy: 'evenodd',
}

export function BrandIcon({ id, size = 18, className, style }: BrandIconProps) {
  const base = providerBaseId(id)
  return (
    <svg
      aria-hidden="true"
      className={className}
      height={size}
      style={style}
      viewBox="0 0 24 24"
      width={size}
    >
      <path
        d={BRAND_PATHS[base] ?? FALLBACK}
        fill="currentColor"
        fillRule={BRAND_FILL_RULES[base] ?? 'nonzero'}
      />
    </svg>
  )
}
