import { motion } from 'motion/react'
import type { ReactNode } from 'react'
import { MOTION } from '../theme'

const TABS = [
  { id: 'library', label: 'Library' },
  { id: 'sync', label: 'Sync' },
  { id: 'settings', label: 'Settings' },
] as const

export type TabId = (typeof TABS)[number]['id']

interface PillNavProps {
  active: TabId
  onChange: (tab: TabId) => void
  trailing?: ReactNode
}

/**
 * Centered pill nav — the single nav language of Kyoku.
 * Inspired by the ReactBits pill pattern, rebuilt on our tokens + motion.
 */
export function PillNav({ active, onChange, trailing }: PillNavProps) {
  return (
    <div className="flex flex-col">
      {/* Empty themed drag strip where the old titlebar lived. */}
      <div
        data-tauri-drag-region
        aria-hidden
        className="w-full shrink-0 select-none"
        style={{ height: 44, background: 'var(--kyoku-bg)' }}
      />
      <header className="flex items-center justify-between gap-4 px-6">
        {/* Left slot sits below the traffic lights now that the strip owns that space. */}
        <div className="flex min-w-[120px] items-baseline gap-2 select-none">
        <span
          style={{
            fontFamily: '"Bricolage Grotesque", sans-serif',
            fontWeight: 800,
            fontSize: 22,
            letterSpacing: '-0.03em',
          }}
        >
          Kyoku
        </span>
        <span
          className="inline-block h-2 w-2 rounded-full"
          style={{ background: 'var(--kyoku-accent)' }}
          aria-hidden
        />
      </div>

      <nav
        aria-label="Primary"
        className="flex items-center gap-1 rounded-full border p-1"
        style={{
          borderColor: 'color-mix(in srgb, var(--kyoku-ink) 14%, transparent)',
          background: 'var(--kyoku-raised)',
        }}
      >
        {TABS.map((tab) => {
          const selected = tab.id === active
          return (
            <button
              key={tab.id}
              onClick={() => onChange(tab.id)}
              aria-pressed={selected}
              className="relative rounded-full px-5 py-1.5 text-sm font-medium outline-none"
              style={{
                color: selected ? '#fff' : 'var(--kyoku-muted)',
                transition: `color ${MOTION.duration}s ease-out`,
              }}
            >
              {selected && (
                <motion.span
                  layoutId="kyoku-pill"
                  transition={{ duration: MOTION.duration, ease: [...MOTION.ease] }}
                  className="absolute inset-0 rounded-full"
                  style={{ background: 'var(--kyoku-accent)' }}
                />
              )}
              <span className="relative z-10">{tab.label}</span>
            </button>
          )
        })}
      </nav>

      <div className="flex min-w-[120px] items-center justify-end">{trailing}</div>
      </header>
    </div>
  )
}
