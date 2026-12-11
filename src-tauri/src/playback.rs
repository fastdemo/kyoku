//! Local audio serving for the in-app player.
//!
//! The webview plays the user's own FLAC/MP3 files through a custom
//! `kyoku-audio://localhost/<token>` protocol with HTTP Range support,
//! so seeking is instant and no file bytes ever leave the machine.
//! `<token>` is URL-safe base64 of the absolute file path; every request
//! is re-validated to live under the configured library root.

use crate::error::{KyokuError, KyokuResult};
use crate::AppState;
use std::path::{Path, PathBuf};
use tauri::http::{header, Method, Request, Response, StatusCode};
use tauri::{AppHandle, Manager, State};

pub const SCHEME: &str = "kyoku-audio";

/// Largest single range chunk we serve (mirrors Tauri's asset protocol).
const MAX_RANGE_BYTES: u64 = 1024 * 1024;

fn err_response(status: StatusCode, message: &str) -> Response<Vec<u8>> {
    Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, "text/plain")
        .body(message.as_bytes().to_vec())
        .unwrap_or_else(|_| Response::builder().status(500).body(Vec::new()).unwrap())
}

fn library_root(app: &AppHandle) -> KyokuResult<PathBuf> {
    let state = app.state::<AppState>();
    let db = state.db.lock().map_err(|_| KyokuError::DbLocked)?;
    db.get_setting("library_root")?
        .map(PathBuf::from)
        .ok_or_else(|| KyokuError::Playback("Choose a library folder first.".to_string()))
}

fn mime_for(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_lowercase())
        .as_deref()
    {
        Some("flac") => "audio/flac",
        Some("mp3") => "audio/mpeg",
        Some("m4a") => "audio/mp4",
        Some("ogg") | Some("opus") => "audio/ogg",
        Some("wav") => "audio/wav",
        _ => "application/octet-stream",
    }
}

/// Parse a single `bytes=start-end` / `bytes=start-` / `bytes=-suffix`
/// range into an inclusive (start, end) pair clamped to `len`.
/// Multi-range requests are declined (single range only, like the
/// asset protocol's fast path).
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn parse_range(header_value: &str, len: u64) -> Option<(u64, u64)> {
    if len == 0 {
        return None;
    }
    let spec = header_value.strip_prefix("bytes=")?.trim();
    if spec.contains(',') {
        return None;
    }
    let (start_s, end_s) = spec.split_once('-')?;
    if start_s.trim().is_empty() {
        // Suffix range: last N bytes.
        let suffix: u64 = end_s.trim().parse().ok()?;
        if suffix == 0 {
            return None;
        }
        let start = len.saturating_sub(suffix);
        return Some((start, len - 1));
    }
    let start: u64 = start_s.trim().parse().ok()?;
    if start >= len {
        return None;
    }
    let mut end = if end_s.trim().is_empty() {
        len - 1
    } else {
        end_s.trim().parse::<u64>().ok()?.min(len - 1)
    };
    if end < start {
        return None;
    }
    // Cap the chunk so one seek never buffers the whole file.
    end = end.min(start.saturating_add(MAX_RANGE_BYTES - 1));
    Some((start, end))
}

async fn read_chunk(path: &Path, start: u64, nbytes: u64) -> std::io::Result<Vec<u8>> {
    use tokio::io::{AsyncReadExt, AsyncSeekExt};
    let mut file = tokio::fs::File::open(path).await?;
    file.seek(std::io::SeekFrom::Start(start)).await?;
    let mut buf = Vec::with_capacity(nbytes.min(8 * 1024 * 1024) as usize);
    file.take(nbytes).read_to_end(&mut buf).await?;
    Ok(buf)
}

/// Resolve `<token>` to a validated absolute path under the library root.
fn resolve_token(app: &AppHandle, token: &str) -> Result<PathBuf, Response<Vec<u8>>> {
    use base64::Engine;
    let raw = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(token)
        .map_err(|_| err_response(StatusCode::BAD_REQUEST, "bad audio token"))?;
    let rel = String::from_utf8(raw)
        .map_err(|_| err_response(StatusCode::BAD_REQUEST, "bad audio token"))?;
    if rel.is_empty() {
        return Err(err_response(StatusCode::BAD_REQUEST, "bad audio token"));
    }
    let root = library_root(app)
        .map_err(|e| err_response(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()))?;
    let root_canon = root
        .canonicalize()
        .map_err(|_| err_response(StatusCode::INTERNAL_SERVER_ERROR, "library folder unreadable"))?;
    let abs_canon = PathBuf::from(&rel).canonicalize().map_err(|_| {
        err_response(
            StatusCode::NOT_FOUND,
            "Audio file is gone — re-download it from Sync.",
        )
    })?;
    if !abs_canon.starts_with(&root_canon) {
        return Err(err_response(
            StatusCode::FORBIDDEN,
            "refused: file is outside the library",
        ));
    }
    Ok(abs_canon)
}

