use std::sync::Mutex;
use tauri::{Manager, State};

mod commands;
mod db;
mod downloads;
mod error;
mod models;
mod paths;
mod spotify;
mod tools;

use commands::download_cancel;
use commands::download_queue_state;
use commands::download_retry_failed;
use commands::download_start;
use commands::download_tools_status;
use commands::{
    disconnect_spotify, get_library_overview, get_playlist_detail, get_settings,
    import_spotify_playlist, preview_spotify_playlist,
    set_library_root, set_setting, spotify_login,
    spotify_status,
};
use commands::{set_spotify_client_id, spotify_client_id_state};
use commands::{spotify_manual_finish, spotify_manual_start};
use db::Database;
use error::KyokuError;

pub struct AppState {
    pub db: Mutex<Database>,
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_opener::init())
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
            spotify_login,
            spotify_status,
            disconnect_spotify,
            set_spotify_client_id,
            spotify_client_id_state,
            spotify_manual_start,
            spotify_manual_finish,
            download_start,
            download_cancel,
            download_queue_state,
            download_retry_failed,
            download_tools_status,
        ])
        .run(tauri::generate_context!())
        .expect("error while running kyoku");
}

#[allow(dead_code)]
fn _state_use(_state: State<AppState>, _err: KyokuError) {}
