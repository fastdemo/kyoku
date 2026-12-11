use crate::error::KyokuResult;
use rusqlite::{params, Connection};
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager};

pub struct Database {
    conn: Connection,
}

#[derive(Debug, Clone)]
pub struct PlaylistRow {
    pub id: String,
    pub spotify_id: Option<String>,
    pub name: String,
    pub dir_name: String,
    pub cover_path: Option<String>,
}

#[derive(Debug, Clone)]
pub struct TrackRow {
    pub id: String,
    pub spotify_id: Option<String>,
    pub title: String,
    pub artists: Vec<String>,
    pub album: Option<String>,
    pub duration_ms: Option<u32>,
    pub track_number: Option<u32>,
    pub job_status: String,
    pub removed_upstream: bool,
}

/// Result of diffing a fresh Spotify fetch against stored tracks.
#[derive(Debug, Clone, Default)]
pub struct TrackDiff {
    pub added: i64,
    pub reactivated: i64,
    pub removed: i64,
}

impl Database {
    pub fn open_or_create(app: &AppHandle) -> KyokuResult<Self> {
        let dir = app
            .path()
            .app_data_dir()
            .map_err(|e| crate::error::KyokuError::AppData(e.to_string()))?;
        std::fs::create_dir_all(&dir)?;
        let path = dir.join("kyoku.db");
        Self::open_at(&path)
    }

