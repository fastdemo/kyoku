import {
  ArrowDownToLine,
  Check,
  Loader2,
  OctagonAlert,
  Play,
  RefreshCw,
  RotateCcw,
  Square,
  Wrench,
} from 'lucide-react'
import { useEffect, useRef, useState } from 'react'
import { invoke } from '@tauri-apps/api/core'
import { useKyoku, type ToolStatus } from '../store'
import { displayStyle, MOTION } from '../theme'

function Card({ children }: { children: React.ReactNode }) {
  return (
    <div
      className="rounded-3xl border px-6 py-6"
      style={{
        background: 'var(--kyoku-raised)',
        borderColor: 'color-mix(in srgb, var(--kyoku-ink) 10%, transparent)',
      }}
    >
      {children}
    </div>
  )
}

function timeAgo(iso: string | null): string {
  if (!iso) return 'never'
  const then = Date.parse(iso)
  if (Number.isNaN(then)) return 'never'
  const mins = Math.max(0, Math.round((Date.now() - then) / 60000))
  if (mins < 1) return 'just now'
  if (mins < 60) return `${mins}m ago`
  const hrs = Math.round(mins / 60)
  if (hrs < 24) return `${hrs}h ago`
  return `${Math.round(hrs / 24)}d ago`
}

function AutoSyncCard() {
  const settings = useKyoku((s) => s.settings)
  const syncState = useKyoku((s) => s.syncState)
  const resyncAll = useKyoku((s) => s.resyncAll)
  const refresh = useKyoku((s) => s.refresh)
  const [lastSync, setLastSync] = useState<string | null>(() => {
    try {
      return localStorage.getItem('kyoku:last-sync')
    } catch {
      return null
    }
  })
  const timer = useRef<number | null>(null)

  // Persist last-sync whenever a run finishes.
  useEffect(() => {
    if (!syncState.running && syncState.done > 0) {
      const now = new Date().toISOString()
      setLastSync(now)
      try {
        localStorage.setItem('kyoku:last-sync', now)
      } catch {
        /* ignore */
      }
      void refresh()
    }
  }, [syncState.running, syncState.done, refresh])

  // Periodic timer: enabled + interval from Settings.
  useEffect(() => {
    if (timer.current) {
      window.clearInterval(timer.current)
      timer.current = null
    }
    if (!settings?.autoSyncEnabled) return
    const mins = Math.max(5, settings.autoSyncIntervalMinutes || 30)
    timer.current = window.setInterval(
      () => {
        void resyncAll()
      },
      mins * 60 * 1000,
    )
    return () => {
      if (timer.current) window.clearInterval(timer.current)
    }
  }, [settings?.autoSyncEnabled, settings?.autoSyncIntervalMinutes, resyncAll])

  const pct =
    syncState.total > 0 ? Math.round((syncState.done / syncState.total) * 100) : 0

  return (
    <Card>
      <div className="flex items-center justify-between gap-4">
        <div className="flex items-center gap-3">
          <span
            className="grid h-11 w-11 place-items-center rounded-2xl"
            style={{ background: 'var(--kyoku-accent-soft)' }}
          >
            {syncState.running ? (
              <Loader2 size={20} className="animate-spin" style={{ color: 'var(--kyoku-accent)' }} />
            ) : (
              <RefreshCw size={20} style={{ color: 'var(--kyoku-accent)' }} strokeWidth={1.8} />
            )}
          </span>
          <div>
            <p style={{ ...displayStyle(700), fontSize: 17 }}>Auto-sync</p>
            <p className="text-xs" style={{ color: 'var(--kyoku-muted)' }}>
              {settings?.autoSyncEnabled
                ? `every ${settings.autoSyncIntervalMinutes} min · last: ${timeAgo(lastSync)}`
                : 'off — enable in Settings'}
              {syncState.lastMessage ? ` · ${syncState.lastMessage}` : ''}
            </p>
          </div>
        </div>
        <button
          onClick={() => void resyncAll()}
          disabled={syncState.running}
          className="flex shrink-0 items-center gap-1.5 rounded-full px-5 py-2.5 text-sm font-semibold text-white transition-transform duration-150 hover:scale-[1.02] active:scale-[0.98] disabled:opacity-50"
          style={{ background: 'var(--kyoku-accent)', transitionDuration: `${MOTION.duration}s` }}
        >
          <RefreshCw size={14} strokeWidth={2} className={syncState.running ? 'animate-spin' : ''} />
          {syncState.running ? `Syncing ${syncState.done}/${syncState.total}` : 'Sync now'}
        </button>
      </div>
      {syncState.running && syncState.total > 0 && (
        <div
          className="mt-3 h-1 overflow-hidden rounded-full"
          style={{ background: 'color-mix(in srgb, var(--kyoku-ink) 10%, transparent)' }}
        >
          <div
            className="h-full rounded-full transition-all duration-300"
            style={{ width: `${pct}%`, background: 'var(--kyoku-accent)' }}
          />
        </div>
      )}
    </Card>
  )
}

