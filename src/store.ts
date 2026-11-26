import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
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

export interface SpotifyStatus {
  connected: boolean
  displayName: string | null
}

export interface TrackItem {
  id: string
  spotifyId: string | null
  title: string
  artists: string[]
  album: string | null
  durationMs: number | null
  trackNumber: number | null
  jobStatus: string
  removedUpstream: boolean
}

export interface PlaylistDetail {
  id: string
  spotifyId: string | null
  name: string
  dirName: string
  coverPath: string | null
  tracks: TrackItem[]
}

export interface PreviewResult {
  spotifyId: string
  name: string
  trackCount: number
  dirName: string
  alreadyImported: boolean
  existingName: string | null
  coverUrl?: string | null
}

export interface ImportResult {
  playlistId: string
  dirName: string
  added: number
  reactivated: number
  removed: number
  total: number
}

type Tab = 'library' | 'sync' | 'settings'

interface KyokuState {
  booted: boolean
  theme: 'light' | 'dark'
  tab: Tab
  overview: LibraryOverview | null
  settings: AppSettings | null
  spotify: SpotifyStatus | null
  loginProgress: string | null
  clientIdSet: boolean | null
  error: string | null
  boot: () => Promise<void>
  setTab: (tab: Tab) => void
  toggleTheme: () => void
  refresh: () => Promise<void>
  chooseRoot: (path: string) => Promise<void>
  connectSpotify: () => Promise<void>
  disconnectSpotify: () => Promise<void>
  previewPlaylist: (input: string) => Promise<PreviewResult>
  importPlaylist: (input: string, dirName?: string) => Promise<ImportResult>
  playlistDetail: (playlistId: string) => Promise<PlaylistDetail | null>
}

function friendlyError(err: unknown): string {
  const raw = String(err)
  const match = raw.match(/"([^"]+)"/)
  const msg = match ? match[1] : raw
  if (/SpotifyNotConfigured/i.test(msg)) {
    return 'Spotify client ID is not configured in this build.'
  }
  return msg.replace(/^Command .*? failed: /, '').replace(/^Error: /, '')
}

async function loadAll(): Promise<{
  overview: LibraryOverview
  settings: AppSettings
  spotify: SpotifyStatus
  clientIdSet: boolean
}> {
  const [overview, settings, spotify, clientIdSet] = await Promise.all([
    invoke<LibraryOverview>('get_library_overview'),
    invoke<AppSettings>('get_settings'),
    invoke<SpotifyStatus>('spotify_status').catch(() => ({
      connected: false,
      displayName: null,
    })),
    invoke<{ saved: boolean }>('spotify_client_id_state').then((r) => r.saved).catch(() => false),
  ])
  return { overview, settings, spotify, clientIdSet }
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
  spotify: null,
  loginProgress: null,
  clientIdSet: null,
  error: null,

  boot: async () => {
    try {
      const { overview, settings, spotify, clientIdSet } = await loadAll()
      set({ overview, settings, spotify, clientIdSet, booted: true, error: null })
    } catch (err) {
      set({ booted: true, error: friendlyError(err) })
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
      const { overview, settings, spotify, clientIdSet } = await loadAll()
      set({ overview, settings, spotify, clientIdSet, error: null })
    } catch (err) {
      set({ error: friendlyError(err) })
    }
  },

  chooseRoot: async (path) => {
    try {
      const settings = await invoke<AppSettings>('set_library_root', { path })
      const overview = await invoke<LibraryOverview>('get_library_overview')
      set({ settings, overview, error: null })
    } catch (err) {
      set({ error: friendlyError(err) })
    }
  },

  connectSpotify: async () => {
    set({ loginProgress: 'Contacting Spotify…', error: null })
    let unlisten: (() => void) | null = null
    try {
      unlisten = await listen<string>('spotify-login-progress', (event) => {
        set({ loginProgress: event.payload, error: null })
      })
      try {
        const status = await invoke<SpotifyStatus>('spotify_login')
        set({ spotify: status, error: null, loginProgress: null })
      } finally {
        unlisten?.()
      }
      await get().refresh()
    } catch (err) {
      try {
        unlisten?.()
      } catch {
        /* already cleaned up */
      }
      set({ error: friendlyError(err), loginProgress: null })
    }
  },

  disconnectSpotify: async () => {
    try {
      const status = await invoke<SpotifyStatus>('disconnect_spotify')
      set({ spotify: status, error: null })
    } catch (err) {
      set({ error: friendlyError(err) })
    }
  },

  previewPlaylist: async (input) => {
    try {
      return await invoke<PreviewResult>('preview_spotify_playlist', { input })
    } catch (err) {
      const message = friendlyError(err)
      set({ error: message })
      throw new Error(message)
    }
  },

  importPlaylist: async (input, dirName) => {
    try {
      const result = await invoke<ImportResult>('import_spotify_playlist', {
        input,
        dirName: dirName ?? null,
      })
      await get().refresh()
      return result
    } catch (err) {
      const message = friendlyError(err)
      set({ error: message })
      throw new Error(message)
    }
  },

  playlistDetail: async (playlistId) => {
    try {
      return await invoke<PlaylistDetail | null>('get_playlist_detail', { playlistId })
    } catch (err) {
      const message = friendlyError(err)
      set({ error: message })
      throw new Error(message)
    }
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