    pub fn open_at(path: &Path) -> KyokuResult<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(path)?;
        let db = Self { conn };
        db.migrate()?;
        Ok(db)
    }

    pub fn path_for_test(dir: &Path) -> PathBuf {
        dir.join("kyoku-test.db")
    }

    fn migrate(&self) -> KyokuResult<()> {
        self.conn.execute_batch(
            "
            PRAGMA journal_mode = WAL;
            PRAGMA foreign_keys = ON;

            CREATE TABLE IF NOT EXISTS settings (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS playlists (
                id TEXT PRIMARY KEY,
                spotify_id TEXT UNIQUE,
                name TEXT NOT NULL,
                dir_name TEXT NOT NULL UNIQUE,
                snapshot_id TEXT,
                cover_path TEXT,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS tracks (
                id TEXT PRIMARY KEY,
                playlist_id TEXT NOT NULL REFERENCES playlists(id) ON DELETE CASCADE,
                spotify_id TEXT,
                isrc TEXT,
                title TEXT NOT NULL,
                artists TEXT NOT NULL DEFAULT '[]',
                album TEXT,
                duration_ms INTEGER,
                track_number INTEGER,
                file_path TEXT,
                file_hash TEXT,
                match_score INTEGER,
                match_status TEXT NOT NULL DEFAULT 'pending',
                art_status TEXT NOT NULL DEFAULT 'pending',
                lyrics_status TEXT NOT NULL DEFAULT 'pending',
                job_status TEXT NOT NULL DEFAULT 'pending',
                last_error TEXT,
                attempts INTEGER NOT NULL DEFAULT 0,
                removed_upstream INTEGER NOT NULL DEFAULT 0,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_tracks_playlist ON tracks(playlist_id);
            CREATE UNIQUE INDEX IF NOT EXISTS idx_tracks_spotify_per_playlist
                ON tracks(playlist_id, spotify_id) WHERE spotify_id IS NOT NULL;
            CREATE INDEX IF NOT EXISTS idx_tracks_isrc ON tracks(isrc) WHERE isrc IS NOT NULL;
            CREATE INDEX IF NOT EXISTS idx_tracks_hash ON tracks(file_hash) WHERE file_hash IS NOT NULL;
            ",
        )?;
        Ok(())
    }

    pub fn get_setting(&self, key: &str) -> KyokuResult<Option<String>> {
        let mut stmt = self
            .conn
            .prepare("SELECT value FROM settings WHERE key = ?1")?;
        let mut rows = stmt.query(params![key])?;
        if let Some(row) = rows.next()? {
            let value: String = row.get(0)?;
            Ok(Some(value))
        } else {
            Ok(None)
        }
    }

    pub fn set_setting(&self, key: &str, value: &str) -> KyokuResult<()> {
        self.conn.execute(
            "INSERT INTO settings(key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    pub fn list_playlists(&self) -> KyokuResult<Vec<PlaylistRow>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, spotify_id, name, dir_name, cover_path
             FROM playlists ORDER BY updated_at DESC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(PlaylistRow {
                id: row.get(0)?,
                spotify_id: row.get(1)?,
                name: row.get(2)?,
                dir_name: row.get(3)?,
                cover_path: row.get(4)?,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn track_totals(&self) -> KyokuResult<(i64, i64)> {
        let total: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM tracks WHERE removed_upstream = 0",
            [],
            |row| row.get(0),
        )?;
        let done: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM tracks WHERE job_status = 'done' AND removed_upstream = 0",
            [],
            |row| row.get(0),
        )?;
        Ok((total, done))
    }

    /// Playlists that came from Spotify (have a spotify_id) — the only
    /// ones the periodic re-sync may touch.
    pub fn syncable_playlists(&self) -> KyokuResult<Vec<PlaylistRow>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, spotify_id, name, dir_name, cover_path FROM playlists
             WHERE spotify_id IS NOT NULL ORDER BY updated_at ASC",
        )?;
        let rows = stmt.query_map([], Self::row_from)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn playlist_track_totals(&self, playlist_id: &str) -> KyokuResult<(i64, i64)> {
        let total: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM tracks WHERE playlist_id = ?1 AND removed_upstream = 0",
            params![playlist_id],
            |row| row.get(0),
        )?;
        let done: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM tracks
             WHERE playlist_id = ?1 AND job_status = 'done' AND removed_upstream = 0",
            params![playlist_id],
            |row| row.get(0),
        )?;
        Ok((total, done))
    }

    // ---------- Phase 2: Spotify ingest ----------

    fn now_iso() -> String {
        chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
    }

    pub fn dir_names(&self) -> KyokuResult<Vec<String>> {
        let mut stmt = self.conn.prepare("SELECT dir_name FROM playlists")?;
        let rows = stmt.query_map([], |row| row.get(0))?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    fn row_from(row: &rusqlite::Row) -> rusqlite::Result<PlaylistRow> {
        Ok(PlaylistRow {
            id: row.get(0)?,
            spotify_id: row.get(1)?,
            name: row.get(2)?,
            dir_name: row.get(3)?,
            cover_path: row.get(4)?,
        })
    }

    /// Hard-delete a playlist row (tracks cascade via FK). Files on disk
    /// are handled by the caller per the user's delete-files choice.
    pub fn delete_playlist(&self, id: &str) -> KyokuResult<bool> {
        let n = self
            .conn
            .execute("DELETE FROM playlists WHERE id = ?1", params![id])?;
        Ok(n > 0)
    }

    pub fn find_playlist(&self, id: &str) -> KyokuResult<Option<PlaylistRow>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, spotify_id, name, dir_name, cover_path FROM playlists WHERE id = ?1",
        )?;
        let mut rows = stmt.query_map(params![id], Self::row_from)?;
        if let Some(row) = rows.next() {
            Ok(Some(row?))
        } else {
            Ok(None)
        }
    }

    pub fn find_playlist_by_spotify_id(&self, spotify_id: &str) -> KyokuResult<Option<PlaylistRow>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, spotify_id, name, dir_name, cover_path
             FROM playlists WHERE spotify_id = ?1",
        )?;
        let mut rows = stmt.query_map(params![spotify_id], Self::row_from)?;
        if let Some(row) = rows.next() {
            Ok(Some(row?))
        } else {
            Ok(None)
        }
    }

    pub fn insert_playlist(
        &self,
        spotify_id: &str,
        name: &str,
        dir_name: &str,
        cover_path: Option<&str>,
    ) -> KyokuResult<String> {
        let id = uuid::Uuid::new_v4().to_string();
        let now = Self::now_iso();
        self.conn.execute(
            "INSERT INTO playlists(id, spotify_id, name, dir_name, cover_path, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)",
            params![id, spotify_id, name, dir_name, cover_path, now],
        )?;
        Ok(id)
    }

    pub fn set_playlist_cover(&self, id: &str, cover_path: &str) -> KyokuResult<()> {
        let now = Self::now_iso();
        self.conn.execute(
            "UPDATE playlists SET cover_path = ?1, updated_at = ?2 WHERE id = ?3",
            params![cover_path, now, id],
        )?;
        Ok(())
    }

    pub fn update_playlist_meta(
        &self,
        id: &str,
        name: &str,
        snapshot_id: &str,
    ) -> KyokuResult<()> {
        let now = Self::now_iso();
        self.conn.execute(
            "UPDATE playlists SET name = ?1, snapshot_id = ?2, updated_at = ?3 WHERE id = ?4",
            params![name, snapshot_id, now, id],
        )?;
        Ok(())
    }

    fn track_row_from(row: &rusqlite::Row) -> rusqlite::Result<TrackRow> {
        let artists_json: String = row.get(3)?;
        let artists: Vec<String> = serde_json::from_str(&artists_json).unwrap_or_default();
        let removed: i64 = row.get(8)?;
        Ok(TrackRow {
            id: row.get(0)?,
            spotify_id: row.get(1)?,
            title: row.get(2)?,
            artists,
            album: row.get(4)?,
            duration_ms: row.get::<_, Option<i64>>(5)?.and_then(|v| u32::try_from(v).ok()),
            track_number: row.get::<_, Option<i64>>(6)?.and_then(|v| u32::try_from(v).ok()),
            job_status: row.get(7)?,
            removed_upstream: removed != 0,
        })
    }

    pub fn list_tracks(&self, playlist_id: &str) -> KyokuResult<Vec<TrackRow>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, spotify_id, title, artists, album, duration_ms, track_number,
                    job_status, removed_upstream
             FROM tracks WHERE playlist_id = ?1 ORDER BY track_number, title",
        )?;
        let rows = stmt.query_map(params![playlist_id], Self::track_row_from)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    /// Diff a fresh Spotify fetch against stored tracks.
    ///
    /// - New spotify_ids get inserted as `pending`.
    /// - Ids missing from the fetch that were previously active get flagged
    ///   `removed_upstream` (files stay on disk; never auto-delete).
    /// - Ids that reappear get reactivated without losing download state.
    pub fn sync_playlist_tracks(
        &self,
        playlist_id: &str,
        fetched: &[crate::spotify::FetchedTrack],
    ) -> KyokuResult<TrackDiff> {
        let existing = self.list_tracks(playlist_id)?;
        let mut known: std::collections::HashMap<String, &TrackRow> =
            std::collections::HashMap::new();
        for track in &existing {
            if let Some(id) = track.spotify_id.clone() {
                known.insert(id, track);
            }
        }

        let mut diff = TrackDiff::default();
        let now = Self::now_iso();

        for (index, track) in fetched.iter().enumerate() {
            let artists_json =
                serde_json::to_string(&track.artists).unwrap_or_else(|_| "[]".to_string());
            match known.get(&track.spotify_id) {
                Some(previous) => {
                    let was_removed = previous.removed_upstream;
                    self.conn.execute(
                        "UPDATE tracks SET title = ?1, artists = ?2, album = ?3,
                          duration_ms = ?4, track_number = ?5, isrc = ?6,
                          removed_upstream = 0, updated_at = ?7
                         WHERE playlist_id = ?8 AND spotify_id = ?9",
                        params![
                            track.title,
                            artists_json,
                            track.album,
                            track.duration_ms.map(i64::from),
                            Some(index as i64),
                            track.isrc,
                            now,
                            playlist_id,
                            track.spotify_id,
                        ],
                    )?;
                    if was_removed {
                        diff.reactivated += 1;
                    }
                }
                None => {
                    let id = uuid::Uuid::new_v4().to_string();
                    self.conn.execute(
                        "INSERT INTO tracks(id, playlist_id, spotify_id, isrc, title,
                          artists, album, duration_ms, track_number,
                          created_at, updated_at)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?10)",
                        params![
                            id,
                            playlist_id,
                            track.spotify_id,
                            track.isrc,
                            track.title,
                            artists_json,
                            track.album,
                            track.duration_ms.map(i64::from),
                            Some(index as i64),
                            now,
                        ],
                    )?;
                    diff.added += 1;
                }
            }
        }

        // Anything previously active but absent from this fetch is upstream-removed.
        // Files stay on disk; only the flag flips. Match by id to avoid touching
        // rows that were just inserted (their updated_at already equals now,
        // but they ARE in the fetch so the NOT IN clause excludes them anyway).
        let wanted_json = serde_json::to_string(
            &fetched.iter().map(|t| &t.spotify_id).collect::<Vec<_>>(),
        )
        .unwrap_or_else(|_| "[]".to_string());
        diff.removed += self.conn.execute(
            "UPDATE tracks SET removed_upstream = 1, updated_at = ?1
             WHERE playlist_id = ?2 AND removed_upstream = 0 AND spotify_id IS NOT NULL
             AND spotify_id NOT IN (SELECT value FROM json_each(?3))",
            params![now, playlist_id, wanted_json],
        )? as i64;

        Ok(diff)
    }

    // ---------- Phase 3: download engine ----------

    /// Lightweight snapshot of one track for the download queue.
    pub fn next_pending_track(
        &self,
        playlist_id: Option<&str>,
    ) -> KyokuResult<Option<PendingTrack>> {
        let mut sql = String::from(
            "SELECT t.id, t.playlist_id, t.spotify_id, t.isrc, t.title, t.artists,
                    t.album, t.duration_ms, t.track_number, t.attempts,
                    p.dir_name, t.file_path
             FROM tracks t JOIN playlists p ON p.id = t.playlist_id
             WHERE t.job_status IN ('pending','failed') AND t.removed_upstream = 0",
        );
        if playlist_id.is_some() {
            sql.push_str(" AND t.playlist_id = ?1");
        }
        sql.push_str(" ORDER BY t.attempts ASC, t.track_number LIMIT 1");

        let mut stmt = self.conn.prepare(&sql)?;
        let row = match playlist_id {
            Some(pid) => stmt.query_map(params![pid], PendingTrack::from_row)?.next(),
            None => stmt.query_map([], PendingTrack::from_row)?.next(),
        };
        match row {
            Some(r) => Ok(Some(r?)),
            None => Ok(None),
        }
    }

    pub fn pending_count(&self, playlist_id: Option<&str>) -> KyokuResult<i64> {
        let (sql, param): (String, Option<String>) = match playlist_id {
            Some(pid) => (
                "SELECT COUNT(*) FROM tracks WHERE job_status IN ('pending','failed')
                 AND removed_upstream = 0 AND playlist_id = ?1"
                    .to_string(),
                Some(pid.to_string()),
            ),
            None => (
                "SELECT COUNT(*) FROM tracks WHERE job_status IN ('pending','failed')
                 AND removed_upstream = 0"
                    .to_string(),
                None,
            ),
        };
        let count: i64 = match param {
            Some(pid) => self
                .conn
                .query_row(&sql, params![pid], |row| row.get(0))?,
            None => self.conn.query_row(&sql, [], |row| row.get(0))?,
        };
        Ok(count)
    }

    pub fn set_job_status(
        &self,
        track_id: &str,
        status: &str,
        error: Option<&str>,
    ) -> KyokuResult<()> {
        let now = Self::now_iso();
        self.conn.execute(
            "UPDATE tracks SET job_status = ?1, last_error = ?2,
              attempts = attempts + CASE WHEN ?1 IN ('downloading') THEN 1 ELSE 0 END,
              updated_at = ?3 WHERE id = ?4",
            params![status, error, now, track_id],
        )?;
        Ok(())
    }

    pub fn record_download_result(
        &self,
        track_id: &str,
        file_path: Option<&str>,
        file_hash: Option<&str>,
        match_score: Option<u8>,
        match_status: &str,
        art_status: Option<&str>,
        lyrics_status: Option<&str>,
    ) -> KyokuResult<()> {
        let now = Self::now_iso();
        self.conn.execute(
            "UPDATE tracks SET job_status = 'done', file_path = COALESCE(?1, file_path),
              file_hash = COALESCE(?2, file_hash), match_score = ?3,
              match_status = ?4,
              art_status = COALESCE(?5, art_status),
              lyrics_status = COALESCE(?6, lyrics_status),
              last_error = NULL, updated_at = ?7 WHERE id = ?8",
            params![
                file_path,
                file_hash,
                match_score.map(i64::from),
                match_status,
                art_status,
                lyrics_status,
                now,
                track_id
            ],
        )?;
        Ok(())
    }

    pub fn record_failure(&self, track_id: &str, error: &str) -> KyokuResult<()> {
        let now = Self::now_iso();
        self.conn.execute(
            "UPDATE tracks SET job_status = 'failed', last_error = ?1, updated_at = ?2
             WHERE id = ?3",
            params![error, now, track_id],
        )?;
        Ok(())
    }

    pub fn job_counts(&self) -> KyokuResult<JobCounts> {        let mut counts = JobCounts::default();
        let mut stmt = self.conn.prepare(
            "SELECT job_status, COUNT(*) FROM tracks
             WHERE removed_upstream = 0 GROUP BY job_status",
        )?;
        let rows = stmt.query_map([], |row| {
            let status: String = row.get(0)?;
            let count: i64 = row.get(1)?;
            Ok((status, count))
        })?;
        for row in rows {
            let (status, count) = row?;
            match status.as_str() {
                "pending" => counts.pending = count,
                "downloading" | "verifying" | "enriching" => counts.active += count,
                "done" => counts.done = count,
                "failed" => counts.failed = count,
                _ => {}
            }
        }
        Ok(counts)
    }

    /// Find another track's file with the same content hash (dedup).
    pub fn find_file_by_hash(&self, hash: &str, exclude_id: &str) -> KyokuResult<Option<String>> {
        let mut stmt = self.conn.prepare(
            "SELECT file_path FROM tracks
             WHERE file_hash = ?1 AND id != ?2 AND file_path IS NOT NULL LIMIT 1",
        )?;
        let mut rows = stmt.query_map(params![hash, exclude_id], |row| row.get(0))?;
        if let Some(row) = rows.next() {
            Ok(Some(row?))
        } else {
            Ok(None)
        }
    }

    /// Small escape hatch for one-off UPDATEs (retry-failed) without growing
    /// a bespoke method per query. Params are caller-supplied ToSql refs.
    pub fn conn_execute(&self, sql: &str, params: &[&dyn rusqlite::ToSql]) -> KyokuResult<usize> {
        Ok(self.conn.execute(sql, params)?)
    }

    // ---------- Phase 4: local playback + lyrics ----------

    /// Absolute on-disk path of a track's audio file, if downloaded.
    pub fn track_audio_path(&self, track_id: &str) -> KyokuResult<Option<String>> {
        let mut stmt = self
            .conn
            .prepare("SELECT file_path FROM tracks WHERE id = ?1")?;
        let mut rows = stmt.query_map(params![track_id], |row| row.get(0))?;
        if let Some(row) = rows.next() {
            Ok(row?)
        } else {
            Ok(None)
        }
    }

    /// Metadata the lyrics fetcher needs: identity + sidecar location.
    /// Returns None when the track id is unknown.
    pub fn track_lyrics_query(&self, track_id: &str) -> KyokuResult<Option<LyricsQuery>> {
        let mut stmt = self.conn.prepare(
            "SELECT title, artists, album, duration_ms, file_path
              FROM tracks WHERE id = ?1",
        )?;
        let mut rows = stmt.query_map(params![track_id], |row| {
            let artists_json: String = row.get(1)?;
            let artists: Vec<String> =
                serde_json::from_str(&artists_json).unwrap_or_default();
            Ok((
                row.get::<_, String>(0)?,
                artists,
                row.get::<_, Option<String>>(2)?,
                row.get::<_, Option<i64>>(3)?,
                row.get::<_, Option<String>>(4)?,
            ))
        })?;
        let Some(row) = rows.next() else {
            return Ok(None);
        };
        let (title, artists, album, duration_raw, file_path) = row?;
        let stem = file_path
            .as_deref()
            .and_then(|p| std::path::Path::new(p).file_stem())
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_string();
        Ok(Some(LyricsQuery {
            title,
            artists,
            album,
            duration_ms: duration_raw.and_then(|v| u32::try_from(v).ok()),
            stem,
        }))
    }

    /// Remember lyric lookup outcome: ok | fallback | missing | pending.
    /// Plain strings keep every writer (Rust + future migrations) trivially
    /// compatible with the column's CHECK-free TEXT storage.
    pub fn set_lyrics_status(&self, track_id: &str, status: &str) -> KyokuResult<()> {
        let now = Self::now_iso();
        self.conn.execute(
            "UPDATE tracks SET lyrics_status = ?1, updated_at = ?2 WHERE id = ?3",
            params![status, now, track_id],
        )?;
        Ok(())
    }
}

