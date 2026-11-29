use crate::db::{Database, PendingTrack};
use crate::error::{KyokuError, KyokuResult};
use crate::tools::{self, Sidecars};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{
    atomic::{AtomicBool, AtomicU64, Ordering},
    Arc, Mutex,
};
use tauri::{AppHandle, Emitter, Manager};

/// Phase 3 download engine: FIFO queue over `tracks` rows with
/// `job_status IN ('pending','failed')`, one track at a time (spotdl is
/// single-flight by design), progress + completion events to the frontend.
pub struct DownloadEngine {
    app: AppHandle,
    running: Arc<AtomicBool>,
    cancel: Arc<AtomicBool>,
    started_at_ms: Arc<AtomicU64>,
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QueueState {
    pub running: bool,
    pub current: Option<QueueTrack>,
    pub pending: i64,
    pub active: i64,
    pub done: i64,
    pub failed: i64,
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QueueTrack {
    pub id: String,
    pub playlist_id: String,
    pub title: String,
    pub artists: Vec<String>,
    pub attempt: u32,
    pub stage: String,
    pub log_tail: String,
}

impl DownloadEngine {
    pub fn new(app: AppHandle) -> Self {
        Self {
            app,
            running: Arc::new(AtomicBool::new(false)),
            cancel: Arc::new(AtomicBool::new(false)),
            started_at_ms: Arc::new(AtomicU64::new(0)),
        }
    }

    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::SeqCst)
    }

    pub fn request_cancel(&self) {
        self.cancel.store(true, Ordering::SeqCst);
    }

    fn with_db<T>(&self, f: impl FnOnce(&Database) -> KyokuResult<T>) -> KyokuResult<T> {
        let state = self.app.state::<crate::AppState>();
        let db = state.db.lock().map_err(|_| KyokuError::DbLocked)?;
        f(&db)
    }

    fn emit_download_error(&self, msg: &str) {
        let _ = self.app.emit("download-error", msg.to_string());
    }

    /// Resolve sidecars, auto-installing spotdl/yt-dlp/ffmpeg into the
    /// managed bin dir when absent. Progress goes to the queue event so the
    /// UI shows "installing spotdl…" instead of a bare failure.
    async fn ensure_sidecars(&self) -> KyokuResult<Sidecars> {
        for tool in ["spotdl", "yt-dlp", "ffmpeg"] {
            if crate::tools::Sidecars::resolve().is_ok() {
                break;
            }
            self.emit_download_error(&format!("Installing {} (first run)…", tool));
            if let Err(e) = crate::tools::ensure_tool(tool).await {
                return Err(KyokuError::Tool(format!(
                    "Auto-install of {} failed: {}. Install it manually: brew install {}",
                    tool, e, tool
                )));
            }
        }
        Sidecars::resolve()
    }

    fn emit_state(&self, current: Option<QueueTrack>) {
        let counts = self.with_db(|db| db.job_counts()).ok();
        if let Some(counts) = counts {
            let _ = self.app.emit(
                "download-queue",
                QueueState {
                    running: self.is_running(),
                    current,
                    pending: counts.pending,
                    active: counts.active,
                    done: counts.done,
                    failed: counts.failed,
                },
            );
        }
    }

