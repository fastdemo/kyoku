use std::sync::Mutex;
use tauri::{Manager, State};

mod commands;
mod db;
mod downloads;
mod error;
mod lyrics;
mod models;
mod paths;
mod playback;
mod spotify;
mod tools;

use commands::download_cancel;
use commands::download_queue_state;
use commands::download_retry_failed;
use commands::delete_playlist;
use commands::download_start;
use commands::resync_playlist;
use commands::download_tools_status;
use commands::{
    get_library_overview, get_playlist_detail, get_settings,
    import_spotify_playlist, preview_spotify_playlist, set_library_root, set_setting,
};
use db::Database;
use error::KyokuError;
use lyrics::get_track_lyrics;
use playback::{audio_stream_url, serve_audio};

pub struct AppState {
    pub db: Mutex<Database>,
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_opener::init())
        .register_asynchronous_uri_scheme_protocol(playback::SCHEME, |ctx, request, responder| {
            let app = ctx.app_handle().clone();
            tauri::async_runtime::spawn(async move {
                responder.respond(serve_audio(&app, &request).await);
            });
        })
        .setup(|app| {
            let handle = app.handle().clone();
            let db = Database::open_or_create(&handle)?;
            app.manage(AppState { db: Mutex::new(db) });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_library_overview,
            get_playlist_detail,
            get_settings,
            import_spotify_playlist,
            preview_spotify_playlist,
            set_library_root,
            set_setting,
            delete_playlist,
            download_start,
            resync_playlist,
            download_cancel,
            download_queue_state,
            download_retry_failed,
            download_tools_status,
            audio_stream_url,
            get_track_lyrics,
        ])
        .run(tauri::generate_context!())
        .expect("error while running kyoku");
}

#[allow(dead_code)]
fn _state_use(_state: State<AppState>, _err: KyokuError) {}
