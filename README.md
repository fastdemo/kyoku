# Kyoku

The minimalist, on-device Spotify music manager for macOS. Paste a playlist link, Kyoku downloads it into its own folder, keeps it in sync, and plays it back — all on your computer.

**Platform:** macOS 13+ (Tauri v2 desktop app, Apple Silicon + Intel)

## Preview

> Product screenshots and app icon land here (`img/`). Thumbnails will be provided separately.

## Highlights

* **Playlist folders** - Every Spotify playlist becomes one folder inside your Kyoku library. One playlist, one folder, your files forever.
* **Max quality by default** - Downloads in FLAC, verified track-by-track against the Spotify original.
* **Best-match verification** - Duration, ISRC, and title scoring per track. Anything doubtful is flagged, never silently swapped.
* **Duplicates handled** - Same song across playlists is stored once and linked. Re-imports and re-syncs never double your library.
* **Cover art backfill** - Missing artwork is recovered from Spotify, iTunes, and MusicBrainz before Kyoku falls back to a placeholder.
* **Lyrics** - Synced lyrics via lrclib where available, saved as sidecars and embedded for Apple Music.
* **Auto-sync** - New songs you add on Spotify download themselves in the background on your schedule.
* **Apple Music export** - Push any Kyoku playlist to your local Music.app library with duplicate checks.
* **Strong fallbacks** - Per-track retries, mirror rotation, and a quarantine inbox with one-click retry. One bad track never blocks a playlist.
* **Local playback** - Spotify-feel player for everything you own, with synced-lyrics view.
* **Quiet by design** - Centered layout, Bricolage Grotesque display type, one red accent, dark and light mode, subtle motion throughout.

## Quick start

```bash
npm install
npm run tauri dev     # local desktop app with hot reload
npm run tauri build   # production .app / .dmg
```

No Spotify connection is needed to browse the app shell. Connecting Spotify (playlist import + auto-sync) uses your own Spotify Client ID.

## Tech

* **Frontend** - React 19, TypeScript, Vite, Tailwind CSS v4
* **Motion** - Motion (Framer Motion successor) for the pill nav, rows, player, and toasts
* **Icons** - Lucide, exclusively
* **State** - Zustand stores over Tauri commands, no heavy framework
* **Shell** - Tauri v2 (Rust backend + native webview), custom protocol for local audio
* **Data** - Spotify Web API (PKCE) for metadata, SQLite as source of truth, filesystem as cache
* **Tools** - Bundled `spotdl`, `yt-dlp`, and `ffmpeg` sidecars, so users never install Python

## Development phases

**Completed**

* [x] Phase 1 - Foundation: Tauri + React shell, design tokens, pill nav, onboarding folder picker, SQLite schema, settings defaults

**Up next**

* [ ] Phase 2 - Spotify auth (PKCE) and playlist fetching
* [ ] Phase 3 - Download engine: spotdl orchestration, verification scoring, quarantine
* [ ] Phase 4 - Library UI and local playback with synced lyrics
* [ ] Phase 5 - Enrichment: duplicates, cover art backfill, lrclib lyrics
* [ ] Phase 6 - Auto-sync daemon and Sync Center
* [ ] Phase 7 - Apple Music export with duplicate checks
* [ ] Phase 8 - Settings (basic + advanced), dark/light polish, updater and signing

## Spotify setup

Kyoku uses your own Spotify app credentials (free, 2 minutes). Full step-by-step arrives with Phase 2 — roughly:

1. Open the Spotify Developer Dashboard and create an app.
2. Add the Kyoku redirect URI as allowed.
3. Paste the Client ID into Kyoku Settings.

Nothing is committed to the repo; the Client ID lives in your local settings only.

## License

Apache License 2.0. See [LICENSE](LICENSE).

## Credits

* **SpotDL** - The download backbone Kyoku orchestrates and verifies.
* **yt-dlp + FFmpeg** - Audio extraction and conversion under the hood.
* **lrclib** - Synced lyrics where available.
* **Spotify** - Metadata only; your music files stay on your disk.

Built for people who want to own their music. This will always remain open-source and ad-free!

Made with love by **@fastdemo** <3
