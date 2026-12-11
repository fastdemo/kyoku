import { Check, ChevronLeft, Disc3, FolderInput, Link2, ListMusic, Loader2, Play, Trash2, X } from 'lucide-react'
import { useState } from 'react'
import { useKyoku, type ImportResult, type PlaylistDetail, type PreviewResult, type TrackItem } from '../store'
import { usePlayer, type PlayableTrack } from '../player'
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

function DeleteButton({
  playlistId,
  playlistName,
  onDeleted,
  compact,
}: {
  playlistId: string
  playlistName: string
  onDeleted: () => void
  compact?: boolean
}) {
  const deletePlaylist = useKyoku((s) => s.deletePlaylist)
  const [confirming, setConfirming] = useState(false)
  const [withFiles, setWithFiles] = useState(true)
  const [busy, setBusy] = useState(false)
  const [problem, setProblem] = useState<string | null>(null)

  async function run() {
    if (busy) return
    setBusy(true)
    setProblem(null)
    try {
      await deletePlaylist(playlistId, withFiles)
      onDeleted()
    } catch (err) {
      setProblem(err instanceof Error ? err.message : String(err))
    } finally {
      setBusy(false)
      setConfirming(false)
    }
  }

  if (!confirming) {
    return (
      <button
        onClick={(e) => {
          e.stopPropagation()
          setConfirming(true)
        }}
        aria-label={`Delete ${playlistName}`}
        title={`Delete ${playlistName}`}
        className={`grid place-items-center rounded-full border transition-all duration-150 hover:scale-105 active:scale-95 ${
          compact ? 'h-7 w-7' : 'h-8 w-8'
        }`}
        style={{
          borderColor: 'color-mix(in srgb, var(--kyoku-ink) 14%, transparent)',
          background: 'var(--kyoku-raised)',
          color: 'var(--kyoku-muted)',
        }}
      >
        <Trash2 size={compact ? 13 : 14} strokeWidth={1.8} />
      </button>
    )
  }

  return (
    <span
      onClick={(e) => e.stopPropagation()}
      className="flex items-center gap-1.5 rounded-full border px-2 py-1 text-[11px]"
      style={{
        borderColor: 'color-mix(in srgb, var(--kyoku-accent) 40%, transparent)',
        background: 'var(--kyoku-raised)',
        color: 'var(--kyoku-ink)',
      }}
    >
      <label className="flex cursor-pointer items-center gap-1" title="Also delete downloaded files">
        <input
          type="checkbox"
          checked={withFiles}
          onChange={(e) => setWithFiles(e.target.checked)}
          className="h-3 w-3 accent-[#ff375f]"
        />
        files
      </label>
      <button
        onClick={() => void run()}
        disabled={busy}
        className="rounded-full px-2 py-0.5 font-semibold text-white disabled:opacity-60"
        style={{ background: 'var(--kyoku-accent)' }}
      >
        {busy ? '…' : 'Delete'}
      </button>
      <button
        onClick={() => setConfirming(false)}
        aria-label="Cancel delete"
        className="grid h-5 w-5 place-items-center rounded-full transition-opacity hover:opacity-70"
        style={{ color: 'var(--kyoku-muted)' }}
      >
        <X size={12} strokeWidth={2} />
      </button>
      {problem && (
        <span className="max-w-[140px] truncate" style={{ color: 'var(--kyoku-accent)' }} title={problem}>
          {problem}
        </span>
      )}
    </span>
  )
}