    /// Start the pump in the background. No-op if already running.
    pub fn start(&self) {
        if self
            .running
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return;
        }
        self.cancel.store(false, Ordering::SeqCst);
        self.started_at_ms.store(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0),
            Ordering::SeqCst,
        );

        let app = self.app.clone();
        let running = self.running.clone();
        let cancel = self.cancel.clone();
        tauri::async_runtime::spawn(async move {
            let engine = DownloadEngine {
                app,
                running: running.clone(),
                cancel: cancel.clone(),
                started_at_ms: Arc::new(AtomicU64::new(0)),
            };
            engine.pump().await;
            running.store(false, Ordering::SeqCst);
        });
    }

    async fn pump(&self) {
        // Auto-install missing tools, then resolve. Emits progress so the
        // Sync Center narrates instead of failing with "not found".
        let sidecars = match self.ensure_sidecars().await {
            Ok(s) => s,
            Err(e) => {
                let _ = self.app.emit("download-error", e.to_string());
                self.emit_state(None);
                return;
            }
        };

        let root: PathBuf = match self.with_db(|db| {
            Ok(db.get_setting("library_root")?)
        }) {
            Ok(Some(r)) => PathBuf::from(r),
            _ => {
                let _ = self.app.emit(
                    "download-error",
                    "Choose a library folder first.".to_string(),
                );
                self.emit_state(None);
                return;
            }
        };
        let format: String = self
            .with_db(|db| Ok(db.get_setting("format")?))
            .ok()
            .flatten()
            .unwrap_or_else(|| "flac".to_string());

        loop {
            if self.cancel.load(Ordering::SeqCst) {
                self.emit_state(None);
                return;
            }
            let next: Option<PendingTrack> = self
                .with_db(|db| db.next_pending_track(None))
                .ok()
                .flatten();
            let Some(track) = next else {
                self.emit_state(None);
                return;
            };

            // Attempts >= 3 go straight to failed — the UI offers one-click retry.
            if track.attempts >= 3 {
                let _ = self.with_db(|db| {
                    db.record_failure(&track.id, "Gave up after 3 attempts. Retry from Sync.")
                });
                continue;
            }

            let current = QueueTrack {
                id: track.id.clone(),
                playlist_id: track.playlist_id.clone(),
                title: track.title.clone(),
                artists: track.artists.clone(),
                attempt: track.attempts + 1,
                stage: "downloading".to_string(),
                log_tail: String::new(),
            };
            self.emit_state(Some(current.clone()));

            match download_one(&self.app, &sidecars, &root, &format, &track).await {
                Ok(outcome) => {
                    let _ = self.with_db(|db| {
                        db.record_download_result(
                            &track.id,
                            outcome.file_path.as_deref(),
                            outcome.file_hash.as_deref(),
                            Some(outcome.score),
                            outcome.match_status,
                            outcome.art_status,
                            outcome.lyrics_status,
                        )
                    });
                }
                Err(KyokuError::Cancelled) => {
                    let _ = self
                        .with_db(|db| db.set_job_status(&track.id, "pending", None));
                    self.emit_state(None);
                    return;
                }
                Err(e) => {
                    let message = e.to_string();
                    let _ = self
                        .with_db(|db| db.record_failure(&track.id, &message));
                }
            }
            self.emit_state(None);
        }
    }
}

struct Outcome {
    file_path: Option<String>,
    file_hash: Option<String>,
    score: u8,
    match_status: &'static str,
    art_status: Option<&'static str>,
    lyrics_status: Option<&'static str>,
}

