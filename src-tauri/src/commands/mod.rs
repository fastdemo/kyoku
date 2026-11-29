use crate::spotify::FetchedPlaylist;
use crate::{db::Database, error::KyokuResult, spotify, AppState};
use serde::Serialize;
use std::path::PathBuf;
use tauri::{Manager, State};

pub mod library;
pub mod settings;

pub use library::{get_library_overview, get_playlist_detail};
pub use settings::{get_settings, set_library_root, set_setting};

// ---------- Public import (no login) ----------

// ---------- Playlist import ----------

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewResult {
    pub spotify_id: String,
    pub name: String,
    pub track_count: usize,
    pub dir_name: String,
    pub already_imported: bool,
    pub existing_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cover_url: Option<String>,
}

fn unique_dir_name(db: &Database, base: &str) -> KyokuResult<String> {
    let base = base.trim();
    let base = if base.is_empty() {
        "Untitled Playlist".to_string()
    } else {
        base.to_string()
    };
    let existing = db.dir_names()?;
    if !existing.iter().any(|d| d == &base) {
        return Ok(base);
    }
    for n in 2..1000 {
        let candidate = format!("{} {}", base, n);
        if !existing.iter().any(|d| d == &candidate) {
            return Ok(candidate);
        }
    }
    Err(crate::error::KyokuError::Spotify(
        "Could not find a free folder name.".to_string(),
    ))
}

