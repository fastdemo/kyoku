import { useEffect } from 'react'
import { Library } from './components/Library'
import { Onboarding, ThemeToggle } from './components/Onboarding'
import { PillNav } from './components/PillNav'
import { Settings } from './components/Settings'
import { SyncCenter } from './components/SyncCenter'
import { applyStoredTheme, useKyoku } from './store'
import { useKyoku as useKyokuState } from './store'

export default function App() {
  const booted = useKyoku((s) => s.booted)
  const boot = useKyoku((s) => s.boot)
  const tab = useKyoku((s) => s.tab)
  const setTab = useKyoku((s) => s.setTab)
  const theme = useKyokuState((s) => s.theme)
  const overview = useKyoku((s) => s.overview)
  const spotify = useKyoku((s) => s.spotify)
  const clientIdSet = useKyoku((s) => s.clientIdSet)

  useEffect(() => {
    applyStoredTheme(theme)
    void boot()
  }, [boot, theme])

  if (!booted) {
    return (
      <div className="grid h-full place-items-center">
        <div
          className="h-6 w-6 animate-spin rounded-full border-2"
          style={{
            borderColor: 'color-mix(in srgb, var(--kyoku-ink) 20%, transparent)',
            borderTopColor: 'var(--kyoku-accent)',
          }}
        />
      </div>
    )
  }

  // Onboarding until: folder picked + Client ID saved + Spotify connected.
  const needsOnboarding =
    !overview?.root || clientIdSet !== true || !spotify?.connected

  return (
    <div className="flex h-full flex-col">
      <PillNav active={tab} onChange={setTab} trailing={<ThemeToggle />} />
      <main className="flex-1 overflow-y-auto">
        {needsOnboarding ? (
          <Onboarding />
        ) : tab === 'library' ? (
          <Library />
        ) : tab === 'sync' ? (
          <SyncCenter />
        ) : (
          <Settings />
        )}
      </main>
    </div>
  )
}
