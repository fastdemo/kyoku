import { invoke } from '@tauri-apps/api/core'
import { FolderOpen, KeyRound, Loader2, Moon, Music2, Sun } from 'lucide-react'
import { open } from '@tauri-apps/plugin-dialog'
import { useState } from 'react'
import { useKyoku } from '../store'

function IconButton({
  label,
  onClick,
  children,
}: {
  label: string
  onClick: () => void
  children: React.ReactNode
}) {
  return (
    <button
      aria-label={label}
      title={label}
      onClick={onClick}
      className="grid h-9 w-9 place-items-center rounded-full border transition-transform duration-150 hover:scale-105 active:scale-95"
      style={{
        borderColor: 'color-mix(in srgb, var(--kyoku-ink) 14%, transparent)',
        background: 'var(--kyoku-raised)',
        color: 'var(--kyoku-ink)',
      }}
    >
      {children}
    </button>
  )
}

function ActionButton({
  onClick,
  disabled,
  children,
}: {
  onClick: () => void
  disabled?: boolean
  children: React.ReactNode
}) {
  return (
    <button
      onClick={onClick}
      disabled={disabled}
      className="mt-8 flex items-center gap-2 rounded-full px-8 py-3 text-[15px] font-semibold text-white transition-transform duration-150 hover:scale-[1.02] active:scale-[0.98] disabled:cursor-wait disabled:opacity-70"
      style={{ background: 'var(--kyoku-accent)' }}
    >
      {children}
    </button>
  )
}

/** Step 2b: paste Client ID once, stored in the Mac keychain. */
function ManualLogin() {
  const manualStart = useKyoku((s) => s.manualStart)
  const manualFinish = useKyoku((s) => s.manualFinish)
  const loginProgress = useKyoku((s) => s.loginProgress)
  const [pasted, setPasted] = useState('')
  const [busy, setBusy] = useState(false)
  const [note, setNote] = useState<string | null>(null)

  async function finish() {
    if (!pasted.trim() || busy) return
    setBusy(true)
    setNote(null)
    try {
      await manualFinish(pasted.trim())
    } finally {
      setBusy(false)
    }
  }

  return (
    <div
      className="mt-6 w-full max-w-md rounded-2xl border px-5 py-4 text-left"
      style={{
        background: 'var(--kyoku-raised)',
        borderColor: 'color-mix(in srgb, var(--kyoku-ink) 10%, transparent)',
      }}
    >
      <p className="text-sm font-semibold">Manual login</p>
      <p className="mt-1 text-xs leading-relaxed" style={{ color: 'var(--kyoku-muted)' }}>
        1. Open Spotify and approve. The page will fail to load — that's expected.
        <br />
        2. Copy the <span className="font-mono">127.0.0.1:8417/…</span> URL from the
        address bar.
        <br />
        3. Paste it below and finish.
      </p>
      <button
        onClick={() => void manualStart()}
        className="mt-3 w-full rounded-full border px-4 py-2 text-[13px] font-medium transition-transform duration-150 hover:scale-[1.01] active:scale-[0.99]"
        style={{
          borderColor: 'color-mix(in srgb, var(--kyoku-ink) 14%, transparent)',
          color: 'var(--kyoku-ink)',
        }}
      >
        {loginProgress === 'Opening Spotify…' ? 'Opening…' : 'Open Spotify approval page'}
      </button>
      <div className="mt-3 flex gap-2">
        <input
          value={pasted}
          onChange={(e) => {
            setPasted(e.target.value)
            setNote(null)
          }}
          onKeyDown={(e) => {
            if (e.key === 'Enter') void finish()
          }}
          placeholder="http://127.0.0.1:8417/callback?code=…&state=…"
          spellCheck={false}
          autoComplete="off"
          className="min-w-0 flex-1 rounded-full border bg-transparent px-4 py-2 font-mono text-[12px] outline-none placeholder:text-[color:var(--kyoku-muted)]"
          style={{
            borderColor: 'color-mix(in srgb, var(--kyoku-ink) 14%, transparent)',
            color: 'var(--kyoku-ink)',
          }}
        />
        <button
          onClick={() => void finish()}
          disabled={busy || !pasted.trim()}
          className="flex shrink-0 items-center gap-1.5 rounded-full px-4 py-2 text-[13px] font-semibold text-white transition-transform duration-150 hover:scale-[1.02] active:scale-[0.98] disabled:opacity-60"
          style={{ background: 'var(--kyoku-accent)' }}
        >
          {busy && <Loader2 size={14} className="animate-spin" />}
          {busy ? 'Finishing…' : 'Finish'}
        </button>
      </div>
      {note && (
        <p className="mt-2 text-[12px]" style={{ color: 'var(--kyoku-muted)' }}>
          {note}
        </p>
      )}
    </div>
  )
}

