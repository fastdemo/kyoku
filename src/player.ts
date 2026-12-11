import { invoke } from '@tauri-apps/api/core'
import { create } from 'zustand'

export interface PlayableTrack {
  id: string
  playlistId: string
  title: string
  artists: string[]
  album: string | null
  durationMs: number | null
  coverUrl: string | null
}

export interface LyricsLine {
  time: number
  text: string
}

export type LyricsStatus = 'idle' | 'loading' | 'synced' | 'plain' | 'none' | 'error'

interface LyricsState {
  status: LyricsStatus
  lines: LyricsLine[]
  plain: string | null
  source: string | null
}

interface PlayerState {
  queue: PlayableTrack[]
  index: number
  playing: boolean
  loading: boolean
  error: string | null
  streamUrl: string | null
  volume: number
  muted: boolean
  showLyrics: boolean
  showQueue: boolean
  lyrics: LyricsState
  current: PlayableTrack | null
  isCurrent: (trackId: string) => boolean
  playQueue: (tracks: PlayableTrack[], startIndex: number) => void
  playTrack: (track: PlayableTrack, contextQueue?: PlayableTrack[]) => void
  toggle: () => void
  next: (auto?: boolean) => void
  prev: () => void
  setPlaying: (playing: boolean) => void
  setLoading: (loading: boolean) => void
  setError: (error: string | null) => void
  setStreamUrl: (url: string | null) => void
  setVolume: (volume: number) => void
  setMuted: (muted: boolean) => void
  toggleLyrics: () => void
  toggleQueue: () => void
  setLyrics: (lyrics: Partial<LyricsState>) => void
  clear: () => void
}

/** Parse `[mm:ss.xx] line` LRC into sorted {time, text} rows. */
export function parseLrc(lrc: string): LyricsLine[] {
  const out: LyricsLine[] = []
  for (const raw of lrc.split('\n')) {
    const line = raw.trim()
    if (!line.startsWith('[')) continue
    const close = line.indexOf(']')
    if (close < 3) continue
    const stamp = line.slice(1, close)
    const m = stamp.match(/^(\d{1,3}):(\d{1,2})(?:[.:](\d{1,3}))?$/)
    if (!m) continue
    const min = Number(m[1])
    const sec = Number(m[2])
    const fracRaw = m[3] ?? '0'
    const frac = Number(fracRaw.padEnd(3, '0').slice(0, 3)) / 1000
    if (!Number.isFinite(min) || !Number.isFinite(sec) || !Number.isFinite(frac)) continue
    const text = line.slice(close + 1).trim()
    if (!text) continue
    out.push({ time: min * 60 + sec + frac, text })
  }
  out.sort((a, b) => a.time - b.time)
  return out
}

/** Active lyric index for `time`: last line whose stamp <= time. */
export function activeLyricIndex(lines: LyricsLine[], time: number): number {
  let idx = -1
  for (let i = 0; i < lines.length; i++) {
    if (lines[i].time <= time + 0.05) idx = i
    else break
  }
  return idx
}

export async function fetchLyrics(trackId: string): Promise<{
  lines: LyricsLine[]
  plain: string | null
  kind: 'synced' | 'plain' | 'none'
  source: string
}> {
  const res = await invoke<{
    kind: 'synced' | 'plain' | 'none'
    synced: string | null
    plain: string | null
    source: string
  }>('get_track_lyrics', { trackId })
  if (res.kind === 'synced' && res.synced) {
    return { lines: parseLrc(res.synced), plain: res.plain, kind: 'synced', source: res.source }
  }
  if (res.kind === 'plain' && res.plain) {
    return { lines: [], plain: res.plain, kind: 'plain', source: res.source }
  }
  return { lines: [], plain: null, kind: 'none', source: res.source }
}

const IDLE_LYRICS: LyricsState = { status: 'idle', lines: [], plain: null, source: null }

