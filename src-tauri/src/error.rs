use serde::Serialize;
use thiserror::Error;

pub type KyokuResult<T> = Result<T, KyokuError>;

#[derive(Debug, Error)]
pub enum KyokuError {
    #[error("database error: {0}")]
    Db(#[from] rusqlite::Error),
    #[error("database is locked by another operation")]
    DbLocked,
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("invalid library folder: {0}")]
    InvalidRoot(String),
    #[error("unknown setting: {0}")]
    InvalidSetting(String),
    #[error("failed to resolve app data dir: {0}")]
    AppData(String),
    #[error("Spotify error: {0}")]
    Spotify(String),
    #[error("{0}")]
    SpotifyAuth(String),
    #[error("download tool error: {0}")]
    Tool(String),
    #[error("{0}")]
    ToolMissing(String),
    #[error("download job was cancelled")]
    Cancelled,
    #[error("lyrics error: {0}")]
    Lyrics(String),
    #[error("{0}")]
    Playback(String),
}

impl Serialize for KyokuError {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        serializer.serialize_str(&self.to_string())
    }
}