function ClientIdStep() {
  const refresh = useKyoku((s) => s.refresh)
  const [clientId, setClientId] = useState('')
  const [saving, setSaving] = useState(false)
  const [problem, setProblem] = useState<string | null>(null)

  async function save() {
    if (!clientId.trim() || saving) return
    setSaving(true)
    setProblem(null)
    try {
      const ok = await invoke<boolean>('set_spotify_client_id', { clientId: clientId.trim() })
      if (!ok) {
        setProblem('Save reported failure. Try again.')
        return
      }
      await refresh()
      // Confirm the gate flipped before moving on — no silent advances.
      const state = useKyoku.getState()
      if (state.clientIdSet !== true) {
        const detail = state.error ? ` Error: ${state.error}` : ''
        const hint = state.clientIdHint ? ` Hint: ${state.clientIdHint}` : ' (hint: none)'
        setProblem(`Saved, but Kyoku cannot see it yet.${hint}${detail}`)
      }
    } catch (err) {
      setProblem(String(err))
    } finally {
      setSaving(false)
    }
  }

  return (
    <div className="mx-auto flex min-h-[70vh] w-full max-w-xl flex-col items-center justify-center px-6 text-center">
      <div
        className="mb-6 grid h-16 w-16 place-items-center rounded-3xl"
        style={{ background: 'var(--kyoku-accent)' }}
      >
        <KeyRound size={28} color="#fff" strokeWidth={1.8} />
      </div>
      <h1
        style={{
          fontFamily: '"Bricolage Grotesque", sans-serif',
          fontWeight: 800,
          fontSize: 40,
          letterSpacing: '-0.03em',
          lineHeight: 1.05,
        }}
      >
        Your Spotify
        <br />
        Client ID
      </h1>
      <p className="mt-4 max-w-md text-[15px]" style={{ color: 'var(--kyoku-muted)' }}>
        Paste the Client ID from your Spotify Developer dashboard app. It's
        stored with your other settings on this Mac — never in the repo.
        One-time setup.
      </p>
      <div className="mt-8 flex w-full max-w-md gap-2">
        <input
          value={clientId}
          onChange={(e) => {
            setClientId(e.target.value)
            setProblem(null)
          }}
          onKeyDown={(e) => {
            if (e.key === 'Enter') void save()
          }}
          placeholder="e.g. a1b2c3d4…"
          spellCheck={false}
          autoComplete="off"
          className="min-w-0 flex-1 rounded-full border bg-transparent px-5 py-3 font-mono text-sm outline-none placeholder:text-[color:var(--kyoku-muted)]"
          style={{
            borderColor: 'color-mix(in srgb, var(--kyoku-ink) 14%, transparent)',
            color: 'var(--kyoku-ink)',
            background: 'var(--kyoku-raised)',
          }}
        />
        <button
          onClick={() => void save()}
          disabled={saving || !clientId.trim()}
          className="flex shrink-0 items-center gap-1.5 rounded-full px-6 py-3 text-[15px] font-semibold text-white transition-transform duration-150 hover:scale-[1.02] active:scale-[0.98] disabled:opacity-60"
          style={{ background: 'var(--kyoku-accent)' }}
        >
          {saving && <Loader2 size={16} className="animate-spin" />}
          {saving ? 'Saving…' : 'Save'}
        </button>
      </div>
      {problem && (
        <p className="mt-4 max-w-md text-sm" style={{ color: 'var(--kyoku-accent)' }}>
          {problem}
        </p>
      )}
      <p className="mt-6 text-xs" style={{ color: 'var(--kyoku-muted)' }}>
        Step 2 of 3 — folder ✓ · Client ID · Step 3 connects Spotify
      </p>
    </div>
  )
}

