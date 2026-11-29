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

export interface SyncResult {
  playlistId: string
  name: string
  added: number
  reactivated: number
  removed: number
  total: number
}

export interface SyncRunState {
  running: boolean
  done: number
  total: number
  lastMessage: string | null
}

export interface QueueTrack {
  id: string
  playlistId: string
  title: string
  artists: string[]
  attempt: number
  stage: string
  logTail: string
}

export interface QueueState {
  running: boolean
  current: QueueTrack | null
  pending: number
  active: number
  done: number
  failed: number
}

export interface ToolStatus {
  name: string
  path: string
  available: boolean
}

type Tab = 'library' | 'sync' | 'settings'

interface KyokuState {
  booted: boolean
  theme: 'light' | 'dark'
  tab: Tab
  overview: LibraryOverview | null
  settings: AppSettings | null
  queue: QueueState | null
  downloadError: string | null
  error: string | null
  boot: () => Promise<void>
  setTab: (tab: Tab) => void
  toggleTheme: () => void
  refresh: () => Promise<void>
  chooseRoot: (path: string) => Promise<void>
  deletePlaylist: (playlistId: string, files: boolean) => Promise<void>
  previewPlaylist: (input: string) => Promise<PreviewResult>
  importPlaylist: (input: string, dirName?: string) => Promise<ImportResult>
  playlistDetail: (playlistId: string) => Promise<PlaylistDetail | null>
  startDownloads: () => Promise<void>
  cancelDownloads: () => Promise<void>
  retryFailed: (playlistId?: string) => Promise<number>
  subscribeQueue: () => Promise<() => void>
  syncState: SyncRunState
  resyncPlaylist: (playlistId: string) => Promise<SyncResult>
  resyncAll: () => Promise<void>
}

function friendlyError(err: unknown): string {
  const raw = String(err)
  const match = raw.match(/"([^"]+)"/)
  const msg = match ? match[1] : raw
  return msg.replace(/^Command .*? failed: /, '').replace(/^Error: /, '')
}

async function loadAll(): Promise<{
  overview: LibraryOverview
  settings: AppSettings
  queue: QueueState
}> {
  const [overview, settings, queue] = await Promise.all([
    invoke<LibraryOverview>('get_library_overview'),
    invoke<AppSettings>('get_settings'),
    invoke<QueueState>('download_queue_state').catch(() => ({
      running: false,
      current: null,
      pending: 0,
      active: 0,
      done: 0,
      failed: 0,
    })),
  ])
  return { overview, settings, queue }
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
  queue: null,
  downloadError: null,
  error: null,
  syncState: { running: false, done: 0, total: 0, lastMessage: null },

  boot: async () => {
    try {
      const { overview, settings, queue } = await loadAll()
      set({ overview, settings, queue, booted: true, error: null })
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
      const { overview, settings, queue } = await loadAll()
      set({ overview, settings, queue, error: null })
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

  deletePlaylist: async (playlistId, files) => {
    try {
      await invoke('delete_playlist', { playlistId, files })
      await get().refresh()
    } catch (err) {
      const message = friendlyError(err)
      set({ error: message })
      throw new Error(message)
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

  startDownloads: async () => {
    try {
      const queue = await invoke<QueueState>('download_start')
      set({ queue, downloadError: null, error: null })
    } catch (err) {
      set({ error: friendlyError(err) })
    }
  },

  cancelDownloads: async () => {
    try {
      const queue = await invoke<QueueState>('download_cancel')
      set({ queue })
    } catch (err) {
      set({ error: friendlyError(err) })
    }
  },

  retryFailed: async (playlistId) => {
    try {
      const reset = await invoke<number>('download_retry_failed', {
        playlistId: playlistId ?? null,
      })
      await get().refresh()
      return reset
    } catch (err) {
      const message = friendlyError(err)
      set({ error: message })
      throw new Error(message)
    }
  },

  resyncPlaylist: async (playlistId) => {
    try {
      const result = await invoke<SyncResult>('resync_playlist', { playlistId })
      await get().refresh()
      return result
    } catch (err) {
      const message = friendlyError(err)
      set({ error: message })
      throw new Error(message)
    }
  },

  resyncAll: async () => {
    const { overview, settings } = get()
    if (!settings?.autoSyncEnabled) {
      set({
        syncState: {
          running: false,
          done: 0,
          total: 0,
          lastMessage: 'Auto-sync is off — enable it in Settings first.',
        },
      })
      return
    }
    const ids = (overview?.playlists ?? []).map((p) => p.id)
    set({ syncState: { running: true, done: 0, total: ids.length, lastMessage: null }, error: null })
    let done = 0
    for (const id of ids) {
      try {
        const r = await invoke<SyncResult>('resync_playlist', { playlistId: id })
        done += 1
        set({
          syncState: {
            running: true,
            done,
            total: ids.length,
            lastMessage: `${r.name}: +${r.added} ~${r.reactivated} -${r.removed} (${r.total})`,
          },
        })
      } catch (err) {
        done += 1
        set({
          syncState: {
            running: true,
            done,
            total: ids.length,
            lastMessage: `Sync failed for one playlist: ${friendlyError(err)}`,
          },
        })
      }
    }
    await get().refresh()
    set((s) => ({
      syncState: { running: false, done, total: ids.length, lastMessage: s.syncState.lastMessage },
    }))
  },

  subscribeQueue: async () => {
    const unqueue = await listen<QueueState>('download-queue', (event) => {
      set({ queue: event.payload })
    })
    const unerr = await listen<string>('download-error', (event) => {
      set({ downloadError: event.payload })
    })
    return () => {
      unqueue()
      unerr()
    }
  },
}))

export function applyStoredTheme(initial: 'light' | 'dark'): void {
  let theme = initial
  try {
    const stored = localStorage.getItem('kyoku:theme')
    if (stored === 'light' || stored === 'dark') theme = stored
  } finally {
    /* ignore */
  }
  document.documentElement.dataset.theme = theme
  useKyoku.setState({ theme })
}
