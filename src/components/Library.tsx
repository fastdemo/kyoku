import { Check, ChevronLeft, Disc3, FolderInput, Link2, ListMusic, Loader2 } from 'lucide-react'
import { useState } from 'react'
import { useKyoku, type ImportResult, type PlaylistDetail, type PreviewResult } from '../store'
import { displayStyle, MOTION } from '../theme'

function Stat({ label, value }: { label: string; value: string | number }) {
  return (
    <div className="flex flex-col items-center gap-1">
      <span style={{ ...displayStyle(800), fontSize: 26 }}>{value}</span>
      <span className="text-xs tracking-wide uppercase" style={{ color: 'var(--kyoku-muted)' }}>
        {label}
      </span>
    </div>
  )
}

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

function formatDuration(ms: number | null): string {
  if (ms == null) return '—'
  const total = Math.round(ms / 1000)
  return `${Math.floor(total / 60)}:${String(total % 60).padStart(2, '0')}`
}

function ImportBox({ onImported }: { onImported: (detail: PlaylistDetail) => void }) {
  const previewPlaylist = useKyoku((s) => s.previewPlaylist)
  const importPlaylist = useKyoku((s) => s.importPlaylist)
  const playlistDetail = useKyoku((s) => s.playlistDetail)
  const [input, setInput] = useState('')
  const [preview, setPreview] = useState<PreviewResult | null>(null)
  const [status, setStatus] = useState<'idle' | 'previewing' | 'importing' | 'done' | 'error'>('idle')
  const [message, setMessage] = useState('')
  const [lastImport, setLastImport] = useState<ImportResult | null>(null)

  async function runPreview() {
    if (!input.trim() || status === 'previewing' || status === 'importing') return
    setStatus('previewing')
    setMessage('')
    setLastImport(null)
    try {
      const result = await previewPlaylist(input.trim())
      setPreview(result)
      setStatus('idle')
    } catch (err) {
      setMessage(err instanceof Error ? err.message : String(err))
      setStatus('error')
    }
  }

  async function runImport() {
    if (!preview || status === 'importing') return
    setStatus('importing')
    setMessage('')
    try {
      const result = await importPlaylist(input.trim())
      setLastImport(result)
      setStatus('done')
      const detail = await playlistDetail(result.playlistId)
      if (detail) onImported(detail)
    } catch (err) {
      setMessage(err instanceof Error ? err.message : String(err))
      setStatus('error')
    }
  }

  const busy = status === 'previewing' || status === 'importing'

  return (
    <Card>
      <p style={{ ...displayStyle(700), fontSize: 17 }}>Add a playlist</p>
      <p className="mt-1 text-sm" style={{ color: 'var(--kyoku-muted)' }}>
        Paste a Spotify link — Kyoku shows what's inside before importing.
      </p>
      <div className="mt-4 flex gap-2">
        <div
          className="flex flex-1 items-center gap-2 rounded-full border px-4 py-2.5"
          style={{
            borderColor: 'color-mix(in srgb, var(--kyoku-ink) 14%, transparent)',
            background: 'var(--kyoku-bg)',
          }}
        >
          <Link2 size={15} strokeWidth={1.8} style={{ color: 'var(--kyoku-muted)' }} />
          <input
            value={input}
            onChange={(e) => {
              setInput(e.target.value)
              setPreview(null)
              setLastImport(null)
              if (status === 'error' || status === 'done') setStatus('idle')
            }}
            onKeyDown={(e) => {
              if (e.key === 'Enter') void runPreview()
            }}
            placeholder="open.spotify.com/playlist/…"
            spellCheck={false}
            className="w-full bg-transparent font-mono text-[13px] outline-none placeholder:text-[color:var(--kyoku-muted)]"
            style={{ color: 'var(--kyoku-ink)' }}
          />
        </div>
        <button
          onClick={() => void runPreview()}
          disabled={busy || !input.trim()}
          className="rounded-full px-5 py-2.5 text-sm font-semibold text-white transition-transform duration-150 hover:scale-[1.02] active:scale-[0.98] disabled:opacity-60"
          style={{ background: 'var(--kyoku-accent)', transitionDuration: `${MOTION.duration}s` }}
        >
          {status === 'previewing' ? <Loader2 size={16} className="animate-spin" /> : 'Preview'}
        </button>
      </div>

      {preview && status !== 'previewing' && (
        <div
          className="mt-4 flex items-center justify-between gap-4 rounded-2xl border px-4 py-3"
          style={{ borderColor: 'color-mix(in srgb, var(--kyoku-ink) 10%, transparent)' }}
        >
          <div className="flex min-w-0 items-center gap-3">
            {preview.coverUrl ? (
              <img src={preview.coverUrl} alt="" className="h-11 w-11 rounded-xl object-cover" />
            ) : (
              <span
                className="grid h-11 w-11 shrink-0 place-items-center rounded-xl"
                style={{ background: 'var(--kyoku-accent-soft)' }}
              >
                <Disc3 size={20} style={{ color: 'var(--kyoku-accent)' }} strokeWidth={1.8} />
              </span>
            )}
            <div className="min-w-0">
              <p className="truncate text-sm font-semibold">{preview.name}</p>
              <p className="text-xs" style={{ color: 'var(--kyoku-muted)' }}>
                {preview.trackCount} tracks → {preview.dirName}/
                {preview.alreadyImported && preview.existingName
                  ? ` · already imported as “${preview.existingName}”`
                  : ''}
              </p>
            </div>
          </div>
          <button
            onClick={() => void runImport()}
            disabled={busy}
            className="flex shrink-0 items-center gap-1.5 rounded-full px-4 py-2 text-[13px] font-semibold text-white transition-transform duration-150 hover:scale-[1.03] active:scale-[0.97] disabled:opacity-60"
            style={{ background: 'var(--kyoku-accent)' }}
          >
            {status === 'importing' ? (
              <Loader2 size={14} className="animate-spin" />
            ) : (
              <Check size={14} strokeWidth={2.2} />
            )}
            {status === 'importing' ? 'Importing…' : preview.alreadyImported ? 'Re-sync' : 'Import'}
          </button>
        </div>
      )}

      {status === 'done' && lastImport && (
        <p className="mt-3 text-[13px]" style={{ color: 'var(--kyoku-muted)' }}>
          Imported {lastImport.added} new
          {lastImport.reactivated > 0 ? ` · ${lastImport.reactivated} reactivated` : ''}
          {lastImport.removed > 0 ? ` · ${lastImport.removed} removed upstream` : ''} —{' '}
          {lastImport.total} total. Audio download lands in Phase 3.
        </p>
      )}
      {(status === 'error' || message) && status === 'error' && (
        <p className="mt-3 text-[13px]" style={{ color: 'var(--kyoku-accent)' }}>
          {message}
        </p>
      )}
    </Card>
  )
}