async fn download_one(
    app: &AppHandle,
    sidecars: &Sidecars,
    root: &Path,
    format: &str,
    track: &PendingTrack,
) -> KyokuResult<Outcome> {
    {
        let state = app.state::<crate::AppState>();
        let db = state.db.lock().map_err(|_| KyokuError::DbLocked)?;
        db.set_job_status(&track.id, "downloading", None)?;
    }

    let playlist_dir = root.join(&track.dir_name);
    std::fs::create_dir_all(&playlist_dir)?;
    let work_dir = playlist_dir.join(".kyoku-work");
    std::fs::create_dir_all(&work_dir)?;

    // spotdl query: ISRC is the most precise key, else artist - title.
    let query = if let Some(isrc) = track.isrc.as_deref().filter(|s| !s.is_empty()) {
        format!("isrc:{}", isrc)
    } else {
        track.display_name()
    };

    let ext = match format {
        "flac" => "flac",
        "opus" => "opus",
        _ => "mp3",
    };
    let bitrate_arg = match format {
        "mp3" => Some("320k"),
        _ => None,
    };

    let template = format!("{{artists}} - {{title}}.{ext}");
    let mut args: Vec<String> = vec![
        "download".to_string(),
        query.clone(),
        "--output".to_string(),
        work_dir.join(&template).to_string_lossy().into_owned(),
        "--format".to_string(),
        format.to_string(),
        "--threads".to_string(),
        "2".to_string(),
    ];
    if let Some(bitrate) = bitrate_arg {
        args.push("--bitrate".to_string());
        args.push(bitrate.to_string());
    }

    let pretty = |stage: &str, tail: &str| QueueTrack {
        id: track.id.clone(),
        playlist_id: track.playlist_id.clone(),
        title: track.title.clone(),
        artists: track.artists.clone(),
        attempt: track.attempts + 1,
        stage: stage.to_string(),
        log_tail: tail.chars().rev().take(400).collect::<String>().chars().rev().collect(),
    };
    let emit = |stage: &str, tail: &str| {
        let _ = app.emit(
                    "download-queue",
                    QueueState {
                        running: true,
                        current: Some(pretty(stage, tail)),
                        pending: 0,
                        active: 1,
                        done: 0,
                        failed: 0,
                    },
                );
    };

    emit("downloading", &format!("spotdl {}", query));
    let (ok, log) = tools::run_sidecar(&sidecars.spotdl, &args, &work_dir).await?;
    if !ok {
        // Strong fallback: retry once via yt-dlp direct search (mp3) so one
        // mirror outage doesn't poison the track. Still verified + scored.
        emit("downloading", "spotdl failed, trying yt-dlp fallback…");
        let fallback = ytdlp_fallback(sidecars, &work_dir, track).await;
        if fallback.is_none() {
            return Err(KyokuError::Tool(format!(
                "spotdl failed for {} — {}",
                track.display_name(),
                last_lines(&log, 6)
            )));
        }
    } else {
        emit("verifying", "spotdl done, verifying match…");
    }

    // Find the downloaded file (spotdl output template is deterministic but
    // filenames vary by sanitization — take the newest audio file).
    let downloaded = newest_audio(&work_dir)?.ok_or_else(|| {
        KyokuError::Tool(format!("spotdl produced no audio for {}", track.display_name()))
    })?;

    // Verify: duration via ffprobe-less parse (ffprobe ships with ffmpeg on
    // Homebrew), else fall back to file-size heuristic + title similarity.
    let file_secs = audio_duration_secs(&sidecars.ffmpeg, &downloaded).await;
    let (score, bucket) = tools::match_score(
        track.duration_ms,
        file_secs.map(|s| (s * 1000.0) as u32),
        track.isrc.as_deref(),
        None,
        &track.title,
        &track.artists,
        &file_stem(&downloaded),
        None,
    );
    let match_status: &'static str = bucket;

    // Cross-playlist duplicate check: same content hash already stored?
    let hash = file_xxhash(&downloaded).await.ok();
    let duplicate_of: Option<(String, String)> = hash.clone().and_then(|h| {
        let state = app.state::<crate::AppState>();
        let db = state.db.lock().ok()?;
        find_track_by_hash(&db, &h, &track.id)
            .ok()
            .flatten()
            .map(|dup| (h, dup))
    });
    if let Some((h, dup)) = duplicate_of {
        // Hard-link to the existing file instead of storing bytes twice,
        // then point this track at the canonical path.
        let _ = std::fs::remove_file(&downloaded);
        let canonical = PathBuf::from(dup);
        let dest = final_path(&playlist_dir, track, ext);
        let _ = std::fs::hard_link(&canonical, &dest);
        return Ok(Outcome {
            file_path: Some(dest.to_string_lossy().into_owned()),
            file_hash: Some(h),
            score,
            match_status,
            art_status: Some("ok"),
            lyrics_status: Some("pending"),
        });
    }

    // Move into place with the canonical name.
    let dest = final_path(&playlist_dir, track, ext);
    std::fs::rename(&downloaded, &dest).map_err(|e| {
        KyokuError::Tool(format!("could not move finished file: {}", e))
    })?;
    // Best-effort work-dir cleanup (keep quarantine-worthy logs in DB).
    let _ = std::fs::remove_dir_all(&work_dir);

    Ok(Outcome {
        file_path: Some(dest.to_string_lossy().into_owned()),
        file_hash: hash,
        score,
        match_status,
        art_status: Some("pending"),
        lyrics_status: Some("pending"),
    })
}

