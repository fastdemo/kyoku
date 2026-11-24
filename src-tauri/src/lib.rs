use std::sync::Mutex;
use tauri::{Manager, State};

mod commands;
mod db;
mod error;
mod models;
mod paths;

use commands::{get_library_overview, get_settings, set_library_root, set_setting};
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
            get_settings,
            set_library_root,
            set_setting,
        ])
        .run(tauri::generate_context!())
        .expect("error while running kyoku");
}

#[allow(dead_code)]
fn _state_use(_state: State<AppState>, _err: KyokuError) {}