function QueueHeader() {
  const queue = useKyoku((s) => s.queue)
  const startDownloads = useKyoku((s) => s.startDownloads)
  const cancelDownloads = useKyoku((s) => s.cancelDownloads)
  const [busy, setBusy] = useState(false)

  const running = queue?.running ?? false
  const pending = queue?.pending ?? 0

  async function toggle() {
    if (busy) return
    setBusy(true)
    try {
      if (running) {
        await cancelDownloads()
      } else {
        await startDownloads()
      }
    } finally {
      setBusy(false)
    }
  }

  return (
    <Card>
      <div className="flex items-center justify-between gap-4">
        <div className="flex items-center gap-3">
          <span
            className="grid h-11 w-11 place-items-center rounded-2xl"
            style={{ background: 'var(--kyoku-accent-soft)' }}
          >
            {running ? (
              <Loader2 size={20} className="animate-spin" style={{ color: 'var(--kyoku-accent)' }} />
            ) : (
              <ArrowDownToLine size={20} style={{ color: 'var(--kyoku-accent)' }} strokeWidth={1.8} />
            )}
          </span>
          <div>
            <p style={{ ...displayStyle(700), fontSize: 17 }}>
              {running ? 'Downloading…' : pending > 0 ? 'Ready to download' : 'Queue empty'}
            </p>
            <p className="text-xs" style={{ color: 'var(--kyoku-muted)' }}>
              {pending} pending · {queue?.done ?? 0} done · {queue?.failed ?? 0} failed
              {running && queue?.current
                ? ` · ${queue.current.artists.join(', ')} — ${queue.current.title}`
                : ''}
            </p>
          </div>
        </div>
        <button
          onClick={() => void toggle()}
          disabled={busy || (!running && pending === 0)}
          className="flex shrink-0 items-center gap-1.5 rounded-full px-5 py-2.5 text-sm font-semibold text-white transition-transform duration-150 hover:scale-[1.02] active:scale-[0.98] disabled:opacity-50"
          style={{ background: 'var(--kyoku-accent)', transitionDuration: `${MOTION.duration}s` }}
        >
          {running ? <Square size={14} strokeWidth={2} /> : <Play size={14} strokeWidth={2} />}
          {running ? 'Stop' : `Download${pending > 0 ? ` (${pending})` : ''}`}
        </button>
      </div>

      {running && queue?.current && (
        <div
          className="mt-4 rounded-2xl border px-4 py-3"
          style={{ borderColor: 'color-mix(in srgb, var(--kyoku-ink) 10%, transparent)' }}
        >
          <div className="flex items-center justify-between gap-3">
            <p className="truncate text-sm font-medium">
              {queue.current.artists.join(', ')} — {queue.current.title}
            </p>
            <span
              className="shrink-0 rounded-full px-2.5 py-0.5 font-mono text-[11px]"
              style={{
                background: 'var(--kyoku-accent-soft)',
                color: 'var(--kyoku-accent)',
              }}
            >
              {queue.current.stage} · try {queue.current.attempt}/3
            </span>
          </div>
          {queue.current.logTail && (
            <p
              className="mt-2 truncate font-mono text-[11px]"
              style={{ color: 'var(--kyoku-muted)' }}
            >
              {queue.current.logTail.split('\n').pop()}
            </p>
          )}
          <div
            className="mt-3 h-1 overflow-hidden rounded-full"
            style={{ background: 'color-mix(in srgb, var(--kyoku-ink) 10%, transparent)' }}
          >
            <div
              className="h-full animate-pulse rounded-full"
              style={{ width: '38%', background: 'var(--kyoku-accent)' }}
            />
          </div>
        </div>
      )}
    </Card>
  )
}

