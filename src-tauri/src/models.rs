use serde::{Deserialize, Serialize};

/// One track as fetched from Spotify. Stored in SQLite after ingest.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpotifyTrack {
    pub spotify_id: String,
    pub isrc: Option<String>,
    pub title: String,
    pub artists: Vec<String>,
    pub album: Option<String>,
    pub album_art_url: Option<String>,
    pub duration_ms: Option<u32>,
    pub track_number: Option<u32>,
}

/// Persisted track record. Mirrors the `tracks` table.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackRecord {
    pub id: String,
    pub playlist_id: String,
    pub spotify_id: Option<String>,
    pub isrc: Option<String>,
    pub title: String,
    pub artists: Vec<String>,
    pub album: Option<String>,
    pub duration_ms: Option<u32>,
    pub track_number: Option<u32>,
    pub file_path: Option<String>,
    pub file_hash: Option<String>,
    pub match_score: Option<u8>,
    pub match_status: MatchStatus,
    pub art_status: EnrichmentStatus,
    pub lyrics_status: EnrichmentStatus,
    pub job_status: JobStatus,
    pub last_error: Option<String>,
    pub attempts: u32,
    pub removed_upstream: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MatchStatus {
    Pending,
    Matched,
    NeedsReview,
    Quarantined,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EnrichmentStatus {
    Pending,
    Ok,
    Fallback,
    Missing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum JobStatus {
    Pending,
    Downloading,
    Verifying,
    Enriching,
    Done,
    Failed,
}
