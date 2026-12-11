import { invoke } from '@tauri-apps/api/core'
import { motion } from 'motion/react'
import {
  AudioLines,
  ChevronDown,
  ListMusic,
  Loader2,
  MicVocal,
  Pause,
  Play,
  SkipBack,
  SkipForward,
  Volume1,
  Volume2,
  VolumeX,
  X,
} from 'lucide-react'
import { useEffect, useRef, useState } from 'react'
import { usePlayer, fetchLyrics, activeLyricIndex, type PlayableTrack } from '../player'
import { MOTION, displayStyle } from '../theme'

function formatTime(sec: number): string {
  if (!Number.isFinite(sec) || sec < 0) sec = 0
  return `${Math.floor(sec / 60)}:${String(Math.floor(sec % 60)).padStart(2, '0')}`
}

function Cover({ track, size }: { track: PlayableTrack; size: number }) {
  if (track.coverUrl) {
    return (
      <img
        src={track.coverUrl}
        alt=""
        width={size}
        height={size}
        className="rounded-lg object-cover"
        style={{ width: size, height: size }}
        draggable={false}
      />
    )
  }
  return (
    <span
      className="grid shrink-0 place-items-center rounded-lg"
      style={{ width: size, height: size, background: 'var(--kyoku-accent-soft)' }}
    >
      <AudioLines size={size * 0.42} style={{ color: 'var(--kyoku-accent)' }} strokeWidth={1.8} />
    </span>
  )
}

function VolumeControl() {
  const volume = usePlayer((s) => s.volume)
  const muted = usePlayer((s) => s.muted)
  const setVolume = usePlayer((s) => s.setVolume)
  const setMuted = usePlayer((s) => s.setMuted)
  const Icon = muted || volume === 0 ? VolumeX : volume < 0.5 ? Volume1 : Volume2
  return (
    <div className="hidden items-center gap-1.5 sm:flex">
      <button
        onClick={() => setMuted(!muted)}
        aria-label={muted ? 'Unmute' : 'Mute'}
        className="grid h-8 w-8 place-items-center rounded-full transition-colors hover:bg-[color-mix(in_srgb,var(--kyoku-ink)_7%,transparent)]"
        style={{ color: 'var(--kyoku-muted)' }}
      >
        <Icon size={16} strokeWidth={1.9} />
      </button>
      <input
        type="range"
        min={0}
        max={1}
        step={0.01}
        value={muted ? 0 : volume}
        onChange={(e) => {
          setVolume(Number(e.target.value))
          if (muted) setMuted(false)
        }}
        aria-label="Volume"
        className="kyoku-volume w-20 accent-[#ff375f]"
      />
    </div>
  )
}

