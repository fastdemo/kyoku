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
