//! Synced lyrics via lrclib (https://lrclib.net), cached offline.
//!
//! Lookup order per track: `<file>.lrc` sidecar → lrclib network →
//! plain-lyrics fallback from lrclib → missing. Fresh network lyrics
//! are written back as a sidecar next to the audio file so the player
//! works offline afterwards.

use crate::error::{KyokuError, KyokuResult};
use crate::AppState;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::Duration;
use tauri::State;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum LyricKind {
    Synced,
    Plain,
    None,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LyricsPayload {
    pub kind: LyricKind,
    pub synced: Option<String>,
    pub plain: Option<String>,
    /// `sidecar` | `network` | `cache-none` — where the lyrics came from.
    pub source: String,
}

#[derive(Debug, Clone)]
struct TrackQuery {
    title: String,
    artists: Vec<String>,
    album: Option<String>,
    duration_ms: Option<u32>,
    stem: String,
}

impl From<crate::db::LyricsQuery> for TrackQuery {
    fn from(q: crate::db::LyricsQuery) -> Self {
        Self {
            title: q.title,
            artists: q.artists,
            album: q.album,
            duration_ms: q.duration_ms,
            stem: q.stem,
        }
    }
}

fn query_for(state: &State<AppState>, track_id: &str) -> KyokuResult<Option<crate::db::LyricsQuery>> {
    let db = state.db.lock().map_err(|_| KyokuError::DbLocked)?;
    db.track_lyrics_query(track_id)
}

fn sidecar_path(audio_path: &str) -> Option<PathBuf> {
    let path = Path::new(audio_path);
    let stem = path.file_stem()?.to_str()?;
    Some(path.with_file_name(format!("{}.lrc", stem)))
}

fn read_sidecar(dir: &Path, stem: &str) -> Option<String> {
    let path = dir.join(format!("{}.lrc", stem));
    let text = std::fs::read_to_string(&path).ok()?;
    if looks_synced(&text) {
        Some(text)
    } else {
        None
    }
}

fn looks_synced(text: &str) -> bool {
    text.lines().any(|line| {
        let t = line.trim_start();
        t.starts_with('[')
            && t.as_bytes().get(1).is_some_and(|b| b.is_ascii_digit())
            && t.contains(']')
    })
}

/// Fetch `<track>.lrc` sidecar, lrclib network lyrics, or a plain fallback.
/// Successful network results are cached as a sidecar for offline replay;
/// complete misses are remembered in SQLite (`lyrics_status='missing'`)
/// so we don't hammer the API on every play.
#[tauri::command]
pub async fn get_track_lyrics(
    state: State<'_, AppState>,
    track_id: String,
) -> KyokuResult<LyricsPayload> {
    let q: TrackQuery = match query_for(&state, &track_id)? {
        Some(q) => q.into(),
        None => {
            return Ok(LyricsPayload {
                kind: LyricKind::None,
                synced: None,
                plain: None,
                source: "cache-none".to_string(),
            })
        }
    };

    // 1. Sidecar next to the audio file (offline-first).
    if let Some(audio) = q_audio_path(&state, &track_id)? {
        if let Some(text) = sidecar_path(&audio).and_then(|p| {
            std::fs::read_to_string(&p)
                .ok()
                .filter(|t| looks_synced(t))
        }) {
            mark_status(&state, &track_id, "ok")?;
            return Ok(LyricsPayload {
                kind: LyricKind::Synced,
                synced: Some(text),
                plain: None,
                source: "sidecar".to_string(),
            });
        }
        if let Some(parent) = Path::new(&audio).parent() {
            if let Some(text) = read_sidecar(parent, &q.stem) {
                mark_status(&state, &track_id, "ok")?;
                return Ok(LyricsPayload {
                    kind: LyricKind::Synced,
                    synced: Some(text),
                    plain: None,
                    source: "sidecar".to_string(),
                });
            }
        }
    }

    // 2. Network: lrclib exact match, then fuzzy search.
    match fetch_lrclib(&q).await {
        Ok(Some((synced, plain))) => {
            if let Some(text) = synced.as_deref().filter(|t| looks_synced(t)) {
                write_sidecar(&state, &track_id, text);
                mark_status(&state, &track_id, "ok")?;
                return Ok(LyricsPayload {
                    kind: LyricKind::Synced,
                    synced: Some(text.to_string()),
                    plain,
                    source: "network".to_string(),
                });
            }
            if let Some(text) = plain.as_deref().filter(|t| !t.trim().is_empty()) {
                write_sidecar_plain(&state, &track_id, text);
                mark_status(&state, &track_id, "fallback")?;
                return Ok(LyricsPayload {
                    kind: LyricKind::Plain,
                    synced: None,
                    plain: Some(text.to_string()),
                    source: "network".to_string(),
                });
            }
            mark_status(&state, &track_id, "missing")?;
        }
        Ok(None) => mark_status(&state, &track_id, "missing")?,
        Err(e) => {
            eprintln!("[kyoku] lyrics fetch failed: {}", e);
        }
    }

    Ok(LyricsPayload {
        kind: LyricKind::None,
        synced: None,
        plain: None,
        source: "cache-none".to_string(),
    })
}

fn q_audio_path(state: &State<AppState>, track_id: &str) -> KyokuResult<Option<String>> {
    let db = state.db.lock().map_err(|_| KyokuError::DbLocked)?;
    db.track_audio_path(track_id)
}

fn mark_status(state: &State<AppState>, track_id: &str, status: &str) -> KyokuResult<()> {
    let db = state.db.lock().map_err(|_| KyokuError::DbLocked)?;
    db.set_lyrics_status(track_id, status)
}

fn write_sidecar(state: &State<AppState>, track_id: &str, lrc: &str) {
    if let Ok(Some(audio)) = q_audio_path(state, track_id) {
        if let Some(dest) = sidecar_path(&audio) {
            let _ = std::fs::write(&dest, lrc);
        }
    }
}

fn write_sidecar_plain(state: &State<AppState>, track_id: &str, plain: &str) {
    // Plain fallback cached as .lrc.txt so a later synced fetch can
    // upgrade it without ambiguity.
    if let Ok(Some(audio)) = q_audio_path(state, track_id) {
        let dest = PathBuf::from(format!("{}.lrc.txt", audio));
        let _ = std::fs::write(&dest, plain);
    }
}

#[derive(Debug, Deserialize)]
struct LrclibTrack {
    #[serde(default)]
    synced_lyrics: Option<String>,
    #[serde(default)]
    plain_lyrics: Option<String>,
}

async fn fetch_lrclib(q: &TrackQuery) -> KyokuResult<Option<(Option<String>, Option<String>)>> {
    let client = reqwest::Client::builder()
        .user_agent("Kyoku/0.1.0 (https://github.com/fastdemo/kyoku)")
        .timeout(Duration::from_secs(12))
        .build()
        .map_err(|e| KyokuError::Lyrics(e.to_string()))?;

    // Exact: track + artist + album + duration narrows to the right master.
    let artist = q.artists.first().cloned().unwrap_or_default();
    if !q.title.is_empty() && !artist.is_empty() {
        let mut req = client
            .get("https://lrclib.net/api/get")
            .query(&[
                ("track_name", q.title.as_str()),
                ("artist_name", artist.as_str()),
            ]);
        if let Some(album) = q.album.as_deref().filter(|a| !a.is_empty()) {
            req = req.query(&[("album_name", album)]);
        }
        if let Some(ms) = q.duration_ms {
            let secs = (ms as f64 / 1000.0).round() as i64;
            if secs > 0 {
                req = req.query(&[("duration", &secs.to_string())]);
            }
        }
        if let Ok(res) = req.send().await {
            if res.status().is_success() {
                if let Ok(track) = res.json::<LrclibTrack>().await {
                    return Ok(Some((track.synced_lyrics, track.plain_lyrics)));
                }
            }
        }
    }

    // Fuzzy: search endpoint, first synced hit wins.
    let query = format!("{} {}", q.artists.join(" "), q.title);
    let res = client
        .get("https://lrclib.net/api/search")
        .query(&[("q", query.as_str())])
        .send()
        .await
        .map_err(|e| KyokuError::Lyrics(e.to_string()))?;
    if !res.status().is_success() {
        return Ok(None);
    }
    let hits: Vec<LrclibTrack> = res.json().await.unwrap_or_default();
    let best = hits.into_iter().find(|h| {
        h.synced_lyrics
            .as_deref()
            .is_some_and(|t| looks_synced(t))
    }).or(None);
    Ok(best.map(|h| (h.synced_lyrics, h.plain_lyrics)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_synced_lrc() {
        assert!(looks_synced("[00:12.34] hello\n[00:15.00] world"));
        assert!(looks_synced("  [01:02.00] indented"));
    }

    #[test]
    fn rejects_plain_text() {
        assert!(!looks_synced("hello\nworld"));
        assert!(!looks_synced("[ar:Artist] metadata only"));
        assert!(!looks_synced(""));
    }

    #[test]
    fn sidecar_name_follows_audio_stem() {
        let p = sidecar_path("/music/Pl/01 - Artist - Title.flac").unwrap();
        assert_eq!(p.to_string_lossy(), "/music/Pl/01 - Artist - Title.lrc");
    }
}