export function Onboarding() {
  const chooseRoot = useKyoku((s) => s.chooseRoot)
  const connectSpotify = useKyoku((s) => s.connectSpotify)
  const settings = useKyoku((s) => s.settings)
  const spotify = useKyoku((s) => s.spotify)
  const clientIdSet = useKyoku((s) => s.clientIdSet)
  const loginProgress = useKyoku((s) => s.loginProgress)
  const error = useKyoku((s) => s.error)
  const [busy, setBusy] = useState(false)

  async function pick() {
    const dir = await open({ directory: true, multiple: false, title: 'Choose Kyoku folder' })
    if (typeof dir === 'string' && dir.length > 0) {
      await chooseRoot(dir)
    }
  }

  async function connect() {
    if (busy) return
    setBusy(true)
    try {
      await connectSpotify()
    } finally {
      setBusy(false)
    }
  }

  // Step 1: pick the library folder.
  if (!settings?.libraryRoot) {
    return (
      <div className="mx-auto flex min-h-[70vh] w-full max-w-xl flex-col items-center justify-center px-6 text-center">
        <div
          className="mb-6 grid h-16 w-16 place-items-center rounded-3xl"
          style={{ background: 'var(--kyoku-accent)' }}
        >
          <FolderOpen size={28} color="#fff" strokeWidth={1.8} />
        </div>
        <h1
          style={{
            fontFamily: '"Bricolage Grotesque", sans-serif',
            fontWeight: 800,
            fontSize: 40,
            letterSpacing: '-0.03em',
            lineHeight: 1.05,
          }}
        >
          Where should
          <br />
          Kyoku live?
        </h1>
        <p className="mt-4 max-w-md text-[15px]" style={{ color: 'var(--kyoku-muted)' }}>
          Pick a folder on your Mac. Every Spotify playlist you add becomes one
          folder inside it — FLAC by default, yours forever.
        </p>
        <ActionButton onClick={pick}>
          Choose folder
        </ActionButton>
        {error && (
          <p className="mt-4 text-sm" style={{ color: 'var(--kyoku-accent)' }}>
            {error}
          </p>
        )}
        <p className="mt-6 text-xs" style={{ color: 'var(--kyoku-muted)' }}>
          Step 1 of 3 — folder · Step 2 Client ID · Step 3 connects Spotify
        </p>
      </div>
    )
  }

  // Step 2: Client ID (keychain). Shown until one is saved.
  if (!clientIdSet) {
    return <ClientIdStep />
  }

  // Step 3: OAuth connect.
  return (
    <div className="mx-auto flex min-h-[70vh] w-full max-w-xl flex-col items-center justify-center px-6 text-center">
      <div
        className="mb-6 grid h-16 w-16 place-items-center rounded-3xl"
        style={{ background: 'var(--kyoku-accent)' }}
      >
        <Music2 size={28} color="#fff" strokeWidth={1.8} />
      </div>
      <h1
        style={{
          fontFamily: '"Bricolage Grotesque", sans-serif',
          fontWeight: 800,
          fontSize: 40,
          letterSpacing: '-0.03em',
          lineHeight: 1.05,
        }}
      >
        Connect
        <br />
        Spotify
      </h1>
      <p className="mt-4 max-w-md text-[15px]" style={{ color: 'var(--kyoku-muted)' }}>
        Kyoku reads your playlist metadata through your own Spotify app.
        Your browser opens once — approve, and you're done. The refresh token
        lives in your Mac keychain, never in the repo.
      </p>
      <ActionButton onClick={connect} disabled={busy}>
        {busy && <Loader2 size={16} className="animate-spin" />}
        {busy ? (loginProgress ?? 'Waiting for browser…') : 'Connect Spotify'}
      </ActionButton>
      {error && (
        <p className="mt-4 max-w-md text-sm" style={{ color: 'var(--kyoku-accent)' }}>
          {error}
        </p>
      )}
      <ManualLogin />
      <p className="mt-6 text-xs" style={{ color: 'var(--kyoku-muted)' }}>
        Step 3 of 3 — folder ✓ · Client ID ✓
        {spotify?.connected && spotify.displayName ? ` · Hi, ${spotify.displayName}` : ''}
      </p>
    </div>
  )
}

export function ThemeToggle() {
  const theme = useKyoku((s) => s.theme)
  const toggleTheme = useKyoku((s) => s.toggleTheme)
  return (
    <IconButton label={theme === 'dark' ? 'Switch to light mode' : 'Switch to dark mode'} onClick={toggleTheme}>
      {theme === 'dark' ? <Sun size={17} strokeWidth={1.8} /> : <Moon size={17} strokeWidth={1.8} />}
    </IconButton>
  )
}
