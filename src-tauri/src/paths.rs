use crate::error::KyokuResult;
use std::path::PathBuf;
use tauri::AppHandle;

/// Resolve the Kyoku library root from settings. `None` until onboarding completes.
pub fn library_root(_app: &AppHandle, configured: Option<String>) -> Option<PathBuf> {
    configured.map(PathBuf::from)
}

/// Default music-adjacent suggestion when the user has not picked a folder yet.
pub fn suggested_root() -> Option<PathBuf> {
    dirs::audio_dir().map(|dir| dir.join("Kyoku"))
}

/// App data dir (~/Library/Application Support/<bundle> on macOS),
/// resolved without needing an AppHandle so background token storage works.
pub fn app_data_dir() -> KyokuResult<PathBuf> {
    dirs::data_dir()
        .map(|d| d.join("dev.fastdemo.kyoku"))
        .ok_or_else(|| {
            crate::error::KyokuError::AppData("could not resolve app data dir".to_string())
        })
}
