import type { CSSProperties } from 'react'

export const TOKENS = {
  accent: 'var(--kyoku-accent)',
  accentSoft: 'var(--kyoku-accent-soft)',
  bg: 'var(--kyoku-bg)',
  bgRaised: 'var(--kyoku-raised)',
  ink: 'var(--kyoku-ink)',
  muted: 'var(--kyoku-muted)',
  border: 'var(--kyoku-border)',
} as const

export const DISPLAY_FONT = '"Bricolage Grotesque", "Inter", system-ui, sans-serif'
export const BODY_FONT = '"Inter", system-ui, -apple-system, sans-serif'

export function displayStyle(weight = 700): CSSProperties {
  return { fontFamily: DISPLAY_FONT, fontWeight: weight, letterSpacing: '-0.02em' }
}

/** Single-motion helper: every animation in Kyoku flows through this. */
export const MOTION = {
  duration: 0.16,
  ease: [0.22, 1, 0.36, 1] as const,
}