function TrackList({ detail, onBack }: { detail: PlaylistDetail; onBack: () => void }) {
  const active = detail.tracks.filter((t) => !t.removedUpstream)
  const removed = detail.tracks.filter((t) => t.removedUpstream)
  const playingId = usePlayer((s) => s.current?.id)
  const isPlaying = usePlayer((s) => s.playing)

  // One queue per playlist view: click any row to play, prev/next walk it.
  const queue: PlayableTrack[] = active
    .filter((t) => t.jobStatus === 'done')
    .map((t) => ({
      id: t.id,
      playlistId: detail.id,
      title: t.title,
      artists: t.artists,
      album: t.album,
      durationMs: t.durationMs,
      coverUrl: detail.coverPath,
    }))

  function playTrack(t: TrackItem) {
    if (t.jobStatus !== 'done') return
    const track: PlayableTrack = {
      id: t.id,
      playlistId: detail.id,
      title: t.title,
      artists: t.artists,
      album: t.album,
      durationMs: t.durationMs,
      coverUrl: detail.coverPath,
    }
    usePlayer.getState().playTrack(track, queue)
  }

  function playAll() {
    if (queue.length === 0) return
    usePlayer.getState().playQueue(queue, 0)
  }

  return (
    <div>
      <div className="flex items-center justify-between gap-3">
        <button
          onClick={onBack}
          className="flex items-center gap-1 text-sm transition-opacity hover:opacity-70"
          style={{ color: 'var(--kyoku-muted)' }}
        >
          <ChevronLeft size={16} strokeWidth={1.8} />
          Library
        </button>
        <DeleteButton
          playlistId={detail.id}
          playlistName={detail.name}
          onDeleted={onBack}
        />
      </div>
      <div className="mt-2 flex items-end justify-between gap-4">
        <div className="min-w-0">
          <h1 style={{ ...displayStyle(800), fontSize: 34 }}>
            {detail.name}
          </h1>
          <p className="mt-2 text-[15px]" style={{ color: 'var(--kyoku-muted)' }}>
            {detail.dirName}/ · {active.length} tracks
            {removed.length > 0 ? ` · ${removed.length} removed from Spotify (kept locally)` : ''}
          </p>
        </div>
        {queue.length > 0 && (
          <button
            onClick={playAll}
            className="flex shrink-0 items-center gap-1.5 rounded-full px-5 py-2.5 text-sm font-semibold text-white transition-transform duration-150 hover:scale-[1.02] active:scale-[0.98]"
            style={{ background: 'var(--kyoku-accent)', transitionDuration: `${MOTION.duration}s` }}
          >
            <Play size={14} strokeWidth={2} fill="currentColor" />
            Play
          </button>
        )}
      </div>
      <ul className="mt-6 flex flex-col gap-1">
        {active.map((t, i) => {
          const isCurrent = playingId === t.id
          const playable = t.jobStatus === 'done'
          return (
            <li
              key={t.id}
              onClick={() => playTrack(t)}
              onDoubleClick={() => playTrack(t)}
              title={playable ? `Play ${t.title}` : 'Not downloaded yet — press Download in Sync'}
              className="group flex items-center gap-4 rounded-xl px-3 py-2 transition-colors duration-150 hover:bg-[color-mix(in_srgb,var(--kyoku-ink)_5%,transparent)]"
              style={{
                cursor: playable ? 'pointer' : 'default',
                background: isCurrent ? 'var(--kyoku-accent-soft)' : undefined,
              }}
            >
              <span
                className="grid w-6 shrink-0 place-items-center text-right font-mono text-xs"
                style={{ color: isCurrent ? 'var(--kyoku-accent)' : 'var(--kyoku-muted)' }}
              >
                {isCurrent ? (
                  <span
                    className="flex items-end gap-[2px]"
                    aria-label={isPlaying ? 'Now playing' : 'Current track'}
                  >
                    {[0, 1, 2].map((b) => (
                      <span
                        key={b}
                        className={isPlaying ? 'kyoku-eq' : ''}
                        style={{
                          width: 2,
                          height: isPlaying ? undefined : 3,
                          minHeight: 3,
                          maxHeight: 12,
                          background: 'var(--kyoku-accent)',
                          borderRadius: 1,
                          animationDelay: `${b * 0.22}s`,
                        }}
                      />
                    ))}
                  </span>
                ) : (
                  t.trackNumber ?? i + 1
                )}
              </span>
              <div className="min-w-0 flex-1">
                <p
                  className="truncate text-sm"
                  style={{
                    fontWeight: isCurrent ? 600 : 500,
                    color: isCurrent ? 'var(--kyoku-accent)' : 'var(--kyoku-ink)',
                  }}
                >
                  {t.title}
                </p>
                <p className="truncate text-xs" style={{ color: 'var(--kyoku-muted)' }}>
                  {t.artists.join(', ')}
                  {t.album ? ` · ${t.album}` : ''}
                </p>
              </div>
              {playable ? (
                <Play
                  size={13}
                  strokeWidth={2}
                  className="shrink-0 opacity-0 transition-opacity duration-150 group-hover:opacity-100"
                  style={{ color: 'var(--kyoku-muted)' }}
                />
              ) : (
                <span
                  className="shrink-0 rounded-full px-2 py-0.5 font-mono text-[10px]"
                  style={{ color: 'var(--kyoku-muted)' }}
                >
                  {t.jobStatus}
                </span>
              )}
              <span className="font-mono text-xs" style={{ color: 'var(--kyoku-muted)' }}>
                {formatDuration(t.durationMs)}
              </span>
            </li>
          )
        })}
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
                  className="group/cover relative grid aspect-square place-items-center overflow-hidden rounded-xl"
                  style={{ background: 'var(--kyoku-accent-soft)' }}
                >
                  <span
                    className="absolute top-2 right-2 z-10 opacity-0 transition-opacity duration-150 group-hover/cover:opacity-100"
                    onClick={(e) => e.stopPropagation()}
                  >
                    <DeleteButton
                      playlistId={p.id}
                      playlistName={p.name}
                      onDeleted={() => {}}
                      compact
                    />
                  </span>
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
