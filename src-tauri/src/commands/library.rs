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
                id: row.id,
                spotify_id: row.spotify_id,
                name: row.name,
                dir_name: row.dir_name,
                track_count: total,
                downloaded_count: done,
                cover_path: row.cover_path,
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
