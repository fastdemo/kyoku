use crate::{db::PlaylistRow, error::KyokuResult, AppState};
use serde::Serialize;
use tauri::State;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaylistSummary {
    pub id: String,
    pub spotify_id: Option<String>,
    pub name: String,
    pub dir_name: String,
    pub track_count: i64,
    pub downloaded_count: i64,
    pub cover_path: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryOverview {
    pub root: Option<String>,
    pub playlist_count: usize,
    pub track_count: i64,
    pub downloaded_count: i64,
    pub playlists: Vec<PlaylistSummary>,
}

#[tauri::command]
pub fn get_library_overview(state: State<AppState>) -> KyokuResult<LibraryOverview> {
    let db = state.db.lock().map_err(|_| crate::error::KyokuError::DbLocked)?;
    let root = db.get_setting("library_root")?;
    let playlist_rows: Vec<PlaylistRow> = db.list_playlists()?;
    let (track_count, downloaded_count) = db.track_totals()?;

    let playlists: Vec<PlaylistSummary> = playlist_rows
        .into_iter()
        .map(|row| {
            let (total, done) = db
                .playlist_track_totals(&row.id)
                .unwrap_or((0, 0));
            PlaylistSummary {
                id: row.id.clone(),
                spotify_id: row.spotify_id,
                name: row.name,
                dir_name: row.dir_name.clone(),
                track_count: total,
                downloaded_count: done,
                cover_path: cover_url(root.as_deref(), &row.dir_name, row.cover_path),
            }
        })
        .collect();

    Ok(LibraryOverview {
        root,
        playlist_count: playlists.len(),
        track_count,
        downloaded_count,
        playlists,
    })
}

/// Turn a stored relative cover path into a data URL the <img> tag can
/// render with zero extra permissions (no asset protocol, no new scopes).
fn cover_url(root: Option<&str>, dir_name: &str, rel: Option<String>) -> Option<String> {
    let rel = rel?;
    let root = root?;
    let abs = std::path::Path::new(root).join(dir_name).join(&rel);
    let bytes = std::fs::read(&abs).ok()?;
    if bytes.len() < 1024 {
        return None;
    }
    let mime = match abs
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_lowercase())
        .as_deref()
    {
        Some("png") => "image/png",
        Some("webp") => "image/webp",
        _ => "image/jpeg",
    };
    use base64::Engine;
    Some(format!(
        "data:{};base64,{}",
        mime,
        base64::engine::general_purpose::STANDARD.encode(&bytes)
    ))
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackItem {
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

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaylistDetail {
    pub id: String,
    pub spotify_id: Option<String>,
    pub name: String,
    pub dir_name: String,
    pub cover_path: Option<String>,
    pub tracks: Vec<TrackItem>,
}

#[tauri::command]
pub fn get_playlist_detail(
    state: State<AppState>,
    playlist_id: String,
) -> KyokuResult<Option<PlaylistDetail>> {
    let db = state.db.lock().map_err(|_| crate::error::KyokuError::DbLocked)?;
    let Some(row) = db.find_playlist(&playlist_id)? else {
        return Ok(None);
    };
    let tracks = db
        .list_tracks(&playlist_id)?
        .into_iter()
        .map(|t| TrackItem {
            id: t.id,
            spotify_id: t.spotify_id,
            title: t.title,
            artists: t.artists,
            album: t.album,
            duration_ms: t.duration_ms,
            track_number: t.track_number,
            job_status: t.job_status,
            removed_upstream: t.removed_upstream,
        })
        .collect();
    Ok(Some(PlaylistDetail {
        id: row.id,
        spotify_id: row.spotify_id,
        name: row.name,
        dir_name: row.dir_name,
        cover_path: row.cover_path,
        tracks,
    }))
}