pub async fn serve_audio(app: &AppHandle, request: &Request<Vec<u8>>) -> Response<Vec<u8>> {
    let token = request.uri().path().trim_start_matches('/');
    let path = match resolve_token(app, token) {
        Ok(p) => p,
        Err(res) => return res,
    };

    let len = match tokio::fs::metadata(&path).await {
        Ok(m) => m.len(),
        Err(_) => {
            return err_response(
                StatusCode::NOT_FOUND,
                "Audio file is gone — re-download it from Sync.",
            );
        }
    };

    let base = Response::builder()
        .header(header::CONTENT_TYPE, mime_for(&path))
        .header(header::ACCEPT_RANGES, "bytes");

    if request.method() == Method::HEAD {
        return base
            .header(header::CONTENT_LENGTH, len)
            .body(Vec::new())
            .unwrap_or_else(|_| err_response(StatusCode::INTERNAL_SERVER_ERROR, "headers failed"));
    }

    if let Some(range_hdr) = request
        .headers()
        .get(header::RANGE)
        .and_then(|v| v.to_str().ok())
    {
        match parse_range(range_hdr, len) {
            Some((start, end)) => {
                let nbytes = end - start + 1;
                match read_chunk(&path, start, nbytes).await {
                    Ok(buf) => base
                        .header(
                            header::CONTENT_RANGE,
                            format!("bytes {}-{}/{}", start, end, len),
                        )
                        .header(header::CONTENT_LENGTH, nbytes)
                        .status(StatusCode::PARTIAL_CONTENT)
                        .body(buf)
                        .unwrap_or_else(|_| {
                            err_response(StatusCode::INTERNAL_SERVER_ERROR, "range failed")
                        }),
                    Err(e) => err_response(
                        StatusCode::INTERNAL_SERVER_ERROR,
                        &format!("could not read audio: {}", e),
                    ),
                }
            }
            None => Response::builder()
                .header(header::CONTENT_RANGE, format!("bytes */{}", len))
                .status(StatusCode::RANGE_NOT_SATISFIABLE)
                .body(Vec::new())
                .unwrap_or_else(|_| {
                    err_response(StatusCode::INTERNAL_SERVER_ERROR, "range failed")
                }),
        }
    } else {
        match tokio::fs::read(&path).await {
            Ok(buf) => base
                .header(header::CONTENT_LENGTH, buf.len())
                .body(buf)
                .unwrap_or_else(|_| {
                    err_response(StatusCode::INTERNAL_SERVER_ERROR, "read failed")
                }),
            Err(e) => err_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                &format!("could not read audio: {}", e),
            ),
        }
    }
}

/// Frontend entry point: turn a downloaded track into a playable
/// `kyoku-audio://` URL. Errors when the track has no file yet (still
/// queued) or the file went missing on disk.
#[tauri::command]
pub fn audio_stream_url(state: State<AppState>, track_id: String) -> KyokuResult<String> {
    use base64::Engine;
    let path = {
        let db = state.db.lock().map_err(|_| KyokuError::DbLocked)?;
        db.track_audio_path(&track_id)?
    };
    let Some(path) = path else {
        return Err(KyokuError::Playback(
            "This track hasn't downloaded yet — press Download in Sync first.".to_string(),
        ));
    };
    if !Path::new(&path).is_file() {
        return Err(KyokuError::Playback(
            "Audio file is gone — re-download it from Sync.".to_string(),
        ));
    }
    let token = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(path.as_bytes());
    Ok(format!("{}://localhost/{}", SCHEME, token))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_single_ranges() {
        assert_eq!(parse_range("bytes=0-499", 1000), Some((0, 499)));
        assert_eq!(parse_range("bytes=500-", 1000), Some((500, 999)));
        assert_eq!(parse_range("bytes=-200", 1000), Some((800, 999)));
        assert_eq!(parse_range("bytes=0-0", 1000), Some((0, 0)));
        // Unsatisfiable / malformed.
        assert_eq!(parse_range("bytes=2000-3000", 1000), None);
        assert_eq!(parse_range("bytes=0-499,500-999", 1000), None);
        assert_eq!(parse_range("items=0-10", 1000), None);
    }

    #[test]
    fn caps_range_chunk() {
        let (start, end) = parse_range("bytes=0-", 50 * 1024 * 1024).unwrap();
        assert_eq!(start, 0);
        assert_eq!(end, MAX_RANGE_BYTES - 1);
    }
}
