use crate::spotify::{disconnect, login_flow, resolve_client_id, FetchedPlaylist};
use crate::{db::Database, error::KyokuResult, spotify, AppState};
use serde::Serialize;
use std::path::PathBuf;
use tauri::{Manager, State};

pub mod library;
pub mod settings;

pub use library::{get_library_overview, get_playlist_detail, PlaylistDetail, PlaylistSummary};
pub use settings::{get_settings, set_library_root, set_setting, AppSettings};

// ---------- Spotify auth ----------

/// Read the Client ID from settings (SQLite) — the only stored source.
/// Env var remains as a dev fallback inside `resolve_client_id`.
fn configured_id(state: &State<'_, AppState>) -> KyokuResult<Option<String>> {
    let db = state.db.lock().map_err(|_| crate::error::KyokuError::DbLocked)?;
    Ok(db.get_setting("spotify_client_id")?)
}

/// One-shot PKCE login: opens the browser, waits for the loopback redirect,
/// exchanges the code, persists the refresh token, returns connection status.
#[tauri::command]
pub async fn spotify_login(app: tauri::AppHandle) -> KyokuResult<spotify::SpotifyStatus> {
    // Client ID read WITHOUT holding the DB mutex across the 3-minute login:
    // snapshot the value, drop the lock, then run the browser flow lock-free.
    let configured: Option<String> = {
        let state = app.state::<AppState>();
        let db = state.db.lock().map_err(|_| crate::error::KyokuError::DbLocked)?;
        db.get_setting("spotify_client_id")?
    };
    login_flow(app, configured).await
}

#[tauri::command]
pub async fn spotify_status(app: tauri::AppHandle) -> KyokuResult<spotify::SpotifyStatus> {
    let configured: Option<String> = {
        let state = app.state::<AppState>();
        let db = state.db.lock().map_err(|_| crate::error::KyokuError::DbLocked)?;
        db.get_setting("spotify_client_id")?
    };
    let client_id = resolve_client_id(configured)?;
    spotify::status(&client_id).await
}

#[tauri::command]
pub async fn disconnect_spotify(app: tauri::AppHandle) -> KyokuResult<spotify::SpotifyStatus> {
    disconnect().await?;
    let configured: Option<String> = {
        let state = app.state::<AppState>();
        let db = state.db.lock().map_err(|_| crate::error::KyokuError::DbLocked)?;
        db.get_setting("spotify_client_id")?
    };
    let client_id = resolve_client_id(configured)?;
    spotify::status(&client_id).await
}

/// Save the Spotify Client ID to settings (SQLite). The Client ID is not a
/// secret — it appears in plain sight in every Spotify login URL — so it
/// lives next to the other settings, never in the repo, never in keychain.
#[tauri::command]
pub fn set_spotify_client_id(
    state: State<'_, AppState>,
    client_id: String,
) -> KyokuResult<bool> {
    let normalized = spotify::normalize_client_id(&client_id)?;
    let db = state.db.lock().map_err(|_| crate::error::KyokuError::DbLocked)?;
    db.set_setting("spotify_client_id", &normalized)?;
    // Verify the write read back before reporting success — no silent saves.
    let saved = db
        .get_setting("spotify_client_id")?
        .map(|s| !s.trim().is_empty())
        .unwrap_or(false);
    if !saved {
        return Err(crate::error::KyokuError::Spotify(
            "Could not save the Client ID. Try again.".to_string(),
        ));
    }
    Ok(true)
}

/// Manual login step 1: open Spotify without the loopback server.
#[tauri::command]
pub async fn spotify_manual_start(
    app: tauri::AppHandle,
) -> KyokuResult<spotify::AuthUrl> {
    let configured: Option<String> = {
        let state = app.state::<AppState>();
        let db = state.db.lock().map_err(|_| crate::error::KyokuError::DbLocked)?;
        db.get_setting("spotify_client_id")?
    };
    spotify::manual_start(configured)
}

/// Manual login step 2: finish using the URL the user pasted from the
/// browser address bar (or the `code=…&state=…` part of it).
#[tauri::command]
pub async fn spotify_manual_finish(
    app: tauri::AppHandle,
    pasted: String,
) -> KyokuResult<spotify::SpotifyStatus> {
    let configured: Option<String> = {
        let state = app.state::<AppState>();
        let db = state.db.lock().map_err(|_| crate::error::KyokuError::DbLocked)?;
        db.get_setting("spotify_client_id")?
    };
    spotify::manual_finish(&app, configured, pasted).await
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ClientIdState {
    pub saved: bool,
    pub hint: String,
}

/// Is a Spotify Client ID stored (or provided via env)? `hint` shows the
/// last 4 characters so the user can confirm which ID is active.
#[tauri::command]
pub fn spotify_client_id_state(
    state: State<'_, AppState>,
) -> KyokuResult<ClientIdState> {
    let configured = configured_id(&state)?;
    match resolve_client_id(configured) {
        Ok(id) => {
            let tail: String = id.chars().rev().take(4).collect::<String>().chars().rev().collect();
            Ok(ClientIdState {
                saved: true,
                hint: format!("…{}", tail),
            })
        }
        Err(_) => Ok(ClientIdState {
            saved: false,
            hint: String::new(),
        }),
    }
}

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
    let configured = configured_id(&state)?;
    let playlist_id = spotify::parse_playlist_id(&input)?;
    let fetched: FetchedPlaylist = spotify::fetch_playlist(configured, &playlist_id).await?;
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
    let configured = configured_id(&state)?;
    let playlist_id = spotify::parse_playlist_id(&input)?;
    let fetched: FetchedPlaylist = spotify::fetch_playlist(configured, &playlist_id).await?;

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

    // If re-importing the same Spotify playlist, reuse its row instead of duplicating.
    let playlist_row_id = if let Some(existing) =
        db_guard.find_playlist_by_spotify_id(&fetched.spotify_id)?
    {
        db_guard.update_playlist_meta(&existing.id, &fetched.name, &fetched.snapshot_id)?;
        existing.id
    } else {
        db_guard.insert_playlist(&fetched.spotify_id, &fetched.name, &dir_name)?
    };

    let diff = db_guard.sync_playlist_tracks(&playlist_row_id, &fetched.tracks)?;
    let total = db_guard.playlist_track_totals(&playlist_row_id)?.0;

    Ok(ImportResult {
        playlist_id: playlist_row_id,
        dir_name,
        added: diff.added,
        reactivated: diff.reactivated,
        removed: diff.removed,
        total,
    })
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
                let from_env = std::env::var(env_key)
                    .ok()
                    .map(std::path::PathBuf::from)
                    .filter(|p| p.exists());
                let on_path = std::env::split_paths(
                    &std::env::var_os("PATH").unwrap_or_default(),
                )
                .map(|dir| dir.join(name))
                .find(|p| p.is_file());
                let found = from_env.or(on_path);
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
