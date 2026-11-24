import { ArrowDownToLine, RefreshCw } from 'lucide-react'
import { displayStyle } from '../theme'

export function SyncCenter() {
  return (
    <div className="mx-auto w-full max-w-3xl px-6 pt-10 pb-28">
      <h1 style={{ ...displayStyle(800), fontSize: 34 }}>Sync</h1>
      <p className="mt-2 text-[15px]" style={{ color: 'var(--kyoku-muted)' }}>
        Downloads, auto-sync, and Apple Music export live here.
      </p>

      <div
        className="mt-8 flex flex-col items-center gap-3 rounded-3xl border px-6 py-14 text-center"
        style={{
          background: 'var(--kyoku-raised)',
          borderColor: 'color-mix(in srgb, var(--kyoku-ink) 10%, transparent)',
        }}
      >
        <span
          className="grid h-12 w-12 place-items-center rounded-2xl"
          style={{ background: 'var(--kyoku-accent-soft)' }}
        >
          <ArrowDownToLine size={22} style={{ color: 'var(--kyoku-accent)' }} strokeWidth={1.8} />
        </span>
        <p style={{ ...displayStyle(700), fontSize: 19 }}>Nothing syncing yet</p>
        <p className="max-w-sm text-sm" style={{ color: 'var(--kyoku-muted)' }}>
          Phase 2 adds the download queue, phase 5 adds the auto-sync daemon
          and Music.app export with duplicate checks.
        </p>
        <div
          className="mt-2 flex items-center gap-2 text-sm"
          style={{ color: 'var(--kyoku-muted)' }}
        >
          <RefreshCw size={14} strokeWidth={1.8} />
          <span className="text-xs">Auto-sync checks every 30 min (FLAC default)</span>
        </div>
      </div>
    </div>
  )
}
