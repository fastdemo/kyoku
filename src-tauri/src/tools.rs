use crate::error::{KyokuError, KyokuResult};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use tokio::process::Command as TokioCommand;

/// Bundled / system sidecar binaries Kyoku shells out to.
/// Resolution order: `KYOKU_<NAME>_BIN` env override → PATH lookup.
#[derive(Debug, Clone)]
pub struct Sidecars {
    pub spotdl: PathBuf,
    pub ytdlp: PathBuf,
    pub ffmpeg: PathBuf,
}

impl Sidecars {
    pub fn resolve() -> KyokuResult<Self> {
        Ok(Self {
            spotdl: find_binary("KYOKU_SPOTDL_BIN", "spotdl")?,
            ytdlp: find_binary("KYOKU_YTDLP_BIN", "yt-dlp")?,
            ffmpeg: find_binary("KYOKU_FFMPEG_BIN", "ffmpeg")?,
        })
    }

    /// Human-readable availability report for Settings → "Step 3 checks tools".
    /// (This is the owned copy — Phase 3's UI string. The AppState copy in
    ///  db.rs stays as the source of truth for persistence.)
    pub fn report(&self) -> Vec<ToolStatus> {
        vec![
            ToolStatus {
                name: "spotdl".to_string(),
                path: self.spotdl.display().to_string(),
                available: self.spotdl.exists(),
            },
            ToolStatus {
                name: "yt-dlp".to_string(),
                path: self.ytdlp.display().to_string(),
                available: self.ytdlp.exists(),
            },
            ToolStatus {
                name: "ffmpeg".to_string(),
                path: self.ffmpeg.display().to_string(),
                available: self.ffmpeg.exists(),
            },
        ]
    }
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolStatus {
    pub name: String,
    pub path: String,
    pub available: bool,
}

fn find_binary(env_key: &str, name: &str) -> KyokuResult<PathBuf> {
    if let Ok(custom) = std::env::var(env_key) {
        let path = PathBuf::from(custom.trim());
        if path.exists() {
            return Ok(path);
        }
    }
    which(name).ok_or_else(|| {
        KyokuError::ToolMissing(format!(
            "{} not found. Install it (brew install {}) or set {} to its path.",
            name,
            name.replace("yt-dlp", "yt-dlp").as_str(),
            env_key
        ))
    })
}

/// Minimal `which`: scan PATH for an executable file.
fn which(name: &str) -> Option<PathBuf> {
    let paths = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&paths) {
        let candidate = dir.join(name);
        if is_executable(&candidate) {
            return Some(candidate);
        }
        // macOS Homebrew sometimes installs `yt-dlp` with no extension only;
        // `.exe` check is a no-op here but keeps the helper portable.
        let with_exe = dir.join(format!("{}.exe", name));
        if is_executable(&with_exe) {
            return Some(with_exe);
        }
    }
    None
}

#[cfg(unix)]
fn is_executable(path: &Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::PermissionsExt;
    if !path.is_file() {
        return false;
    }
    // Use metadata mode bits — no libc import needed.
    std::fs::metadata(path)
        .map(|m| m.permissions().mode() & 0o111 != 0)
        .unwrap_or(false)
        && {
            // Silence unused-import on non-unix without cfg games.
            let _ = std::ffi::OsStr::from_bytes;
            true
        }
}

#[cfg(not(unix))]
fn is_executable(path: &Path) -> bool {
    path.is_file()
}

/// Run a sidecar with args in `cwd`, capturing combined output.
/// Returns (success, stdout+stderr tail). Never panics on missing output.
pub async fn run_sidecar(
    bin: &Path,
    args: &[String],
    cwd: &Path,
) -> KyokuResult<(bool, String)> {
    let mut child = TokioCommand::new(bin)
        .args(args)
        .current_dir(cwd)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| {
            KyokuError::Tool(format!(
                "failed to launch {}: {}",
                bin.display(),
                e
            ))
        })?;

    let output = child.wait_with_output().await.map_err(|e| {
        KyokuError::Tool(format!("error waiting on {}: {}", bin.display(), e))
    })?;

    let mut combined = String::from_utf8_lossy(&output.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&output.stderr);
    if !stderr.is_empty() {
        combined.push_str("\n--- stderr ---\n");
        combined.push_str(&stderr);
    }
    // Cap log tail so one pathological track can't blow up the DB row.
    const MAX_LOG: usize = 12_000;
    let tail = if combined.len() > MAX_LOG {
        format!("…(truncated)…\n{}", &combined[combined.len() - MAX_LOG..])
    } else {
        combined
    };
    Ok((output.status.success(), tail))
}