/// Resolve a link to playlist metadata without touching the filesystem or DB.
#[tauri::command]
pub async fn preview_spotify_playlist(
    state: State<'_, AppState>,
    input: String,
) -> KyokuResult<PreviewResult> {
    let playlist_id = spotify::parse_playlist_id(&input)?;
    let fetched: FetchedPlaylist = spotify::fetch_playlist(&playlist_id).await?;
    let db = state.db.lock().map_err(|_| crate::error::KyokuError::DbLocked)?;
    let existing = db.find_playlist_by_spotify_id(&fetched.spotify_id)?;
    let sanitized = sanitize_filename::sanitize(fetched.name.trim());
    let dir_name = unique_dir_name(&db, &sanitized)?;
    Ok(PreviewResult {
        spotify_id: fetched.spotify_id.clone(),
        name: fetched.name,
        track_count: fetched.tracks.len(),
        dir_name,
        already_imported: existing.is_some(),
        existing_name: existing.map(|p| p.name),
        cover_url: fetched.cover_url,
    })
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportResult {
    pub playlist_id: String,
    pub dir_name: String,
    pub added: i64,
    pub reactivated: i64,
    pub removed: i64,
    pub total: i64,
}

/// Import a playlist: create its folder, store metadata, diff tracks.
/// No audio is downloaded yet — that is Phase 3.
#[tauri::command]
pub async fn import_spotify_playlist(
    state: State<'_, AppState>,
    input: String,
    dir_name: Option<String>,
) -> KyokuResult<ImportResult> {
    let playlist_id = spotify::parse_playlist_id(&input)?;
    let fetched: FetchedPlaylist = spotify::fetch_playlist(&playlist_id).await?;

    let (root, dir_name, existing_row): (PathBuf, String, Option<(String,)>) = {
        let db_guard = state.db.lock().map_err(|_| crate::error::KyokuError::DbLocked)?;
        let root = db_guard
            .get_setting("library_root")?
            .ok_or_else(|| {
                crate::error::KyokuError::InvalidRoot("Choose a library folder first.".to_string())
            })?;
        let root = PathBuf::from(root);

        let wanted = dir_name.unwrap_or_default();
        let base = if wanted.trim().is_empty() {
            sanitize_filename::sanitize(fetched.name.trim())
        } else {
            sanitize_filename::sanitize(wanted.trim())
        };
        let dir_name = unique_dir_name(&db_guard, &base)?;
        std::fs::create_dir_all(root.join(&dir_name))?;
        let existing = db_guard
            .find_playlist_by_spotify_id(&fetched.spotify_id)?
            .map(|row| row.id);
        (root, dir_name, existing.map(|id| (id,)))
    };

    // Artwork (network, lock-free): persist the fetched cover into the folder.
    let cover_rel: Option<String> = match download_playlist_cover(
        &root.join(&dir_name),
        &fetched.cover_url,
    )
    .await
    {
        Ok(rel) => rel,
        Err(e) => {
            eprintln!("[kyoku] cover fetch skipped: {}", e);
            None
        }
    };

    // If re-importing the same Spotify playlist, reuse its row instead of duplicating.
    let (playlist_row_id, diff, total) = {
        let db_guard = state.db.lock().map_err(|_| crate::error::KyokuError::DbLocked)?;
        let playlist_row_id = if let Some((existing_id,)) = existing_row {
            db_guard.update_playlist_meta(&existing_id, &fetched.name, &fetched.snapshot_id)?;
            if let Some(rel) = cover_rel.as_deref() {
                // New fetch wins; keep the on-disk file fresh.
                let _ = db_guard.set_playlist_cover(&existing_id, rel);
            }
            existing_id
        } else {
            db_guard.insert_playlist(
                &fetched.spotify_id,
                &fetched.name,
                &dir_name,
                cover_rel.as_deref(),
            )?
        };

        let diff = db_guard.sync_playlist_tracks(&playlist_row_id, &fetched.tracks)?;
        let total = db_guard.playlist_track_totals(&playlist_row_id)?.0;
        (playlist_row_id, diff, total)
    };

    Ok(ImportResult {
        playlist_id: playlist_row_id,
        dir_name,
        added: diff.added,
        reactivated: diff.reactivated,
        removed: diff.removed,
        total,
    })
}

/// Fetch a playlist cover into `<dir>/cover.jpg` (or keep the existing one
/// when the fetch yields nothing new). Returns the path RELATIVE to the
/// library root so the frontend can serve it via the local-file protocol.
async fn download_playlist_cover(
    playlist_dir: &std::path::Path,
    cover_url: &Option<String>,
) -> KyokuResult<Option<String>> {
    let Some(url) = cover_url.as_deref().filter(|u| !u.trim().is_empty()) else {
        return Ok(None);
    };
    let dest = playlist_dir.join("cover.jpg");
    if dest.exists() {
        // Already have art and the upstream URL is unchanged-hash-agnostic:
        // re-download only when missing. Cheap + offline-friendly.
        return Ok(Some("cover.jpg".to_string()));
    }
    let bytes = reqwest::Client::builder()
        .user_agent("Mozilla/5.0")
        .build()
        .map_err(|e| crate::error::KyokuError::Spotify(e.to_string()))?
        .get(url)
        .send()
        .await
        .map_err(|e| crate::error::KyokuError::Spotify(format!("cover fetch: {}", e)))?
        .bytes()
        .await
        .map_err(|e| crate::error::KyokuError::Spotify(format!("cover read: {}", e)))?;
    if bytes.len() < 1024 {
        return Err(crate::error::KyokuError::Spotify(
            "cover too small, skipping".to_string(),
        ));
    }
    std::fs::write(&dest, &bytes)?;
    Ok(Some("cover.jpg".to_string()))
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeleteResult {
    pub removed_files: bool,
}

/// Delete a playlist from the library. `files=true` also removes its folder
/// from disk (downloaded audio); `false` keeps files and only forgets the DB rows.
#[tauri::command]
pub async fn delete_playlist(
    state: State<'_, AppState>,
    playlist_id: String,
    files: bool,
) -> KyokuResult<DeleteResult> {
    let (dir_name, root) = {
        let db = state.db.lock().map_err(|_| crate::error::KyokuError::DbLocked)?;
        let row = db.find_playlist(&playlist_id)?.ok_or_else(|| {
            crate::error::KyokuError::Spotify("Playlist not found.".to_string())
        })?;
        let root = db
            .get_setting("library_root")?
            .map(PathBuf::from)
            .ok_or_else(|| {
                crate::error::KyokuError::InvalidRoot(
                    "Choose a library folder first.".to_string(),
                )
            })?;
        (row.dir_name, root)
    };
    let mut removed_files = false;
    if files {
        let dir = root.join(&dir_name);
        if dir.exists() {
            std::fs::remove_dir_all(&dir)?;
            removed_files = true;
        }
    }
    {
        let db = state.db.lock().map_err(|_| crate::error::KyokuError::DbLocked)?;
        db.delete_playlist(&playlist_id)?;
    }
    Ok(DeleteResult { removed_files })
}

// ---------- Phase 3: download queue ----------

#[tauri::command]
pub async fn download_start(app: tauri::AppHandle) -> KyokuResult<crate::downloads::QueueState> {
    let engine = crate::downloads::engine_for(&app);
    engine.start();
    download_queue_state(app).await
}

/// Ask the running pump to stop after the current track. Idempotent.
#[tauri::command]
pub async fn download_cancel(app: tauri::AppHandle) -> KyokuResult<crate::downloads::QueueState> {
    crate::downloads::engine_for(&app).request_cancel();
    download_queue_state(app).await
}

/// Periodic re-sync for ONE playlist: re-fetch public metadata, diff tracks,
/// refresh cover. Returns the same shape as import so the UI can reuse it.
/// Never deletes files; removed-upstream tracks are only flagged.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncResult {
    pub playlist_id: String,
    pub name: String,
    pub added: i64,
    pub reactivated: i64,
    pub removed: i64,
    pub total: i64,
}

#[tauri::command]
pub async fn resync_playlist(
    state: State<'_, AppState>,
    playlist_id: String,
) -> KyokuResult<SyncResult> {
    let (spotify_id, dir_name) = {
        let db = state.db.lock().map_err(|_| crate::error::KyokuError::DbLocked)?;
        let Some(row) = db.find_playlist(&playlist_id)? else {
            return Err(crate::error::KyokuError::Spotify(
                "Playlist not found.".to_string(),
            ));
        };
        let Some(sid) = row.spotify_id.clone() else {
            return Err(crate::error::KyokuError::Spotify(
                "Only Spotify playlists can be re-synced.".to_string(),
            ));
        };
        (sid, row.dir_name)
    };

    let fetched: FetchedPlaylist = spotify::fetch_playlist(&spotify_id).await?;

    let root: PathBuf = {
        let db = state.db.lock().map_err(|_| crate::error::KyokuError::DbLocked)?;
        db.get_setting("library_root")?
            .map(PathBuf::from)
            .ok_or_else(|| {
                crate::error::KyokuError::InvalidRoot(
                    "Choose a library folder first.".to_string(),
                )
            })?
    };
    std::fs::create_dir_all(root.join(&dir_name))?;

    let cover_rel = match download_playlist_cover(&root.join(&dir_name), &fetched.cover_url).await
    {
        Ok(rel) => rel,
        Err(e) => {
            eprintln!("[kyoku] re-sync cover skipped: {}", e);
            None
        }
    };

    let db = state.db.lock().map_err(|_| crate::error::KyokuError::DbLocked)?;
    db.update_playlist_meta(&playlist_id, &fetched.name, &fetched.snapshot_id)?;
    if let Some(rel) = cover_rel.as_deref() {
        let _ = db.set_playlist_cover(&playlist_id, rel);
    }
    let diff = db.sync_playlist_tracks(&playlist_id, &fetched.tracks)?;
    let total = db.playlist_track_totals(&playlist_id)?.0;
    Ok(SyncResult {
        playlist_id,
        name: fetched.name,
        added: diff.added,
        reactivated: diff.reactivated,
        removed: diff.removed,
        total,
    })
}

/// Snapshot of the queue without starting anything.
#[tauri::command]
pub async fn download_queue_state(
    app: tauri::AppHandle,
) -> KyokuResult<crate::downloads::QueueState> {
    let engine = crate::downloads::engine_for(&app);
    let state = app.state::<AppState>();
    let db = state.db.lock().map_err(|_| crate::error::KyokuError::DbLocked)?;
    let counts = db.job_counts()?;
    Ok(crate::downloads::QueueState {
        running: engine.is_running(),
        current: None,
        pending: counts.pending,
        active: counts.active,
        done: counts.done,
        failed: counts.failed,
    })
}

/// Reset failed tracks to pending so the pump picks them up. Returns count reset.
#[tauri::command]
pub async fn download_retry_failed(
    state: State<'_, AppState>,
    playlist_id: Option<String>,
) -> KyokuResult<i64> {
    let db = state.db.lock().map_err(|_| crate::error::KyokuError::DbLocked)?;
    let now = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
    let reset: i64 = match playlist_id {
        Some(pid) => db
            .conn_execute(
                "UPDATE tracks SET job_status = 'pending', last_error = NULL,
                 updated_at = ?1 WHERE job_status = 'failed' AND playlist_id = ?2",
                &[&now as &dyn rusqlite::ToSql, &pid],
            )? as i64,
        None => db
            .conn_execute(
                "UPDATE tracks SET job_status = 'pending', last_error = NULL,
                 updated_at = ?1 WHERE job_status = 'failed'",
                &[&now as &dyn rusqlite::ToSql],
            )? as i64,
    };
    Ok(reset)
}

/// Which sidecars resolve right now (Settings "checks tools" + Sync Center).
#[tauri::command]
pub fn download_tools_status() -> KyokuResult<Vec<crate::tools::ToolStatus>> {
    match crate::tools::Sidecars::resolve() {
        Ok(s) => Ok(s.report()),
        Err(_) => {
            // Even when nothing resolves, return per-tool availability so the
            // UI can show exactly what's missing instead of a single error.
            let probe = |env_key: &str, name: &str| {
                let from_managed = crate::tools::managed_bin_dir()
                    .ok()
                    .map(|d| d.join(name))
                    .filter(|p| p.exists());
                let from_env = std::env::var(env_key)
                    .ok()
                    .map(std::path::PathBuf::from)
                    .filter(|p| p.exists());
                let found_env = from_managed.or(from_env);
                let on_path = std::env::split_paths(
                    &std::env::var_os("PATH").unwrap_or_default(),
                )
                .map(|dir| dir.join(name))
                .find(|p| p.is_file());
                let found = found_env.or(on_path);
                crate::tools::ToolStatus {
                    name: name.to_string(),
                    path: found
                        .clone()
                        .map(|p| p.display().to_string())
                        .unwrap_or_else(|| format!("{} (not found)", name)),
                    available: found.is_some(),
                }
            };
            Ok(vec![
                probe("KYOKU_SPOTDL_BIN", "spotdl"),
                probe("KYOKU_YTDLP_BIN", "yt-dlp"),
                probe("KYOKU_FFMPEG_BIN", "ffmpeg"),
            ])
        }
    }
}