function NeedsAttention() {
  const retryFailed = useKyoku((s) => s.retryFailed)
  const overview = useKyoku((s) => s.overview)
  const [busy, setBusy] = useState(false)
  const [message, setMessage] = useState<string | null>(null)

  // Failed count is global; per-playlist detail lives in playlist view (Phase 4).
  const queue = useKyoku((s) => s.queue)
  const failed = queue?.failed ?? 0
  if (failed === 0) return null

  async function retryAll() {
    if (busy) return
    setBusy(true)
    setMessage(null)
    try {
      const reset = await retryFailed()
      setMessage(`${reset} track${reset === 1 ? '' : 's'} re-queued. Press Download to run them.`)
    } catch (err) {
      setMessage(err instanceof Error ? err.message : String(err))
    } finally {
      setBusy(false)
    }
  }

  return (
    <Card>
      <div className="flex items-center justify-between gap-4">
        <div className="flex items-center gap-3">
          <span
            className="grid h-11 w-11 place-items-center rounded-2xl"
            style={{ background: 'var(--kyoku-accent-soft)' }}
          >
            <OctagonAlert size={20} style={{ color: 'var(--kyoku-accent)' }} strokeWidth={1.8} />
          </span>
          <div>
            <p style={{ ...displayStyle(700), fontSize: 17 }}>Needs attention</p>
            <p className="text-xs" style={{ color: 'var(--kyoku-muted)' }}>
              {failed} failed · {overview?.playlistCount ?? 0} playlists watched
            </p>
          </div>
        </div>
        <button
          onClick={() => void retryAll()}
          disabled={busy}
          className="flex shrink-0 items-center gap-1.5 rounded-full border px-4 py-2 text-[13px] font-medium transition-transform duration-150 hover:scale-[1.02] active:scale-[0.98] disabled:opacity-60"
          style={{
            borderColor: 'color-mix(in srgb, var(--kyoku-ink) 14%, transparent)',
            color: 'var(--kyoku-ink)',
          }}
        >
          <RotateCcw size={14} strokeWidth={1.8} />
          {busy ? 'Re-queueing…' : 'Retry all'}
        </button>
      </div>
      {message && (
        <p className="mt-3 flex items-center gap-1.5 text-[13px]" style={{ color: 'var(--kyoku-muted)' }}>
          <Check size={14} style={{ color: 'var(--kyoku-accent)' }} />
          {message}
        </p>
      )}
    </Card>
  )
}