function LyricsPanel({ audioRef }: { audioRef: React.RefObject<HTMLAudioElement | null> }) {
  const lyrics = usePlayer((s) => s.lyrics)
  const track = usePlayer((s) => s.current)
  const [now, setNow] = useState(0)
  const listRef = useRef<HTMLDivElement>(null)
  const activeRef = useRef<HTMLParagraphElement>(null)

  // Track position locally (1s cadence) so highlight + autoscroll stay
  // smooth without re-rendering the whole player bar.
  useEffect(() => {
    const el = audioRef.current
    if (!el) return
    let last = -1
    const onTime = () => {
      const sec = Math.floor(el.currentTime * 2) / 2
      if (sec !== last) {
        last = sec
        setNow(el.currentTime)
      }
    }
    el.addEventListener('timeupdate', onTime)
    return () => el.removeEventListener('timeupdate', onTime)
    // Re-bind per track so `el` is the same stable node — closure reads
    // currentTime live; dep only resets the position on song change.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [track?.id])

  const idx = lyrics.status === 'synced' ? activeLyricIndex(lyrics.lines, now) : -1

  useEffect(() => {
    activeRef.current?.scrollIntoView({ block: 'center', behavior: 'smooth' })
  }, [idx])

  if (lyrics.status === 'loading') {
    return (
      <div className="grid min-h-[180px] place-items-center">
        <Loader2 size={20} className="animate-spin" style={{ color: 'var(--kyoku-accent)' }} />
      </div>
    )
  }

  if (lyrics.status === 'error') {
    return (
      <p className="py-8 text-center text-sm" style={{ color: 'var(--kyoku-muted)' }}>
        Couldn't load lyrics right now.
      </p>
    )
  }

  if (lyrics.status === 'synced' && lyrics.lines.length > 0) {
    return (
      <div ref={listRef} className="flex max-h-[300px] flex-col gap-1.5 overflow-y-auto px-1 py-2">
        {lyrics.lines.map((line, i) => {
          const active = i === idx
          const past = idx >= 0 && i < idx
          return (
            <p
              key={`${line.time}-${i}`}
              ref={active ? activeRef : undefined}
              className="rounded-lg px-3 py-1.5 text-[15px] leading-snug transition-all"
              style={{
                ...(active
                  ? {
                      ...displayStyle(700),
                      fontSize: 17,
                      color: 'var(--kyoku-ink)',
                      background: 'var(--kyoku-accent-soft)',
                    }
                  : {
                      color: past ? 'var(--kyoku-muted)' : 'var(--kyoku-ink)',
                      opacity: past ? 0.55 : idx === -1 || i > idx ? 0.85 : 0.55,
                    }),
                transitionDuration: `${MOTION.duration}s`,
              }}
            >
              {line.text}
            </p>
          )
        })}
      </div>
    )
  }

  if (lyrics.status === 'plain' && lyrics.plain) {
    return (
      <div className="max-h-[300px] overflow-y-auto px-1 py-2">
        <p className="text-xs font-medium tracking-wide uppercase" style={{ color: 'var(--kyoku-muted)' }}>
          Static lyrics · {track?.title}
        </p>
        <p className="mt-2 text-[15px] leading-relaxed whitespace-pre-line" style={{ color: 'var(--kyoku-ink)' }}>
          {lyrics.plain}
        </p>
      </div>
    )
  }

  return (
    <p className="py-8 text-center text-sm" style={{ color: 'var(--kyoku-muted)' }}>
      No lyrics found for this track yet.
    </p>
  )
}

function QueuePanel({ onPlay }: { onPlay: (track: PlayableTrack) => void }) {
  const queue = usePlayer((s) => s.queue)
  const index = usePlayer((s) => s.index)
  const listRef = useRef<HTMLDivElement>(null)

  useEffect(() => {
    listRef.current
      ?.querySelector('[data-active="true"]')
      ?.scrollIntoView({ block: 'nearest', behavior: 'smooth' })
  }, [index])

  if (queue.length === 0) return null
  return (
    <div ref={listRef} className="flex max-h-[300px] flex-col gap-0.5 overflow-y-auto px-1 py-2">
      <p
        className="px-3 pb-1 text-xs font-medium tracking-wide uppercase"
        style={{ color: 'var(--kyoku-muted)' }}
      >
        Up next · {queue.length}
      </p>
      {queue.map((t, i) => {
        const active = i === index
        return (
          <button
            key={`${t.id}-${i}`}
            data-active={active}
            onClick={() => onPlay(t)}
            className="flex items-center gap-3 rounded-xl px-3 py-2 text-left transition-colors hover:bg-[color-mix(in_srgb,var(--kyoku-ink)_5%,transparent)]"
            style={active ? { background: 'var(--kyoku-accent-soft)' } : undefined}
          >
            <Cover track={t} size={32} />
            <span className="min-w-0 flex-1">
              <span
                className="block truncate text-sm"
                style={{ fontWeight: active ? 600 : 500, color: active ? 'var(--kyoku-accent)' : 'var(--kyoku-ink)' }}
              >
                {t.title}
              </span>
              <span className="block truncate text-xs" style={{ color: 'var(--kyoku-muted)' }}>
                {t.artists.join(', ')}
              </span>
            </span>
            {t.durationMs != null && (
              <span className="font-mono text-xs" style={{ color: 'var(--kyoku-muted)' }}>
                {formatTime(t.durationMs / 1000)}
              </span>
            )}
          </button>
        )
      })}
    </div>
  )
}

export function PlayerBar() {
  const current = usePlayer((s) => s.current)
  const showLyrics = usePlayer((s) => s.showLyrics)
  const showQueue = usePlayer((s) => s.showQueue)
  const error = usePlayer((s) => s.error)
  const streamUrl = usePlayer((s) => s.streamUrl)
  const playing = usePlayer((s) => s.playing)

  const audioRef = useRef<HTMLAudioElement>(null)
  const seekRef = useRef<HTMLInputElement>(null)
  const tokenRef = useRef(0)

  // Subscribed so the bar re-renders volume/mute state (passed to PlayerCore).
  const volume = usePlayer((s) => s.volume)
  const muted = usePlayer((s) => s.muted)

  useEffect(() => {
    if (!current) return
    const token = ++tokenRef.current
    const player = usePlayer.getState()
    player.setLoading(true)
    player.setError(null)
    player.setStreamUrl(null)
    player.setLyrics({ status: 'loading', lines: [], plain: null, source: null })
    invoke<string>('audio_stream_url', { trackId: current.id })
      .then((url) => {
        if (usePlayer.getState().current?.id !== current.id || token !== tokenRef.current) return
        player.setStreamUrl(url)
      })
      .catch((err) => {
        if (usePlayer.getState().current?.id !== current.id || token !== tokenRef.current) return
        const msg = err instanceof Error ? err.message : String(err)
        player.setError(msg.replace(/^Command .*? failed: /, '').replace(/^Error: /, ''))
      })
    fetchLyrics(current.id)
      .then((res) => {
        if (usePlayer.getState().current?.id !== current.id || token !== tokenRef.current) return
        if (res.kind === 'synced') {
          player.setLyrics({ status: 'synced', lines: res.lines, plain: res.plain, source: res.source })
        } else if (res.kind === 'plain') {
          player.setLyrics({ status: 'plain', lines: [], plain: res.plain, source: res.source })
        } else {
          player.setLyrics({ status: 'none', lines: [], plain: null, source: res.source })
        }
      })
      .catch(() => {
        if (usePlayer.getState().current?.id !== current.id || token !== tokenRef.current) return
        player.setLyrics({ status: 'error', lines: [], plain: null, source: null })
      })
  }, [current?.id])

  // MediaSession: metadata + action handlers (macOS Now Playing + media keys).
  useEffect(() => {
    if (!('mediaSession' in navigator) || !current) return
    try {
      navigator.mediaSession.metadata = new MediaMetadata({
        title: current.title,
        artist: current.artists.join(', '),
        album: current.album ?? undefined,
        artwork: current.coverUrl ? [{ src: current.coverUrl, sizes: '512x512' }] : undefined,
      })
      const p = usePlayer.getState()
      navigator.mediaSession.setActionHandler('play', () => p.setPlaying(true))
      navigator.mediaSession.setActionHandler('pause', () => p.setPlaying(false))
      navigator.mediaSession.setActionHandler('previoustrack', () => p.prev())
      navigator.mediaSession.setActionHandler('nexttrack', () => p.next())
    } catch {
      /* MediaSession unsupported — player still works */
    }
  }, [current?.id])

  useEffect(() => {
    if (!('mediaSession' in navigator)) return
    try {
      navigator.mediaSession.playbackState = playing ? 'playing' : 'paused'
    } catch {
      /* ignore */
    }
  }, [playing])

  // Space toggles play/pause unless typing in an input.
  useEffect(() => {
    function onKey(e: KeyboardEvent) {
      if (e.code !== 'Space') return
      const el = e.target as HTMLElement | null
      if (el && (el.tagName === 'INPUT' || el.tagName === 'TEXTAREA' || el.isContentEditable)) return
      if (!usePlayer.getState().current) return
      e.preventDefault()
      usePlayer.getState().toggle()
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [])

  if (!current) return null

  const panelOpen = showLyrics || showQueue

  return (
    <motion.div
      initial={{ y: 80, opacity: 0 }}
      animate={{ y: 0, opacity: 1 }}
      exit={{ y: 80, opacity: 0 }}
      transition={{ duration: MOTION.duration * 1.5, ease: [...MOTION.ease] }}
      className="pointer-events-none fixed inset-x-0 bottom-0 z-50 flex justify-center px-4 pb-4"
    >
      <div
        className="pointer-events-auto w-full max-w-3xl rounded-3xl border px-4 pt-3 pb-3 shadow-2xl backdrop-blur-xl"
        style={{
          background: 'color-mix(in srgb, var(--kyoku-raised) 88%, transparent)',
          borderColor: 'color-mix(in srgb, var(--kyoku-ink) 10%, transparent)',
        }}
      >
        <audio
          ref={audioRef}
          // src is set imperatively per track (see PlayerCore) so the
          // element — and its listeners — survive across songs.
          autoPlay={playing}
        />
        <PlayerCore
          audioRef={audioRef}
          seekRef={seekRef}
          volume={volume}
          muted={muted}
          streamUrl={streamUrl}
        />
        {error && (
          <p className="mt-1.5 flex items-center gap-1.5 px-1 text-xs" style={{ color: 'var(--kyoku-accent)' }}>
            <X size={12} strokeWidth={2} />
            {error}
          </p>
        )}
        {panelOpen && (
          <motion.div
            initial={{ height: 0, opacity: 0 }}
            animate={{ height: 'auto', opacity: 1 }}
            transition={{ duration: MOTION.duration * 1.5, ease: [...MOTION.ease] }}
            className="overflow-hidden"
          >
            <div
              className="mt-2 border-t pt-2"
              style={{ borderColor: 'color-mix(in srgb, var(--kyoku-ink) 8%, transparent)' }}
            >
              {showLyrics ? (
                <LyricsPanel audioRef={audioRef} />
              ) : (
                <QueuePanel
                  onPlay={(t) => {
                    const q = usePlayer.getState().queue
                    const idx = q.findIndex((x) => x.id === t.id)
                    if (idx >= 0) usePlayer.getState().playQueue(q, idx)
                    else usePlayer.getState().playTrack(t)
                  }}
                />
              )}
            </div>
          </motion.div>
        )}
      </div>
    </motion.div>
  )
}

/**
 * Inner player wired to one <audio> element per track (keyed by track id).
 * Owns the rAF seek loop + ended/next/prev semantics; the outer bar owns
 * layout, panels, and data fetching.
 */
function PlayerCore({
  audioRef,
  seekRef,
  volume,
  muted,
  streamUrl,
}: {
  audioRef: React.RefObject<HTMLAudioElement | null>
  seekRef: React.RefObject<HTMLInputElement | null>
  volume: number
  muted: boolean
  streamUrl: string | null
}) {
  const current = usePlayer((s) => s.current)!
  const playing = usePlayer((s) => s.playing)
  const loading = usePlayer((s) => s.loading)
  const showLyrics = usePlayer((s) => s.showLyrics)
  const showQueue = usePlayer((s) => s.showQueue)
  const lyricsStatus = usePlayer((s) => s.lyrics.status)

  const rafRef = useRef(0)
  const timeLabelRef = useRef<HTMLSpanElement>(null)
  const durLabelRef = useRef<HTMLSpanElement>(null)

  // Track changes: swap src imperatively, reset the seek UI, autoplay
  // follows the store (toggle, MediaSession, track advance).
  useEffect(() => {
    const el = audioRef.current
    if (!el) return
    if (streamUrl && el.getAttribute('src') !== streamUrl) {
      el.src = streamUrl
      el.load()
      if (timeLabelRef.current) timeLabelRef.current.textContent = '0:00'
      if (seekRef.current) {
        seekRef.current.value = '0'
        seekRef.current.max = current.durationMs ? String(current.durationMs / 1000) : '100'
      }
    }
    if (playing && streamUrl) {
      el.play().catch(() => {
        if (usePlayer.getState().current?.id === current.id) {
          usePlayer.getState().setPlaying(false)
        }
      })
    } else if (!playing) {
      el.pause()
    }
  }, [current.id, streamUrl, playing, audioRef, seekRef, current.durationMs])

  // Volume + mute.
  useEffect(() => {
    const el = audioRef.current
    if (!el) return
    el.volume = volume
    el.muted = muted
  }, [volume, muted, audioRef, streamUrl])

  // Seek loop: rAF updates the slider + elapsed label without re-rendering.
  // Runs once per mount — the <audio> element is stable across tracks now.
  useEffect(() => {
    const el = audioRef.current
    const seek = seekRef.current
    if (!el || !seek) return
    let dragging = false
    const onDown = () => (dragging = true)
    const onUp = () => (dragging = false)
    seek.addEventListener('pointerdown', onDown)
    window.addEventListener('pointerup', onUp)
    function tick() {
      const audio = audioRef.current
      const slider = seekRef.current
      if (audio && slider && !dragging && Number.isFinite(audio.duration) && audio.duration > 0) {
        slider.max = String(audio.duration)
        slider.value = String(audio.currentTime)
        if (timeLabelRef.current) timeLabelRef.current.textContent = formatTime(audio.currentTime)
        if (durLabelRef.current) durLabelRef.current.textContent = formatTime(audio.duration)
      }
      rafRef.current = requestAnimationFrame(tick)
    }
    rafRef.current = requestAnimationFrame(tick)
    return () => {
      cancelAnimationFrame(rafRef.current)
      seek.removeEventListener('pointerdown', onDown)
      window.removeEventListener('pointerup', onUp)
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [])

  function seekTo(value: number) {
    const el = audioRef.current
    if (!el || !Number.isFinite(el.duration)) return
    el.currentTime = Math.max(0, Math.min(value, el.duration || 0))
  }

  function handlePrev() {
    const el = audioRef.current
    if (el && el.currentTime > 3) {
      el.currentTime = 0
      return
    }
    usePlayer.getState().prev()
  }

  return (
    <div className="flex flex-col gap-1.5">
      <div className="flex items-center gap-3">
        <Cover track={current} size={44} />
        <div className="min-w-0 flex-1">
          <p className="truncate text-sm font-semibold" style={{ color: 'var(--kyoku-ink)' }}>
            {current.title}
          </p>
          <p className="truncate text-xs" style={{ color: 'var(--kyoku-muted)' }}>
            {current.artists.join(', ')}
          </p>
        </div>
        {loading && <Loader2 size={15} className="animate-spin" style={{ color: 'var(--kyoku-accent)' }} />}
        <div className="flex items-center gap-0.5">
          <button
            onClick={handlePrev}
            aria-label="Previous track"
            className="grid h-9 w-9 place-items-center rounded-full transition-colors hover:bg-[color-mix(in_srgb,var(--kyoku-ink)_7%,transparent)]"
            style={{ color: 'var(--kyoku-ink)' }}
          >
            <SkipBack size={17} strokeWidth={1.9} fill="currentColor" />
          </button>
          <button
            onClick={() => usePlayer.getState().toggle()}
            aria-label={playing ? 'Pause' : 'Play'}
            className="grid h-10 w-10 place-items-center rounded-full text-white transition-transform hover:scale-105 active:scale-95"
            style={{ background: 'var(--kyoku-accent)' }}
          >
            {playing ? <Pause size={17} strokeWidth={2} fill="currentColor" /> : <Play size={17} strokeWidth={2} fill="currentColor" className="ml-0.5" />}
          </button>
          <button
            onClick={() => usePlayer.getState().next()}
            aria-label="Next track"
            className="grid h-9 w-9 place-items-center rounded-full transition-colors hover:bg-[color-mix(in_srgb,var(--kyoku-ink)_7%,transparent)]"
            style={{ color: 'var(--kyoku-ink)' }}
          >
            <SkipForward size={17} strokeWidth={1.9} fill="currentColor" />
          </button>
        </div>
        <div className="hidden items-center gap-0.5 sm:flex">
          <button
            onClick={() => usePlayer.getState().toggleLyrics()}
            aria-label="Toggle lyrics"
            title="Lyrics"
            className="grid h-8 w-8 place-items-center rounded-full transition-colors hover:bg-[color-mix(in_srgb,var(--kyoku-ink)_7%,transparent)]"
            style={{
              color: showLyrics ? 'var(--kyoku-accent)' : 'var(--kyoku-muted)',
              background: showLyrics ? 'var(--kyoku-accent-soft)' : undefined,
            }}
          >
            <MicVocal size={16} strokeWidth={1.9} />
          </button>
          <button
            onClick={() => usePlayer.getState().toggleQueue()}
            aria-label="Toggle queue"
            title="Up next"
            className="grid h-8 w-8 place-items-center rounded-full transition-colors hover:bg-[color-mix(in_srgb,var(--kyoku-ink)_7%,transparent)]"
            style={{
              color: showQueue ? 'var(--kyoku-accent)' : 'var(--kyoku-muted)',
              background: showQueue ? 'var(--kyoku-accent-soft)' : undefined,
            }}
          >
            <ListMusic size={16} strokeWidth={1.9} />
          </button>
        </div>
        <VolumeControl />
        <button
          onClick={() => usePlayer.getState().clear()}
          aria-label="Close player"
          className="grid h-8 w-8 place-items-center rounded-full transition-colors hover:bg-[color-mix(in_srgb,var(--kyoku-ink)_7%,transparent)]"
          style={{ color: 'var(--kyoku-muted)' }}
        >
          <ChevronDown size={16} strokeWidth={1.9} />
        </button>
        {/* Mobile lyric/queue toggles */}
        <div className="flex items-center gap-0.5 sm:hidden">
          <button
            onClick={() => usePlayer.getState().toggleLyrics()}
            aria-label="Toggle lyrics"
            className="grid h-8 w-8 place-items-center rounded-full"
            style={{ color: showLyrics ? 'var(--kyoku-accent)' : 'var(--kyoku-muted)' }}
          >
            <MicVocal size={16} strokeWidth={1.9} />
          </button>
          <button
            onClick={() => usePlayer.getState().toggleQueue()}
            aria-label="Toggle queue"
            className="grid h-8 w-8 place-items-center rounded-full"
            style={{ color: showQueue ? 'var(--kyoku-accent)' : 'var(--kyoku-muted)' }}
          >
            <ListMusic size={16} strokeWidth={1.9} />
          </button>
        </div>
      </div>
      <div className="flex items-center gap-2 px-0.5">
        <span ref={timeLabelRef} className="w-9 shrink-0 text-right font-mono text-[11px]" style={{ color: 'var(--kyoku-muted)' }}>
          0:00
        </span>
        <input
          ref={seekRef}
          type="range"
          min={0}
          max={current.durationMs ? current.durationMs / 1000 : 100}
          step={0.1}
          defaultValue={0}
          onChange={(e) => seekTo(Number(e.target.value))}
          aria-label="Seek"
          className="kyoku-seek w-full accent-[#ff375f]"
        />
        <span ref={durLabelRef} className="w-9 shrink-0 font-mono text-[11px]" style={{ color: 'var(--kyoku-muted)' }}>
          {current.durationMs ? formatTime(current.durationMs / 1000) : '—'}
        </span>
        {/* Hidden wiring: the audio element drives ended/error. */}
        <AudioWiring audioRef={audioRef} trackId={current.id} />
        {lyricsStatus !== 'idle' && (
          <span
            className="hidden shrink-0 rounded-full px-2 py-0.5 font-mono text-[10px] md:block"
            style={{
              background: lyricsStatus === 'synced' ? 'var(--kyoku-accent-soft)' : 'transparent',
              color: lyricsStatus === 'synced' ? 'var(--kyoku-accent)' : 'var(--kyoku-muted)',
            }}
          >
            {lyricsStatus === 'synced' ? 'lyrics' : lyricsStatus === 'plain' ? 'static' : lyricsStatus === 'loading' ? '…' : ''}
          </span>
        )}
      </div>
    </div>
  )
}

/** Invisible bridge: audio events → store (ended → next, errors → message). */
function AudioWiring({
  audioRef,
  trackId,
}: {
  audioRef: React.RefObject<HTMLAudioElement | null>
  trackId: string
}) {
  useEffect(() => {
    const el = audioRef.current
    if (!el) return
    const onEnded = () => usePlayer.getState().next(true)
    const onReady = () => {
      const st = usePlayer.getState()
      if (st.loading) st.setLoading(false)
      // Autoplay handoff: stream arrived while `playing` was already true.
      const el2 = audioRef.current
      if (st.playing && el2 && el2.paused && el2.getAttribute('src')) {
        el2.play().catch(() => st.setPlaying(false))
      }
    }
    const onError = () => {
      // Only surface real failures — empty src during token fetch is normal.
      if (el.currentSrc) {
        usePlayer.getState().setError('Could not play this file — it may be corrupt. Skipping…')
        usePlayer.getState().next(true)
      }
    }
    el.addEventListener('ended', onEnded)
    el.addEventListener('error', onError)
    el.addEventListener('canplay', onReady)
    return () => {
      el.removeEventListener('ended', onEnded)
      el.removeEventListener('error', onError)
      el.removeEventListener('canplay', onReady)
    }
    // Re-bind per track: <audio> remounts via key={trackId}, so the
    // element in this ref is a new node each song.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [audioRef, trackId])

  return null
}