export const usePlayer = create<PlayerState>()((set, get) => ({
  queue: [],
  index: -1,
  playing: false,
  loading: false,
  error: null,
  streamUrl: null,
  volume: 0.9,
  muted: false,
  showLyrics: false,
  showQueue: false,
  lyrics: IDLE_LYRICS,
  current: null,

  isCurrent: (trackId) => get().current?.id === trackId,

  playQueue: (tracks, startIndex) => {
    if (tracks.length === 0) return
    const idx = Math.max(0, Math.min(startIndex, tracks.length - 1))
    set({
      queue: tracks,
      index: idx,
      current: tracks[idx],
      playing: true,
      error: null,
      lyrics: IDLE_LYRICS,
      showQueue: false,
    })
  },

  playTrack: (track, contextQueue) => {
    const { queue } = get()
    if (contextQueue && contextQueue.length > 0) {
      const idx = contextQueue.findIndex((t) => t.id === track.id)
      if (idx >= 0) {
        get().playQueue(contextQueue, idx)
        return
      }
      set({
        queue: [track, ...contextQueue.filter((t) => t.id !== track.id)],
        index: 0,
        current: track,
        playing: true,
        error: null,
        lyrics: IDLE_LYRICS,
        showQueue: false,
      })
      return
    }
    const idx = queue.findIndex((t) => t.id === track.id)
    if (idx >= 0) {
      set({
        index: idx,
        current: track,
        playing: true,
        error: null,
        lyrics: IDLE_LYRICS,
        showQueue: false,
      })
    } else {
      set({
        queue: [track, ...queue],
        index: 0,
        current: track,
        playing: true,
        error: null,
        lyrics: IDLE_LYRICS,
        showQueue: false,
      })
    }
  },

  toggle: () => {
    const { current, playing } = get()
    if (!current) return
    set({ playing: !playing })
  },

  next: (auto = false) => {
    const { queue, index } = get()
    if (queue.length === 0) return
    if (index + 1 < queue.length) {
      const nextTrack = queue[index + 1]
      set({
        index: index + 1,
        current: nextTrack,
        playing: true,
        error: null,
        lyrics: IDLE_LYRICS,
      })
    } else if (!auto) {
      // Manual next at the end wraps — matches Spotify behavior.
      const first = queue[0]
      set({ index: 0, current: first, playing: true, error: null, lyrics: IDLE_LYRICS })
    } else {
      set({ playing: false })
    }
  },

  prev: () => {
    const { queue, index } = get()
    if (queue.length === 0) return
    // Handled by the bar: restart when >3s in, else step back.
    // Store-level fallback just steps back (or wraps).
    const nextIdx = index <= 0 ? queue.length - 1 : index - 1
    const track = queue[nextIdx]
    set({ index: nextIdx, current: track, playing: true, error: null, lyrics: IDLE_LYRICS })
  },

  setPlaying: (playing) => set({ playing }),
  setLoading: (loading) => set({ loading }),
  setError: (error) => set({ error, loading: false }),
  setStreamUrl: (streamUrl) => set({ streamUrl }),
  setVolume: (volume) => set({ volume, muted: volume === 0 ? get().muted : false }),
  setMuted: (muted) => set({ muted }),
  toggleLyrics: () => set((s) => ({ showLyrics: !s.showLyrics, showQueue: false })),
  toggleQueue: () => set((s) => ({ showQueue: !s.showQueue, showLyrics: false })),
  setLyrics: (lyrics) => set((s) => ({ lyrics: { ...s.lyrics, ...lyrics } })),
  clear: () =>
    set({
      queue: [],
      index: -1,
      current: null,
      playing: false,
      loading: false,
      error: null,
      streamUrl: null,
      lyrics: IDLE_LYRICS,
      showLyrics: false,
      showQueue: false,
    }),
}))

try {
  const stored = localStorage.getItem('kyoku:volume')
  if (stored != null) {
    const v = Number(stored)
    if (Number.isFinite(v) && v >= 0 && v <= 1) usePlayer.setState({ volume: v })
  }
} catch {
  /* private mode — volume just won't persist */
}

usePlayer.subscribe((s, prev) => {
  if (s.volume !== prev.volume) {
    try {
      localStorage.setItem('kyoku:volume', String(s.volume))
    } catch {
      /* ignore */
    }
  }
})
