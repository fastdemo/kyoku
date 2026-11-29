import { useKyoku } from '../store'
import { displayStyle } from '../theme'

function Row({ label, value }: { label: string; value: string }) {
  return (
    <div
      className="flex items-center justify-between gap-4 rounded-2xl border px-5 py-3.5"
      style={{
        background: 'var(--kyoku-raised)',
        borderColor: 'color-mix(in srgb, var(--kyoku-ink) 10%, transparent)',
      }}
    >
      <span className="text-sm" style={{ color: 'var(--kyoku-muted)' }}>
        {label}
      </span>
      <span className="font-mono text-[13px]">{value}</span>
    </div>
  )
}

export function Settings() {
  const settings = useKyoku((s) => s.settings)

  return (
    <div className="mx-auto w-full max-w-3xl px-6 pt-10 pb-28">
      <h1 style={{ ...displayStyle(800), fontSize: 34 }}>Settings</h1>
      <p className="mt-2 text-[15px]" style={{ color: 'var(--kyoku-muted)' }}>
        Powerful when you want it, quiet when you don't.
      </p>

      <div className="mt-8 flex flex-col gap-3">
        <Row label="Library folder" value={settings?.libraryRoot ?? '—'} />
        <Row label="Format" value={settings ? `${settings.format} · ${settings.bitrate}` : '—'} />
        <Row
          label="Auto-sync"
          value={
            settings
              ? `${settings.autoSyncEnabled ? 'on' : 'off'} · every ${settings.autoSyncIntervalMinutes} min`
              : '—'
          }
        />
        <Row
          label="Apple Music prefix"
          value={settings?.appleMusicPlaylistPrefix ?? '—'}
        />
      </div>

      <p className="mt-6 text-xs leading-relaxed" style={{ color: 'var(--kyoku-muted)' }}>
        Full editing UI — format picker, spotdl flags, concurrency, mirrors,
        Music.app direction — lands with the settings phase. Defaults are
        already max quality (FLAC).
      </p>
    </div>
  )
}