function TrackList({ detail, onBack }: { detail: PlaylistDetail; onBack: () => void }) {
  const active = detail.tracks.filter((t) => !t.removedUpstream)
  const removed = detail.tracks.filter((t) => t.removedUpstream)
  return (
    <div>
      <button
        onClick={onBack}
        className="flex items-center gap-1 text-sm transition-opacity hover:opacity-70"
        style={{ color: 'var(--kyoku-muted)' }}
      >
        <ChevronLeft size={16} strokeWidth={1.8} />
        Library
      </button>
      <h1 className="mt-2" style={{ ...displayStyle(800), fontSize: 34 }}>
        {detail.name}
      </h1>
      <p className="mt-2 text-[15px]" style={{ color: 'var(--kyoku-muted)' }}>
        {detail.dirName}/ · {active.length} tracks
        {removed.length > 0 ? ` · ${removed.length} removed from Spotify (kept locally)` : ''}
      </p>
      <ul className="mt-6 flex flex-col gap-1">
        {active.map((t, i) => (
          <li
            key={t.id}
            className="flex items-center gap-4 rounded-xl px-3 py-2 transition-colors duration-150 hover:bg-[color-mix(in_srgb,var(--kyoku-ink)_5%,transparent)]"
          >
            <span
              className="w-6 shrink-0 text-right font-mono text-xs"
              style={{ color: 'var(--kyoku-muted)' }}
            >
              {t.trackNumber ?? i + 1}
            </span>
            <div className="min-w-0 flex-1">
              <p className="truncate text-sm font-medium">{t.title}</p>
              <p className="truncate text-xs" style={{ color: 'var(--kyoku-muted)' }}>
                {t.artists.join(', ')}
                {t.album ? ` · ${t.album}` : ''}
              </p>
            </div>
            <span className="font-mono text-xs" style={{ color: 'var(--kyoku-muted)' }}>
              {formatDuration(t.durationMs)}
            </span>
          </li>
        ))}
      </ul>
      {active.length === 0 && (
        <p className="mt-6 text-sm" style={{ color: 'var(--kyoku-muted)' }}>
          Every track from this import was removed upstream. Re-sync to restore them.
        </p>
      )}
    </div>
  )
}

