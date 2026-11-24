import { invoke } from '@tauri-apps/api/core'
import { create } from 'zustand'

export interface PlaylistSummary {
  id: string
  spotifyId: string | null
  name: string
  dirName: string
  trackCount: number
  downloadedCount: number
  coverPath: string | null
}

export interface LibraryOverview {
  root: string | null
  playlistCount: number
  trackCount: number
  downloadedCount: number
  playlists: PlaylistSummary[]
}

export interface AppSettings {
  libraryRoot: string | null
  format: string
  bitrate: string
  autoSyncEnabled: boolean
  autoSyncIntervalMinutes: number
  appleMusicPlaylistPrefix: string
}

type Tab = 'library' | 'sync' | 'settings'

interface KyokuState {
  booted: boolean
  theme: 'light' | 'dark'
  tab: Tab
  overview: LibraryOverview | null
  settings: AppSettings | null
  error: string | null
  boot: () => Promise<void>
  setTab: (tab: Tab) => void
  toggleTheme: () => void
  refresh: () => Promise<void>
  chooseRoot: (path: string) => Promise<void>
}

async function loadAll(): Promise<{
  overview: LibraryOverview
  settings: AppSettings
}> {
  const [overview, settings] = await Promise.all([
    invoke<LibraryOverview>('get_library_overview'),
    invoke<AppSettings>('get_settings'),
  ])
  return { overview, settings }
}

export const useKyoku = create<KyokuState>()((set, get) => ({
  booted: false,
  theme:
    typeof window !== 'undefined' &&
    window.matchMedia?.('(prefers-color-scheme: dark)').matches
      ? 'dark'
      : 'light',
  tab: 'library',
  overview: null,
  settings: null,
  error: null,

  boot: async () => {
    try {
      const { overview, settings } = await loadAll()
      set({ overview, settings, booted: true, error: null })
    } catch (err) {
      set({ booted: true, error: String(err) })
    }
  },

  setTab: (tab) => set({ tab }),

  toggleTheme: () => {
    const next = get().theme === 'dark' ? 'light' : 'dark'
    document.documentElement.dataset.theme = next
    try {
      localStorage.setItem('kyoku:theme', next)
    } catch {
      /* private mode — theme just won't persist */
    }
    set({ theme: next })
  },

  refresh: async () => {
    try {
      const { overview, settings } = await loadAll()
      set({ overview, settings, error: null })
    } catch (err) {
      set({ error: String(err) })
    }
  },

  chooseRoot: async (path) => {
    const settings = await invoke<AppSettings>('set_library_root', { path })
    const overview = await invoke<LibraryOverview>('get_library_overview')
    set({ settings, overview, error: null })
  },
}))

export function applyStoredTheme(initial: 'light' | 'dark'): void {
  let theme = initial
  try {
    const stored = localStorage.getItem('kyoku:theme')
    if (stored === 'light' || stored === 'dark') theme = stored
  } catch {
    /* ignore */
  }
  document.documentElement.dataset.theme = theme
  useKyoku.setState({ theme })
}