/// yt-dlp fallback: `ytsearch1:` → best audio → mp3. Returns the file on success.
async fn ytdlp_fallback(
    sidecars: &Sidecars,
    work_dir: &Path,
    track: &PendingTrack,
) -> Option<PathBuf> {
    let args = vec![
        format!("ytsearch1:{} audio", track.display_name()),
        "--format".to_string(),
        "bestaudio".to_string(),
        "--extract-audio".to_string(),
        "--audio-format".to_string(),
        "mp3".to_string(),
        "--output".to_string(),
        "%(title)s.%(ext)s".to_string(),
        "--no-playlist".to_string(),
    ];
    let owned: Vec<String> = args;
    let (ok, _) = tools::run_sidecar(&sidecars.ytdlp, &owned, work_dir).await.ok()?;
    if !ok {
        return None;
    }
    newest_audio(work_dir).ok().flatten()
}

fn file_stem(path: &Path) -> String {
    path.file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_string()
}

fn final_path(dir: &Path, track: &PendingTrack, ext: &str) -> PathBuf {
    let num = track.track_number.unwrap_or(0);
    let base = sanitize_filename::sanitize(format!(
        "{:02} - {}",
        num,
        track.display_name()
    ));
    let mut dest = dir.join(format!("{}.{}", base, ext));
    // Never overwrite: suffix on collision (re-downloads, same-name tracks).
    let mut n = 2;
    while dest.exists() {
        dest = dir.join(format!("{} ({}).{}", base, n, ext));
        n += 1;
        if n > 100 {
            break;
        }
    }
    dest
}

fn newest_audio(dir: &Path) -> KyokuResult<Option<PathBuf>> {
    let mut best: Option<(std::time::SystemTime, PathBuf)> = None;
    let entries = std::fs::read_dir(dir)?;
    for entry in entries.flatten() {
        let path = entry.path();
        let is_audio = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| matches!(e.to_lowercase().as_str(), "flac" | "mp3" | "opus" | "m4a" | "ogg" | "wav"))
            .unwrap_or(false);
        if !is_audio {
            continue;
        }
        let mtime = entry
            .metadata()
            .and_then(|m| m.modified())
            .unwrap_or(std::time::SystemTime::UNIX_EPOCH);
        if best.as_ref().map(|(t, _)| mtime > *t).unwrap_or(true) {
            best = Some((mtime, path));
        }
    }
    Ok(best.map(|(_, p)| p))
}

/// Duration in seconds via `ffmpeg -i` stderr parse (no ffprobe dependency).
async fn audio_duration_secs(ffmpeg: &Path, file: &Path) -> Option<f64> {
    let out = tokio::process::Command::new(ffmpeg)
        .arg("-hide_banner")
        .arg("-i")
        .arg(file)
        .output()
        .await
        .ok()?;
    let stderr = String::from_utf8_lossy(&out.stderr);
    // Looks like: Duration: 00:03:21.45
    let marker = "Duration: ";
    let start = stderr.find(marker)? + marker.len();
    let token: String = stderr[start..].chars().take(11).collect();
    let parts: Vec<&str> = token.split(':').collect();
    if parts.len() != 3 {
        return None;
    }
    let h: f64 = parts[0].parse().ok()?;
    let m: f64 = parts[1].parse().ok()?;
    let s: f64 = parts[2].parse().ok()?;
    Some(h * 3600.0 + m * 60.0 + s)
}

async fn file_xxhash(path: &Path) -> KyokuResult<String> {
    let bytes = tokio::fs::read(path).await?;
    Ok(format!("{:x}", xxhash_rust::xxh3::xxh3_64(&bytes)))
}

fn find_track_by_hash(
    db: &std::sync::MutexGuard<Database>,
    hash: &str,
    exclude_id: &str,
) -> KyokuResult<Option<String>> {
    db.find_file_by_hash(hash, exclude_id)
}

fn last_lines(log: &str, n: usize) -> String {
    log.lines().rev().take(n).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join(" | ")
}

/// Global engine handle: single-flight per app process.
static ENGINE: std::sync::OnceLock<Mutex<HashMap<String, Arc<DownloadEngine>>>> =
    std::sync::OnceLock::new();

fn engines() -> &'static Mutex<HashMap<String, Arc<DownloadEngine>>> {
    ENGINE.get_or_init(|| Mutex::new(HashMap::new()))
}

pub fn engine_for(app: &AppHandle) -> Arc<DownloadEngine> {
    let mut map = engines().lock().expect("engine map poisoned");
    map.entry("default".to_string())
        .or_insert_with(|| Arc::new(DownloadEngine::new(app.clone())))
        .clone()
}