export function Library() {
  const overview = useKyoku((s) => s.overview)
  const playlistDetail = useKyoku((s) => s.playlistDetail)
  const [openId, setOpenId] = useState<string | null>(null)
  const [detail, setDetail] = useState<PlaylistDetail | null>(null)
  const [loadingDetail, setLoadingDetail] = useState(false)

  if (!overview) return null

  async function openPlaylist(id: string) {
    setOpenId(id)
    setLoadingDetail(true)
    try {
      setDetail(await playlistDetail(id))
    } catch {
      setDetail(null)
    } finally {
      setLoadingDetail(false)
    }
  }

  if (openId) {
    return (
      <div className="mx-auto w-full max-w-3xl px-6 pt-10 pb-28">
        {loadingDetail || !detail ? (
          <div className="grid min-h-[40vh] place-items-center">
            <Loader2 size={22} className="animate-spin" style={{ color: 'var(--kyoku-accent)' }} />
          </div>
        ) : (
          <TrackList
            detail={detail}
            onBack={() => {
              setOpenId(null)
              setDetail(null)
            }}
          />
        )}
      </div>
    )
  }

  return (
    <div className="mx-auto w-full max-w-3xl px-6 pt-10 pb-28">
      <h1 style={{ ...displayStyle(800), fontSize: 34 }}>Library</h1>
      <p className="mt-2 text-[15px]" style={{ color: 'var(--kyoku-muted)' }}>
        {overview.root ?? 'No folder selected'}
      </p>

      <div className="mt-8 flex items-center justify-center gap-12">
        <Stat label="Playlists" value={overview.playlistCount} />
        <Stat label="Tracks" value={overview.trackCount} />
        <Stat label="Downloaded" value={overview.downloadedCount} />
      </div>

      <div className="mt-8">
        <ImportBox
          onImported={(d) => {
            setDetail(d)
            setOpenId(d.id)
          }}
        />
      </div>

      {overview.playlists.length === 0 ? (
        <div
          className="mt-6 flex flex-col items-center gap-3 rounded-3xl border border-dashed px-6 py-14 text-center"
          style={{ borderColor: 'color-mix(in srgb, var(--kyoku-ink) 20%, transparent)' }}
        >
          <span
            className="grid h-12 w-12 place-items-center rounded-2xl"
            style={{ background: 'var(--kyoku-accent-soft)' }}
          >
            <ListMusic size={22} style={{ color: 'var(--kyoku-accent)' }} strokeWidth={1.8} />
          </span>
          <p style={{ ...displayStyle(700), fontSize: 19 }}>No playlists yet</p>
          <p className="max-w-sm text-sm" style={{ color: 'var(--kyoku-muted)' }}>
            Paste a Spotify playlist link above — Kyoku creates its folder and
            stores every track. Audio download lands in Phase 3.
          </p>
          <div
            className="mt-2 flex items-center gap-2 rounded-full border px-4 py-2 text-sm"
            style={{
              borderColor: 'color-mix(in srgb, var(--kyoku-ink) 14%, transparent)',
              color: 'var(--kyoku-muted)',
            }}
          >
            <FolderInput size={15} strokeWidth={1.8} />
            <span className="font-mono text-xs">open.spotify.com/playlist/…</span>
          </div>
        </div>
      ) : (
        <ul className="mt-8 grid grid-cols-2 gap-4 sm:grid-cols-3">
          {overview.playlists.map((p) => (
            <li key={p.id}>
              <button
                onClick={() => void openPlaylist(p.id)}
                className="w-full rounded-2xl border p-4 text-left transition-transform duration-150 hover:-translate-y-0.5"
                style={{
                  background: 'var(--kyoku-raised)',
                  borderColor: 'color-mix(in srgb, var(--kyoku-ink) 10%, transparent)',
                }}
              >
                <div
                  className="grid aspect-square place-items-center overflow-hidden rounded-xl"
                  style={{ background: 'var(--kyoku-accent-soft)' }}
                >
                  {p.coverPath ? (
                    <img
                      src={p.coverPath}
                      alt=""
                      className="h-full w-full object-cover"
                      loading="lazy"
                    />
                  ) : (
                    <Disc3 size={28} style={{ color: 'var(--kyoku-accent)' }} strokeWidth={1.5} />
                  )}
                </div>
                <p className="mt-3 truncate text-sm font-semibold">{p.name}</p>
                <p className="text-xs" style={{ color: 'var(--kyoku-muted)' }}>
                  {p.downloadedCount}/{p.trackCount} downloaded
                </p>
              </button>
            </li>
          ))}
        </ul>
      )}
    </div>
  )
}