function ToolsCard() {
  const [tools, setTools] = useState<ToolStatus[] | null>(null)
  const [error, setError] = useState<string | null>(null)

  useEffect(() => {
    let alive = true
    invoke<ToolStatus[]>('download_tools_status')
      .then((t) => {
        if (alive) setTools(t)
      })
      .catch((e) => {
        if (alive) setError(String(e))
      })
    return () => {
      alive = false
    }
  }, [])

  return (
    <Card>
      <div className="flex items-center gap-3">
        <span
          className="grid h-11 w-11 place-items-center rounded-2xl"
          style={{ background: 'var(--kyoku-accent-soft)' }}
        >
          <Wrench size={20} style={{ color: 'var(--kyoku-accent)' }} strokeWidth={1.8} />
        </span>
        <div>
          <p style={{ ...displayStyle(700), fontSize: 17 }}>Tools</p>
          <p className="text-xs" style={{ color: 'var(--kyoku-muted)' }}>
            spotdl · yt-dlp · ffmpeg — install via Homebrew if missing
          </p>
        </div>
      </div>
      <ul className="mt-4 flex flex-col gap-2">
        {(tools ?? []).map((t) => (
          <li
            key={t.name}
            className="flex items-center justify-between gap-3 rounded-xl border px-4 py-2.5"
            style={{ borderColor: 'color-mix(in srgb, var(--kyoku-ink) 10%, transparent)' }}
          >
            <span className="flex items-center gap-2 text-sm font-medium">
              <span
                className="inline-block h-2 w-2 rounded-full"
                style={{ background: t.available ? '#22c55e' : 'var(--kyoku-accent)' }}
              />
              {t.name}
            </span>
            <span
              className="max-w-[60%] truncate font-mono text-[11px]"
              style={{ color: 'var(--kyoku-muted)' }}
              title={t.path}
            >
              {t.available ? t.path : 'not found'}
            </span>
          </li>
        ))}
        {!tools && !error && (
          <li className="text-sm" style={{ color: 'var(--kyoku-muted)' }}>
            Checking…
          </li>
        )}
        {error && (
          <li className="text-sm" style={{ color: 'var(--kyoku-accent)' }}>
            {error}
          </li>
        )}
      </ul>
      <p className="mt-3 font-mono text-[11px] leading-relaxed" style={{ color: 'var(--kyoku-muted)' }}>
        brew install spotdl yt-dlp ffmpeg
      </p>
    </Card>
  )
}

export function SyncCenter() {
  const subscribeQueue = useKyoku((s) => s.subscribeQueue)
  const downloadError = useKyoku((s) => s.downloadError)
  const settings = useKyoku((s) => s.settings)

  useEffect(() => {
    let unsub: (() => void) | null = null
    void subscribeQueue().then((u) => {
      unsub = u
    })
    return () => {
      unsub?.()
    }
  }, [subscribeQueue])

  return (
    <div className="mx-auto w-full max-w-3xl px-6 pt-10 pb-28">
      <h1 style={{ ...displayStyle(800), fontSize: 34 }}>Sync</h1>
      <p className="mt-2 text-[15px]" style={{ color: 'var(--kyoku-muted)' }}>
        Downloads, auto-sync, and Apple Music export live here.
      </p>

      {downloadError && (
        <div
          className="mt-6 flex items-center gap-2 rounded-2xl border px-5 py-3.5 text-sm"
          style={{
            borderColor: 'color-mix(in srgb, var(--kyoku-accent) 40%, transparent)',
            color: 'var(--kyoku-accent)',
          }}
        >
          <OctagonAlert size={16} strokeWidth={1.8} />
          {downloadError}
        </div>
      )}

      <div className="mt-6 flex flex-col gap-4">
        <AutoSyncCard />
        <QueueHeader />
        <NeedsAttention />
        <ToolsCard />
      </div>

      <p
        className="mt-6 text-xs leading-relaxed"
        style={{ color: 'var(--kyoku-muted)' }}
      >
        Auto-sync re-fetches every imported Spotify playlist on a timer (public
        metadata, no login). New tracks queue for download; removed ones are
        flagged, never deleted. Apple Music export with duplicate checks is Phase 7.
        Downloads are {settings ? `${settings.format} (${settings.bitrate})` : 'FLAC (lossless)'}.
      </p>
    </div>
  )
}