#[derive(Debug, Clone, Default)]
pub struct JobCounts {
    pub pending: i64,
    pub active: i64,
    pub done: i64,
    pub failed: i64,
}

/// Metadata the lyrics fetcher needs: identity + sidecar location.
#[derive(Debug, Clone)]
pub struct LyricsQuery {
    pub title: String,
    pub artists: Vec<String>,
    pub album: Option<String>,
    pub duration_ms: Option<u32>,
    pub stem: String,
}

#[derive(Debug, Clone)]
pub struct PendingTrack {
    pub id: String,
    pub playlist_id: String,
    pub spotify_id: Option<String>,
    pub isrc: Option<String>,
    pub title: String,
    pub artists: Vec<String>,
    pub album: Option<String>,
    pub duration_ms: Option<u32>,
    pub track_number: Option<u32>,
    pub attempts: u32,
    pub dir_name: String,
    pub file_path: Option<String>,
}

impl PendingTrack {
    fn from_row(row: &rusqlite::Row) -> rusqlite::Result<Self> {
        let artists_json: String = row.get(5)?;
        let artists: Vec<String> = serde_json::from_str(&artists_json).unwrap_or_default();
        Ok(PendingTrack {
            id: row.get(0)?,
            playlist_id: row.get(1)?,
            spotify_id: row.get(2)?,
            isrc: row.get(3)?,
            title: row.get(4)?,
            artists,
            album: row.get(6)?,
            duration_ms: row.get::<_, Option<i64>>(7)?.and_then(|v| u32::try_from(v).ok()),
            track_number: row.get::<_, Option<i64>>(8)?.and_then(|v| u32::try_from(v).ok()),
            attempts: row.get::<_, Option<i64>>(9)?.and_then(|v| u32::try_from(v).ok()).unwrap_or(0),
            dir_name: row.get(10)?,
            file_path: row.get(11)?,
        })
    }

    pub fn display_name(&self) -> String {
        format!("{} - {}", self.artists.join(", "), self.title)
    }
}
