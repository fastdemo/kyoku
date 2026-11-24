use crate::AppState;
use serde::Serialize;
use std::path::PathBuf;
use tauri::State;

use crate::error::{KyokuError, KyokuResult};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    pub library_root: Option<String>,
    pub format: String,
    pub bitrate: String,
    pub auto_sync_enabled: bool,
    pub auto_sync_interval_minutes: i64,
    pub apple_music_playlist_prefix: String,
}

/// Built-in defaults for a fresh install. Max quality is the default.
fn default_settings() -> Vec<(String, String)> {
    vec![
        ("format".to_string(), "flac".to_string()),
        ("bitrate".to_string(), "lossless".to_string()),
        ("auto_sync_enabled".to_string(), "true".to_string()),
        ("auto_sync_interval_minutes".to_string(), "30".to_string()),
        (
            "apple_music_playlist_prefix".to_string(),
            "Kyoku".to_string(),
        ),
    ]
}

fn read_settings(db: &crate::db::Database) -> KyokuResult<AppSettings> {
    for (key, value) in default_settings() {
        if db.get_setting(&key)?.is_none() {
            db.set_setting(&key, &value)?;
        }
    }

    let get = |key: &str| -> String {
        db.get_setting(key)
            .unwrap_or(None)
            .unwrap_or_default()
    };
    let get_bool = |key: &str, fallback: bool| -> bool {
        db.get_setting(key)
            .map(|v| v.map(|s| s == "true").unwrap_or(fallback))
            .unwrap_or(fallback)
    };
    let get_int = |key: &str, fallback: i64| -> i64 {
        db.get_setting(key)
            .map(|v| {
                v.and_then(|s| s.parse::<i64>().ok())
                    .unwrap_or(fallback)
            })
            .unwrap_or(fallback)
    };

    Ok(AppSettings {
        library_root: db.get_setting("library_root")?,
        format: {
            let v = get("format");
            if v.is_empty() { "flac".to_string() } else { v }
        },
        bitrate: {
            let v = get("bitrate");
            if v.is_empty() {
                "lossless".to_string()
            } else {
                v
            }
        },
        auto_sync_enabled: get_bool("auto_sync_enabled", true),
        auto_sync_interval_minutes: get_int("auto_sync_interval_minutes", 30),
        apple_music_playlist_prefix: {
            let v = get("apple_music_playlist_prefix");
            if v.is_empty() { "Kyoku".to_string() } else { v }
        },
    })
}

fn sanitize_dir_name(name: &str) -> String {
    let cleaned = sanitize_filename::sanitize(name.trim());
    let collapsed: String = cleaned.chars().take(120).collect();
    if collapsed.trim().is_empty() {
        "Untitled Playlist".to_string()
    } else {
        collapsed
    }
}

#[tauri::command]
pub fn get_settings(state: State<AppState>) -> KyokuResult<AppSettings> {
    let db = state.db.lock().map_err(|_| KyokuError::DbLocked)?;
    read_settings(&db)
}

#[tauri::command]
pub fn set_setting(state: State<AppState>, key: String, value: String) -> KyokuResult<AppSettings> {
    const ALLOWED: &[&str] = &[
        "format",
        "bitrate",
        "auto_sync_enabled",
        "auto_sync_interval_minutes",
        "apple_music_playlist_prefix",
    ];
    if !ALLOWED.contains(&key.as_str()) {
        return Err(KyokuError::InvalidSetting(key));
    }
    let db = state.db.lock().map_err(|_| KyokuError::DbLocked)?;
    db.set_setting(&key, &value)?;
    read_settings(&db)
}

/// Validate + persist the Kyoku library root folder, then ensure it exists on disk.
#[tauri::command]
pub fn set_library_root(state: State<AppState>, path: String) -> KyokuResult<AppSettings> {
    let root = PathBuf::from(path.trim());
    if !root.is_absolute() {
        return Err(KyokuError::InvalidRoot(
            "Library folder must be an absolute path.".to_string(),
        ));
    }
    std::fs::create_dir_all(&root)?;
    let db = state.db.lock().map_err(|_| KyokuError::DbLocked)?;
    db.set_setting("library_root", &root.to_string_lossy())?;
    // Ensure the folder-name helper stays referenced so it cannot rot.
    let _ = sanitize_dir_name("example playlist name");
    read_settings(&db)
}
