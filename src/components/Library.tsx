import { Disc3, FolderInput, ListMusic } from 'lucide-react'
import { useKyoku } from '../store'
import { displayStyle } from '../theme'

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

export function Library() {
  const overview = useKyoku((s) => s.overview)

  if (!overview) return null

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

      {overview.playlists.length === 0 ? (
        <div
          className="mt-12 flex flex-col items-center gap-3 rounded-3xl border border-dashed px-6 py-14 text-center"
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
            Paste a Spotify playlist link to download it into its own folder.
            Phase 2 wires up Spotify auth + the download engine.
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
        <ul className="mt-10 grid grid-cols-2 gap-4 sm:grid-cols-3">
          {overview.playlists.map((p) => (
            <li
              key={p.id}
              className="rounded-2xl border p-4 transition-transform duration-150 hover:-translate-y-0.5"
              style={{
                background: 'var(--kyoku-raised)',
                borderColor: 'color-mix(in srgb, var(--kyoku-ink) 10%, transparent)',
              }}
            >
              <div
                className="grid aspect-square place-items-center rounded-xl"
                style={{ background: 'var(--kyoku-accent-soft)' }}
              >
                <Disc3 size={28} style={{ color: 'var(--kyoku-accent)' }} strokeWidth={1.5} />
              </div>
              <p className="mt-3 truncate text-sm font-semibold">{p.name}</p>
              <p className="text-xs" style={{ color: 'var(--kyoku-muted)' }}>
                {p.downloadedCount}/{p.trackCount} downloaded
              </p>
            </li>
          ))}
        </ul>
      )}
    </div>
  )
}
