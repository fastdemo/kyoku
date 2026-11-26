use crate::spotify::{begin_login, disconnect, login_flow, FetchedPlaylist};
use crate::{db::Database, error::KyokuResult, spotify, AppState};
use serde::Serialize;
use std::path::PathBuf;
use tauri::State;

pub mod library;
pub mod settings;

pub use library::{get_library_overview, get_playlist_detail, PlaylistDetail, PlaylistSummary};
pub use settings::{get_settings, set_library_root, set_setting, AppSettings};

// ---------- Spotify auth ----------

/// One-shot PKCE login: opens the browser, waits for the loopback redirect,
/// exchanges the code, persists the refresh token, returns connection status.
#[tauri::command]
pub async fn spotify_login(app: tauri::AppHandle) -> KyokuResult<spotify::SpotifyStatus> {
    login_flow(app).await
}

#[tauri::command]
pub fn spotify_auth_url() -> KyokuResult<spotify::AuthUrl> {
    begin_login()
}

#[tauri::command]
pub async fn spotify_status() -> KyokuResult<spotify::SpotifyStatus> {
    spotify::status().await
}

#[tauri::command]
pub async fn disconnect_spotify() -> KyokuResult<spotify::SpotifyStatus> {
    disconnect().await?;
    spotify::status().await
}

/// Save the Spotify Client ID to the keychain (Settings screen). This is the
/// permanent home for the ID — the KYOKU_SPOTIFY_CLIENT_ID env var remains as
/// a dev fallback only.
#[tauri::command]
pub fn set_spotify_client_id(client_id: String) -> KyokuResult<bool> {
    spotify::store_client_id(&client_id)?;
    Ok(spotify::has_client_id())
}

/// Has a Spotify Client ID been saved (keychain) or provided (env)?
/// Separate name from the `has_client_id` helper so the command string
/// survives release-mode symbol merging.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ClientIdState {
    pub saved: bool,
}

/// Has a Spotify Client ID been saved (keychain) or provided (env)?
/// Returns a struct (not a bare bool) so the command has a distinct
/// serialization signature in release builds.
#[tauri::command]
pub fn spotify_client_id_state() -> KyokuResult<ClientIdState> {
    Ok(ClientIdState {
        saved: spotify::has_client_id(),
    })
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
