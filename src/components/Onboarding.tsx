import { FolderOpen, Moon, Sun } from 'lucide-react'
import { open } from '@tauri-apps/plugin-dialog'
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
  children,
}: {
  onClick: () => void
  children: React.ReactNode
}) {
  return (
    <button
      onClick={onClick}
      className="mt-8 rounded-full px-8 py-3 text-[15px] font-semibold text-white transition-transform duration-150 hover:scale-[1.02] active:scale-[0.98]"
      style={{ background: 'var(--kyoku-accent)' }}
    >
      {children}
    </button>
  )
}

export function Onboarding() {
  const chooseRoot = useKyoku((s) => s.chooseRoot)
  const error = useKyoku((s) => s.error)

  async function pick() {
    const dir = await open({ directory: true, multiple: false, title: 'Choose Kyoku folder' })
    if (typeof dir === 'string' && dir.length > 0) {
      await chooseRoot(dir)
    }
  }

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
        folder inside it — FLAC by default, yours forever. No account, no login.
      </p>
      <ActionButton onClick={pick}>
        Choose folder
      </ActionButton>
      {error && (
        <p className="mt-4 text-sm" style={{ color: 'var(--kyoku-accent)' }}>
          {error}
        </p>
      )}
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