/// Best-match verification scoring: does the downloaded file sound like the
/// Spotify original? Returns 0-100 + a bucket.
///
/// - duration within 2s: +40, within 5s: +20
/// - ISRC match (when known on both sides): +30
/// - title/artist similarity: +20 scaled
/// - official-audio/official-video channel hints: +10 (yt-dlp metadata)
/// - live/cover/remix/karaoke penalty when Spotify title lacks the tag: -15
pub fn match_score(
    spotify_duration_ms: Option<u32>,
    file_duration_ms: Option<u32>,
    spotify_isrc: Option<&str>,
    file_isrc: Option<&str>,
    spotify_title: &str,
    spotify_artists: &[String],
    file_title: &str,
    file_uploader: Option<&str>,
) -> (u8, &'static str) {
    let mut score: i32 = 0;

    // Duration is the strongest signal spotdl-adjacent downloads offer.
    match (spotify_duration_ms, file_duration_ms) {
        (Some(want), Some(got)) => {
            let diff = want.abs_diff(got);
            if diff <= 2_000 {
                score += 40;
            } else if diff <= 5_000 {
                score += 20;
            }
        }
        _ => score += 10, // no data either way: small benefit of the doubt
    }

    // ISRC is near-decisive when both sides carry it.
    if let (Some(a), Some(b)) = (spotify_isrc, file_isrc) {
        if !a.is_empty()
            && !b.is_empty()
            && a.eq_ignore_ascii_case(b)
        {
            score += 30;
        }
    }

    // Normalized title + artist similarity.
    let want_title = normalize(spotify_title);
    let got_title = normalize(file_title);
    if !want_title.is_empty() && !got_title.is_empty() {
        if want_title == got_title {
            score += 20;
        } else if got_title.contains(&want_title) || want_title.contains(&got_title) {
            score += 14;
        } else {
            let overlap = word_overlap(&want_title, &got_title);
            score += (overlap * 20.0).round() as i32;
        }
    }
    let want_artist = spotify_artists
        .first()
        .map(|s| normalize(s))
        .unwrap_or_default();
    let haystack = format!("{} {}", normalize(file_title), normalize(file_uploader.unwrap_or("")));
    if !want_artist.is_empty() && haystack.contains(&want_artist) {
        score += 0; // artist already folded into title score; uploader check below
    }

    // Official channel hints.
    let uploader = normalize(file_uploader.unwrap_or(""));
    if uploader.contains("official")
        || uploader.contains("topic")
        || uploader.contains("records")
        || uploader.contains("music")
    {
        score += 10;
    }

    // Mismatch penalties: file claims a version Spotify doesn't list.
    let tag_penalty = |file: &str, want: &str| -> i32 {
        for tag in ["live", "cover", "remix", "karaoke", "sped up", "slowed", "8d"] {
            if file.contains(tag) && !want.contains(tag) {
                return -15;
            }
        }
        0
    };
    score += tag_penalty(&got_title, &want_title);

    let clamped = score.clamp(0, 100) as u8;
    let bucket = if clamped >= 75 {
        "matched"
    } else if clamped >= 50 {
        "needs_review"
    } else {
        "quarantined"
    };
    (clamped, bucket)
}

fn normalize(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn word_overlap(a: &str, b: &str) -> f32 {
    let a_words: std::collections::HashSet<&str> = a.split(' ').collect();
    let b_words: std::collections::HashSet<&str> = b.split(' ').collect();
    if a_words.is_empty() {
        return 0.0;
    }
    let common = a_words.intersection(&b_words).count() as f32;
    common / a_words.len() as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn perfect_match_scores_high() {
        let (score, bucket) = match_score(
            Some(200_000),
            Some(201_000),
            Some("USABC1234567"),
            Some("usabc1234567"),
            "Blinding Lights",
            &["The Weeknd".to_string()],
            "Blinding Lights",
            Some("TheWeekndVEVO"),
        );
        assert!(score >= 75, "score was {}", score);
        assert_eq!(bucket, "matched");
    }

    #[test]
    fn cover_version_gets_penalized() {
        let (score, _) = match_score(
            Some(200_000),
            Some(201_000),
            None,
            None,
            "Blinding Lights",
            &["The Weeknd".to_string()],
            "Blinding Lights (Cover)",
            Some("random fan"),
        );
        assert!(score < 75, "score was {}", score);
    }

    #[test]
    fn totally_wrong_track_quarantines() {
        let (score, bucket) = match_score(
            Some(200_000),
            Some(320_000),
            None,
            None,
            "Blinding Lights",
            &["The Weeknd".to_string()],
            "Free Bird Guitar Solo",
            Some("someone"),
        );
        assert!(score < 50, "score was {}", score);
        assert_eq!(bucket, "quarantined");
    }

    #[test]
    fn normalize_collapses_punctuation() {
        assert_eq!(normalize("Blinding  Lights (Official Video)"), "blinding lights official video");
    }
}
