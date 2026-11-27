import { invoke } from '@tauri-apps/api/core'
import { Check, Loader2, LogOut, Music2 } from 'lucide-react'
import { useState } from 'react'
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
  const spotify = useKyoku((s) => s.spotify)
  const connectSpotify = useKyoku((s) => s.connectSpotify)
  const disconnectSpotify = useKyoku((s) => s.disconnectSpotify)
  const error = useKyoku((s) => s.error)
  const [busy, setBusy] = useState(false)

  async function connect() {
    setBusy(true)
    try {
      await connectSpotify()
    } finally {
      setBusy(false)
    }
  }

  async function disconnect() {
    setBusy(true)
    try {
      await disconnectSpotify()
    } finally {
      setBusy(false)
    }
  }

  return (
    <div className="mx-auto w-full max-w-3xl px-6 pt-10 pb-28">
      <h1 style={{ ...displayStyle(800), fontSize: 34 }}>Settings</h1>
      <p className="mt-2 text-[15px]" style={{ color: 'var(--kyoku-muted)' }}>
        Powerful when you want it, quiet when you don't.
      </p>

      <div
        className="mt-8 flex items-center justify-between gap-4 rounded-2xl border px-5 py-4"
        style={{
          background: 'var(--kyoku-raised)',
          borderColor: spotify?.connected
            ? 'color-mix(in srgb, var(--kyoku-accent) 40%, transparent)'
            : 'color-mix(in srgb, var(--kyoku-ink) 10%, transparent)',
        }}
      >
        <div className="flex items-center gap-3">
          <span
            className="grid h-10 w-10 place-items-center rounded-xl"
            style={{
              background: spotify?.connected
                ? 'var(--kyoku-accent)'
                : 'var(--kyoku-accent-soft)',
            }}
          >
            <Music2
              size={18}
              color={spotify?.connected ? '#fff' : 'var(--kyoku-accent)'}
              strokeWidth={1.8}
            />
          </span>
          <div>
            <p className="text-sm font-semibold">
              {spotify?.connected
                ? spotify.displayName
                  ? `Spotify · ${spotify.displayName}`
                  : 'Spotify connected'
                : 'Spotify not connected'}
            </p>
            <p className="text-xs" style={{ color: 'var(--kyoku-muted)' }}>
              {spotify?.connected
                ? 'Refresh token stored in your Mac keychain'
                : 'Required for playlist import and auto-sync'}
            </p>
          </div>
        </div>
        {spotify?.connected ? (
          <button
            onClick={() => void disconnect()}
            disabled={busy}
            className="flex items-center gap-1.5 rounded-full border px-4 py-2 text-[13px] font-medium transition-transform duration-150 hover:scale-[1.02] active:scale-[0.98] disabled:opacity-60"
            style={{
              borderColor: 'color-mix(in srgb, var(--kyoku-ink) 14%, transparent)',
              color: 'var(--kyoku-ink)',
            }}
          >
            <LogOut size={14} strokeWidth={1.8} />
            Disconnect
          </button>
        ) : (
          <button
            onClick={() => void connect()}
            disabled={busy}
            className="flex items-center gap-1.5 rounded-full px-4 py-2 text-[13px] font-semibold text-white transition-transform duration-150 hover:scale-[1.02] active:scale-[0.98] disabled:opacity-70"
            style={{ background: 'var(--kyoku-accent)' }}
          >
            {busy && <Loader2 size={14} className="animate-spin" />}
            {busy ? 'Waiting…' : 'Connect'}
          </button>
        )}
      </div>
      {error && (
        <p className="mt-3 text-[13px]" style={{ color: 'var(--kyoku-accent)' }}>
          {error}
        </p>
      )}

      <ClientIdCard />

      <div className="mt-6 flex flex-col gap-3">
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

function ClientIdCard() {
  const refresh = useKyoku((s) => s.refresh)
  const clientIdSet = useKyoku((s) => s.clientIdSet)
  const clientIdHint = useKyoku((s) => s.clientIdHint)
  const [clientId, setClientId] = useState('')
  const [saved, setSaved] = useState(false)
  const [saving, setSaving] = useState(false)
  const [problem, setProblem] = useState<string | null>(null)

  async function save() {
    if (!clientId.trim() || saving) return
    setSaving(true)
    setProblem(null)
    setSaved(false)
    try {
      const ok = await invoke<boolean>('set_spotify_client_id', { clientId: clientId.trim() })
      if (!ok) {
        setProblem('Save reported failure. Try again.')
        return
      }
      await refresh()
      // Re-read the store AFTER refresh and confirm the gate actually flipped.
      const state = useKyoku.getState()
      if (state.clientIdSet === true) {
        setSaved(true)
        setClientId('')
      } else {
        setProblem(
          'Saved, but Kyoku cannot see it yet (hint: none). Quit and reopen Kyoku, then check Settings.',
        )
      }
    } catch (err) {
      setProblem(String(err))
    } finally {
      setSaving(false)
    }
  }

  return (
    <div
      className="mt-6 rounded-2xl border px-5 py-4"
      style={{
        background: 'var(--kyoku-raised)',
        borderColor: 'color-mix(in srgb, var(--kyoku-ink) 10%, transparent)',
      }}
    >
      <div className="flex items-baseline justify-between gap-3">
        <p className="text-sm font-semibold">Spotify Client ID</p>
        {clientIdSet === true && (
          <p className="font-mono text-[11px]" style={{ color: 'var(--kyoku-muted)' }}>
            active {clientIdHint || '(saved)'}
          </p>
        )}
        {clientIdSet === false && (
          <p className="text-[11px]" style={{ color: 'var(--kyoku-accent)' }}>
            not saved yet
          </p>
        )}
      </div>
      <p className="mt-1 text-xs" style={{ color: 'var(--kyoku-muted)' }}>
        From your Spotify Developer dashboard app. Stored with your other
        settings on this Mac — never in the repo. One-time setup.
      </p>
      <div className="mt-3 flex gap-2">
        <input
          value={clientId}
          onChange={(e) => {
            setClientId(e.target.value)
            setSaved(false)
            setProblem(null)
          }}
          onKeyDown={(e) => {
            if (e.key === 'Enter') void save()
          }}
          placeholder="e.g. a1b2c3d4…"
          spellCheck={false}
          autoComplete="off"
          className="min-w-0 flex-1 rounded-full border bg-transparent px-4 py-2 font-mono text-[13px] outline-none placeholder:text-[color:var(--kyoku-muted)]"
          style={{
            borderColor: 'color-mix(in srgb, var(--kyoku-ink) 14%, transparent)',
            color: 'var(--kyoku-ink)',
          }}
        />
        <button
          onClick={() => void save()}
          disabled={saving || !clientId.trim()}
          className="flex shrink-0 items-center gap-1.5 rounded-full px-4 py-2 text-[13px] font-semibold text-white transition-transform duration-150 hover:scale-[1.02] active:scale-[0.98] disabled:opacity-60"
          style={{ background: 'var(--kyoku-accent)' }}
        >
          {saving ? (
            <Loader2 size={14} className="animate-spin" />
          ) : saved ? (
            <Check size={14} strokeWidth={2.2} />
          ) : null}
          {saving ? 'Saving…' : saved ? 'Saved' : 'Save'}
        </button>
      </div>
      {problem && (
        <p className="mt-2 text-[13px]" style={{ color: 'var(--kyoku-accent)' }}>
          {problem}
        </p>
      )}
    </div>
  )
}
