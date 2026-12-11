import { useEffect } from 'react'
import { Library } from './components/Library'
import { Onboarding, ThemeToggle } from './components/Onboarding'
import { PillNav } from './components/PillNav'
import { PlayerBar } from './components/PlayerBar'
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

  // Onboarding until a library folder is picked. No login anywhere.
  const needsOnboarding = !overview?.root

  return (
    <div className="flex h-full flex-col">
      <PillNav active={tab} onChange={setTab} trailing={<ThemeToggle />} />
      <main className="flex-1 overflow-y-auto [scrollbar-gutter:stable]">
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
      {!needsOnboarding && <PlayerBar />}
    </div>
  )
}
