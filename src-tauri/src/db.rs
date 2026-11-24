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
}
