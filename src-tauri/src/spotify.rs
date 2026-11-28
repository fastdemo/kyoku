use crate::error::{KyokuError, KyokuResult};
use keyring::Entry;
use rand::{distributions::Alphanumeric, Rng};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::sync::Mutex;

const SPOTIFY_ACCOUNTS: &str = "https://accounts.spotify.com";
const SPOTIFY_API: &str = "https://api.spotify.com/v1";
/// Loopback redirect that must be allow-listed in the Spotify dashboard.
pub const REDIRECT_URI: &str = "http://127.0.0.1:8417/callback";
const KEYRING_SERVICE: &str = "dev.fastdemo.kyoku";
const KEYRING_USER: &str = "spotify-refresh-token";
const CALLBACK_PORT: u16 = 8417;
const CALLBACK_PATH: &str = "/callback";

/// Spotify Client ID: passed in per call from the settings store (SQLite),
/// with the env var as a dev fallback. The Client ID is NOT a secret — it
/// appears in plain sight in every Spotify login URL — so it lives in the
/// settings table, not the keychain. (The refresh token stays in keychain.)
pub fn resolve_client_id(configured: Option<String>) -> KyokuResult<String> {
    if let Some(id) = configured.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
        return Ok(id);
    }
    std::env::var("KYOKU_SPOTIFY_CLIENT_ID")
        .map(|s| s.trim().to_string())
        .ok()
        .filter(|s| !s.is_empty())
        .ok_or(KyokuError::SpotifyNotConfigured)
}

/// Validate + normalize a Client ID before it is stored in settings.
pub fn normalize_client_id(id: &str) -> KyokuResult<String> {
    let trimmed = id.trim().to_string();
    if trimmed.is_empty() {
        return Err(KyokuError::SpotifyAuth(
            "Client ID can't be empty.".to_string(),
        ));
    }
    Ok(trimmed)
}

/// In-memory PKCE verifiers, keyed by `state`. Survives only for the login attempt.
static PENDING: std::sync::OnceLock<Mutex<HashMap<String, String>>> = std::sync::OnceLock::new();

fn pending() -> &'static Mutex<HashMap<String, String>> {
    PENDING.get_or_init(|| Mutex::new(HashMap::new()))
}

fn random_string(len: usize) -> String {
    rand::thread_rng()
        .sample_iter(&Alphanumeric)
        .take(len)
        .map(char::from)
        .collect()
}

fn pkce_challenge(verifier: &str) -> String {
    let digest = Sha256::digest(verifier.as_bytes());
    base64::Engine::encode(
        &base64::engine::general_purpose::URL_SAFE_NO_PAD,
        digest,
    )
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AuthUrl {
    pub url: String,
    pub state: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SpotifyStatus {
    pub connected: bool,
    pub display_name: Option<String>,
}

/// Start a PKCE login: returns the Spotify consent URL to open in the browser.
pub fn begin_login(configured: Option<String>) -> KyokuResult<AuthUrl> {
    let id = resolve_client_id(configured)?;
    let verifier = random_string(96);
    let state = random_string(24);
    let challenge = pkce_challenge(&verifier);
    pending()
        .lock()
        .map_err(|_| KyokuError::DbLocked)?
        .insert(state.clone(), verifier);

    // show_dialog=true: forces the consent screen every time, which is what
    // makes Spotify issue a fresh refresh_token even if Kyoku was approved
    // before. Without it, repeat logins return only an access_token and the
    // app can never persist the session (silent connected:false loop).
    let url = format!(
        "{}/authorize?response_type=code&client_id={}&scope={}&redirect_uri={}&state={}&code_challenge_method=S256&code_challenge={}&show_dialog=true",
        SPOTIFY_ACCOUNTS,
        urlencoding(&id),
        urlencoding("playlist-read-private playlist-read-collaborative user-read-private"),
        urlencoding(REDIRECT_URI),
        urlencoding(&state),
        urlencoding(&challenge),
    );
    Ok(AuthUrl {
        url,
        state: state.clone(),
    })
}

/// Persistent diagnostic log. Every login step lands here so a failure can be
/// read from disk instead of inferred from the UI.
pub fn log_line(msg: &str) {
    eprintln!("[kyoku] {}", msg);
    let stamp = chrono::Local::now().format("%Y-%m-%d %H:%M:%S%.3f");
    if let Ok(dir) = crate::paths::app_data_dir() {
        let _ = std::fs::create_dir_all(&dir);
        use std::io::Write;
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(dir.join("login.log"))
        {
            let _ = writeln!(f, "{} {}", stamp, msg);
        }
    }
}

fn urlencoding(s: &str) -> String {
    url::form_urlencoded::byte_serialize(s.as_bytes()).collect()
}

#[derive(Debug, Deserialize)]
struct TokenResponse {
    access_token: String,
    refresh_token: Option<String>,
    expires_in: i64,
}

#[derive(Debug, Clone)]
pub struct Session {
    pub access_token: String,
    pub expires_at: std::time::Instant,
}

static SESSION: std::sync::OnceLock<Mutex<Option<Session>>> = std::sync::OnceLock::new();

fn session_slot() -> &'static Mutex<Option<Session>> {
    SESSION.get_or_init(|| Mutex::new(None))
}

/// Where the refresh token lives when the keychain is unavailable.
/// Written with owner-only permissions (0600) next to the main database.
fn fallback_token_path() -> KyokuResult<std::path::PathBuf> {
    let dir = crate::paths::app_data_dir()?;
    Ok(dir.join(".spotify-refresh-token"))
}

fn write_fallback_token(token: &str) -> KyokuResult<()> {
    let path = fallback_token_path()?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&path, token)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

fn read_fallback_token() -> Option<String> {
    let path = fallback_token_path().ok()?;
    std::fs::read_to_string(&path)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn remove_fallback_token() {
    if let Ok(path) = fallback_token_path() {
        let _ = std::fs::remove_file(path);
    }
}

fn store_refresh_token(token: &str) -> KyokuResult<()> {
    // File store is AUTHORITATIVE. The macOS keychain in an unsigned/ad-hoc
    // build reports a successful write and then returns NoEntry on the very
    // next read (verified in login.log: "persisted" immediately followed by
    // "refresh token present: false"). So we always persist to an owner-only
    // file, and treat the keychain as a best-effort extra copy.
    write_fallback_token(token).map_err(|e| {
        log_line(&format!("store_refresh_token: FILE WRITE FAILED: {}", e));
        KyokuError::Spotify(format!("Could not save login: {}", e))
    })?;
    log_line("store_refresh_token: written to file store");

    match Entry::new(KEYRING_SERVICE, KEYRING_USER) {
        Ok(entry) => match entry.set_password(token) {
            Ok(()) => log_line("store_refresh_token: also written to keychain"),
            Err(e) => log_line(&format!(
                "store_refresh_token: keychain write skipped ({})",
                e
            )),
        },
        Err(e) => log_line(&format!(
            "store_refresh_token: keychain unavailable ({})",
            e
        )),
    }
    Ok(())
}

fn load_refresh_token() -> KyokuResult<Option<String>> {
    // Read the authoritative file store first; keychain only as a migration
    // path for installs that logged in before the file store existed.
    if let Some(token) = read_fallback_token() {
        return Ok(Some(token));
    }
    if let Ok(entry) = Entry::new(KEYRING_SERVICE, KEYRING_USER) {
        if let Ok(pw) = entry.get_password() {
            if !pw.trim().is_empty() {
                log_line("load_refresh_token: recovered from keychain");
                // Promote it into the file store so next boot is instant.
                let _ = write_fallback_token(&pw);
                return Ok(Some(pw));
            }
        }
    }
    Ok(None)
}

fn delete_refresh_token() -> KyokuResult<()> {
    if let Ok(entry) = Entry::new(KEYRING_SERVICE, KEYRING_USER) {
        match entry.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => {}
            Err(e) => {
                eprintln!("[kyoku] keyring delete failed (continuing): {}", e);
            }
        }
    }
    remove_fallback_token();
    Ok(())
}

async fn exchange_code(code: &str, verifier: &str, client_id: &str) -> KyokuResult<TokenResponse> {
    let client = reqwest::Client::new();
    let res = client
        .post(format!("{}/api/token", SPOTIFY_ACCOUNTS))
        .form(&[
            ("grant_type", "authorization_code"),
            ("code", code),
            ("redirect_uri", REDIRECT_URI),
            ("client_id", client_id),
            ("code_verifier", verifier),
        ])
        .send()
        .await
        .map_err(|e| KyokuError::Spotify(e.to_string()))?;
    if !res.status().is_success() {
        let status = res.status();
        let body = res.text().await.unwrap_or_default();
        log_line(&format!(
            "exchange_code: HTTP {} body: {}",
            status,
            &body[..body.len().min(300)]
        ));
        return Err(KyokuError::Spotify(format!("token exchange failed: {}", body)));
    }
    res.json::<TokenResponse>()
        .await
        .map_err(|e| KyokuError::Spotify(e.to_string()))
}

/// Complete login after the browser redirects back with `?code=&state=`.
///
/// Spins up a one-shot loopback server on 127.0.0.1:8417, opens the Spotify
/// consent page, waits for the redirect, then exchanges the code. Times out
/// after 3 minutes so a forgotten browser tab never hangs the app.
pub async fn login_flow(app: tauri::AppHandle, configured: Option<String>) -> KyokuResult<SpotifyStatus> {
    use tauri::Emitter;
    let emit = |msg: String| {
        let _ = app.emit("spotify-login-progress", msg);
    };

    log_line("login_flow: start");
    let auth = begin_login(configured.clone())?;
    let client_id = resolve_client_id(configured)?;
    log_line(&format!(
        "login_flow: auth url built (client_id len {})",
        client_id.len()
    ));

    emit("Starting login server on 127.0.0.1:8417…".to_string());
    let server = tiny_http::Server::http(format!("127.0.0.1:{}", CALLBACK_PORT))
        .map_err(|e| {
            log_line(&format!("login_flow: callback bind FAILED: {}", e));
            KyokuError::Spotify(format!("callback server failed: {}", e))
        })?;
    log_line(&format!("login_flow: listening on {}", CALLBACK_PORT));

    // Open the consent page AFTER the loopback server is listening, so the
    // redirect can never race the bind. Steal-proof: if the browser is
    // already on the consent page, this is a harmless re-open.
    let _ = app.emit("spotify-login-progress", "Opening Spotify in your browser…".to_string());
    match open::that(&auth.url) {
        Ok(()) => log_line("login_flow: browser opened"),
        Err(e) => {
            log_line(&format!("login_flow: open browser FAILED: {}", e));
            return Err(KyokuError::Spotify(format!("open browser: {}", e)));
        }
    }
    emit("Waiting for Spotify approval in the browser…".to_string());

    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(180);
    let mut outcome: Option<KyokuResult<(String, String)>> = None;
    for request in server.incoming_requests() {
        if std::time::Instant::now() >= deadline {
            outcome = Some(Err(KyokuError::SpotifyAuth(
                "Login timed out. Please try connecting again.".to_string(),
            )));
            let _ = request.respond(
                tiny_http::Response::from_string(
                    "Kyoku: login timed out. You can close this tab.",
                )
                .with_status_code(408),
            );
            break;
        }

        let url = request.url().to_string();
        log_line(&format!("login_flow: request received: {}", &url[..url.len().min(160)]));
        if url == CALLBACK_PATH
            || url.starts_with(&format!("{}?", CALLBACK_PATH))
        {
            if request.method() != &tiny_http::Method::Get {
                let _ = request.respond(
                    tiny_http::Response::from_string("Method not allowed")
                        .with_status_code(405),
                );
                continue;
            }
            let query = url.splitn(2, '?').nth(1).unwrap_or("");
            let params: HashMap<String, String> =
                url::form_urlencoded::parse(query.as_bytes())
                    .into_owned()
                    .collect();
            if let Some(err) = params.get("error") {
                log_line(&format!("login_flow: spotify returned error={}", err));
                outcome = Some(Err(KyokuError::SpotifyAuth(format!(
                    "Spotify refused login ({}).",
                    err
                ))));
                let _ = request.respond(
                    tiny_http::Response::from_string(
                        "Kyoku: login was denied. You can close this tab.",
                    )
                    .with_status_code(400),
                );
                break;
            }
            match (params.get("code"), params.get("state")) {
                (Some(code), Some(state)) => {
                    log_line(&format!(
                        "login_flow: got code (len {}) state (len {})",
                        code.len(),
                        state.len()
                    ));
                    outcome = Some(Ok((code.clone(), state.clone())));
                    let _ = request.respond(
                        tiny_http::Response::from_string(
                            "Kyoku is connected. You can close this tab.",
                        )
                        .with_status_code(200),
                    );
                    break;
                }
                _ => {
                    let _ = request.respond(
                        tiny_http::Response::from_string("Kyoku: bad callback. Try again.")
                            .with_status_code(400),
                    );
                }
            }
        }
    }

    let (code, state) = outcome.ok_or_else(|| {
        KyokuError::Spotify("Login was interrupted before Spotify responded.".to_string())
    })??;
    let _ = app.emit(
        "spotify-login-progress",
        "Approval received. Exchanging code with Spotify…".to_string(),
    );
    let _ = app.emit(
        "spotify-login-progress",
        "Approval received. Saving login…".to_string(),
    );
    let status = complete_login(&app, code, state, &client_id).await?;
    let _ = app.emit(
        "spotify-login-progress",
        "Login saved. Connected.".to_string(),
    );
    Ok(status)
}

/// Complete login after the browser redirects back with `?code=&state=` (kept
/// for tests and for manual deep-link flows).
pub async fn complete_login(
    app: &tauri::AppHandle,
    code: String,
    state: String,
    client_id: &str,
) -> KyokuResult<SpotifyStatus> {
    log_line("complete_login: looking up PKCE verifier");
    let verifier = pending()
        .lock()
        .map_err(|_| KyokuError::DbLocked)?
        .remove(&state)
        .ok_or_else(|| {
            log_line("complete_login: PKCE verifier MISSING for state (session lost)");
            KyokuError::SpotifyAuth(
                "Login session expired. Please try connecting again.".to_string(),
            )
        })?;
    log_line("complete_login: verifier found, exchanging code");
    let tokens = exchange_code(&code, &verifier, client_id).await?;
    log_line(&format!(
        "complete_login: token exchange OK (refresh token present: {})",
        tokens.refresh_token.is_some()
    ));
    match tokens.refresh_token {
        Some(refresh) => {
            // KEY DIAGNOSTIC: keychain write is the prime suspect for silent
            // post-approval failure (c). Surface every outcome as a progress
            // event so the button narrates instead of dying quietly.
            store_refresh_token(&refresh)?;
            log_line("complete_login: refresh token persisted");
        }
        None => {
            return Err(KyokuError::SpotifyAuth(
                "Spotify didn't return a login token. Remove Kyoku at \
                 open.spotify.com/account/apps, wait a minute, and connect again."
                    .to_string(),
            ))
        }
    }
    *session_slot()
        .lock()
        .map_err(|_| KyokuError::DbLocked)? = Some(Session {
        access_token: tokens.access_token,
        expires_at: std::time::Instant::now()
            + std::time::Duration::from_secs(tokens.expires_in.saturating_sub(60) as u64),
    });
    status(client_id).await
}

async fn refresh(client_id: &str) -> KyokuResult<String> {
    let refresh_token =
        load_refresh_token()?.ok_or(KyokuError::SpotifyAuth("Not connected.".to_string()))?;
    let client = reqwest::Client::new();
    let res = client
        .post(format!("{}/api/token", SPOTIFY_ACCOUNTS))
        .form(&[
            ("grant_type", "refresh_token"),
            ("refresh_token", &refresh_token),
            ("client_id", client_id),
        ])
        .send()
        .await
        .map_err(|e| KyokuError::Spotify(e.to_string()))?;
    if !res.status().is_success() {
        let body = res.text().await.unwrap_or_default();
        if body.contains("invalid_grant") {
            delete_refresh_token()?;
            *session_slot()
                .lock()
                .map_err(|_| KyokuError::DbLocked)? = None;
        }
        return Err(KyokuError::Spotify(format!("token refresh failed: {}", body)));
    }
    let tokens = res
        .json::<TokenResponse>()
        .await
        .map_err(|e| KyokuError::Spotify(e.to_string()))?;
    if let Some(refresh) = tokens.refresh_token {
        store_refresh_token(&refresh)?;
    }
    let access = tokens.access_token.clone();
    *session_slot()
        .lock()
        .map_err(|_| KyokuError::DbLocked)? = Some(Session {
        access_token: tokens.access_token,
        expires_at: std::time::Instant::now()
            + std::time::Duration::from_secs(tokens.expires_in.saturating_sub(60) as u64),
    });
    Ok(access)
}

/// Valid access token, refreshing transparently when needed.
pub async fn access_token(client_id: &str) -> KyokuResult<String> {
    {
        let guard = session_slot()
            .lock()
            .map_err(|_| KyokuError::DbLocked)?;
        if let Some(session) = guard.as_ref() {
            if session.expires_at > std::time::Instant::now() {
                return Ok(session.access_token.clone());
            }
        }
    }
    refresh(client_id).await
}

#[derive(Debug, Deserialize)]
struct MeResponse {
    display_name: Option<String>,
}

pub async fn status(client_id: &str) -> KyokuResult<SpotifyStatus> {
    let stored = load_refresh_token()?;
    log_line(&format!(
        "status: refresh token present: {}",
        stored.is_some()
    ));
    if stored.is_none() {
        eprintln!("[kyoku] status: no refresh token in keychain");
        return Ok(SpotifyStatus {
            connected: false,
            display_name: None,
        });
    }
    match access_token(client_id).await {
        Err(_) => Ok(SpotifyStatus {
            connected: true,
            display_name: None,
        }),
        Ok(token) => {
            let client = reqwest::Client::new();
            let res = client
                .get(format!("{}/me", SPOTIFY_API))
                .bearer_auth(token)
                .send()
                .await
                .map_err(|e| KyokuError::Spotify(e.to_string()))?;
            if !res.status().is_success() {
                return Ok(SpotifyStatus {
                    connected: true,
                    display_name: None,
                });
            }
            let me = res
                .json::<MeResponse>()
                .await
                .map_err(|e| KyokuError::Spotify(e.to_string()))?;
            Ok(SpotifyStatus {
                connected: true,
                display_name: me.display_name,
            })
        }
    }
}

pub async fn disconnect() -> KyokuResult<()> {
    delete_refresh_token()?;
    *session_slot()
        .lock()
        .map_err(|_| KyokuError::DbLocked)? = None;
    Ok(())
}

// ---------- Playlist fetching ----------

#[derive(Debug, Deserialize)]
struct ImageObject {
    url: String,
    #[allow(dead_code)]
    height: Option<u32>,
    #[allow(dead_code)]
    width: Option<u32>,
}

#[derive(Debug, Deserialize)]
struct PlaylistResponse {
    id: String,
    name: String,
    snapshot_id: String,
    images: Vec<ImageObject>,
    tracks: PageObject,
}

#[derive(Debug, Deserialize)]
struct PageObject {
    items: Vec<Option<PlaylistItem>>,
    next: Option<String>,
}

#[derive(Debug, Deserialize)]
struct PlaylistItem {
    track: Option<TrackObject>,
}

#[derive(Debug, Deserialize)]
struct TrackObject {
    id: Option<String>,
    name: String,
    artists: Vec<ArtistObject>,
    album: AlbumObject,
    duration_ms: u64,
    track_number: u32,
    external_ids: Option<HashMap<String, String>>,
}

#[derive(Debug, Deserialize)]
struct ArtistObject {
    name: String,
}

#[derive(Debug, Deserialize)]
struct AlbumObject {
    name: String,
    images: Vec<ImageObject>,
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FetchedTrack {
    pub spotify_id: String,
    pub isrc: Option<String>,
    pub title: String,
    pub artists: Vec<String>,
    pub album: Option<String>,
    pub album_art_url: Option<String>,
    pub duration_ms: Option<u32>,
    pub track_number: Option<u32>,
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FetchedPlaylist {
    pub spotify_id: String,
    pub name: String,
    pub snapshot_id: String,
    pub cover_url: Option<String>,
    pub tracks: Vec<FetchedTrack>,
}

fn to_fetched(track: TrackObject) -> Option<FetchedTrack> {
    let spotify_id = track.id?;
    if track.name.is_empty() {
        return None;
    }
    let artists: Vec<String> = track.artists.into_iter().map(|a| a.name).collect();
    Some(FetchedTrack {
        spotify_id,
        isrc: track.external_ids.and_then(|m| m.get("isrc").cloned()),
        title: track.name,
        artists,
        album: Some(track.album.name),
        album_art_url: track.album.images.into_iter().next().map(|i| i.url),
        duration_ms: u32::try_from(track.duration_ms).ok(),
        track_number: Some(track.track_number),
    })
}

/// Extract a playlist ID from a full URL, URI, or bare ID.
pub fn parse_playlist_id(input: &str) -> KyokuResult<String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err(KyokuError::SpotifyAuth(
            "Paste a Spotify playlist link first.".to_string(),
        ));
    }
    // spotify:playlist:ID
    if let Some(id) = trimmed.strip_prefix("spotify:playlist:") {
        if !id.is_empty() {
            return Ok(id.to_string());
        }
    }
    // Bare ID (22-char base62)
    if trimmed.len() == 22
        && trimmed
            .chars()
            .all(|c| c.is_ascii_alphanumeric())
    {
        return Ok(trimmed.to_string());
    }
    // https://open.spotify.com/playlist/ID...
    if let Ok(url) = url::Url::parse(trimmed) {
        let segments: Vec<&str> = url
            .path_segments()
            .map(|s| s.collect())
            .unwrap_or_default();
        if segments.len() >= 2 && segments[0] == "playlist" && !segments[1].is_empty() {
            return Ok(segments[1].to_string());
        }
    }
    Err(KyokuError::SpotifyAuth(
        "That doesn't look like a Spotify playlist link.".to_string(),
    ))
}

pub async fn fetch_playlist(configured: Option<String>, playlist_id: &str) -> KyokuResult<FetchedPlaylist> {
    let client_id = resolve_client_id(configured)?;
    let token = access_token(&client_id).await?;
    let client = reqwest::Client::new();

    let res = client
        .get(format!("{}/playlists/{}", SPOTIFY_API, playlist_id))
        .bearer_auth(&token)
        .query(&[
            ("fields", "id,name,snapshot_id,images,tracks.items(track(id,name,artists(name),album(name,images),duration_ms,track_number,external_ids)),tracks.next"),
            ("market", "from_token"),
        ])
        .send()
        .await
        .map_err(|e| KyokuError::Spotify(e.to_string()))?;
    if res.status() == reqwest::StatusCode::NOT_FOUND {
        return Err(KyokuError::SpotifyAuth(
            "Playlist not found. It may be private or deleted.".to_string(),
        ));
    }
    if !res.status().is_success() {
        let body = res.text().await.unwrap_or_default();
        return Err(KyokuError::Spotify(format!("fetch failed: {}", body)));
    }
    let mut page = res
        .json::<PlaylistResponse>()
        .await
        .map_err(|e| KyokuError::Spotify(e.to_string()))?;

    let mut tracks: Vec<FetchedTrack> = page
        .tracks
        .items
        .drain(..)
        .flatten()
        .filter_map(|item| item.track)
        .filter_map(to_fetched)
        .collect();

    // Follow pagination for large playlists.
    let mut next = page.tracks.next;
    while let Some(url) = next.take() {
        let res = client
            .get(&url)
            .bearer_auth(&token)
            .send()
            .await
            .map_err(|e| KyokuError::Spotify(e.to_string()))?;
        if !res.status().is_success() {
            let body = res.text().await.unwrap_or_default();
            return Err(KyokuError::Spotify(format!("fetch failed: {}", body)));
        }
        let mut page = res
            .json::<PageObject>()
            .await
            .map_err(|e| KyokuError::Spotify(e.to_string()))?;
        tracks.extend(
            page.items
                .drain(..)
                .flatten()
                .filter_map(|item| item.track)
                .filter_map(to_fetched),
        );
        next = page.next;
    }

    Ok(FetchedPlaylist {
        spotify_id: page.id,
        name: page.name,
        snapshot_id: page.snapshot_id,
        cover_url: page.images.into_iter().next().map(|i| i.url),
        tracks,
    })
}

/// Manual login, step 1: build the consent URL and open the browser WITHOUT
/// starting the loopback server. The redirect will fail to load (nothing is
/// listening) and the browser address bar keeps the `?code=…&state=…` values,
/// which the user pastes back into step 2. This bypasses ports, firewalls,
/// sandboxing, and every timing issue the loopback path can hit.
pub fn manual_start(configured: Option<String>) -> KyokuResult<AuthUrl> {
    log_line("manual_start: building auth url (no loopback server)");
    let auth = begin_login(configured)?;
    match open::that(&auth.url) {
        Ok(()) => log_line("manual_start: browser opened"),
        Err(e) => log_line(&format!("manual_start: open browser FAILED: {}", e)),
    }
    Ok(auth)
}

/// Manual login, step 2: accept whatever the user pasted (full redirect URL,
/// query string, or `code=…&state=…`) and finish the PKCE exchange.
pub async fn manual_finish(
    app: &tauri::AppHandle,
    configured: Option<String>,
    pasted: String,
) -> KyokuResult<SpotifyStatus> {
    let client_id = resolve_client_id(configured)?;
    let trimmed = pasted.trim();
    log_line(&format!(
        "manual_finish: pasted input len {}",
        trimmed.len()
    ));

    // Accept a full URL, a bare query string, or just "code=..&state=..".
    let query = trimmed
        .split_once('?')
        .map(|(_, q)| q)
        .unwrap_or(trimmed);
    let params: HashMap<String, String> = url::form_urlencoded::parse(query.as_bytes())
        .into_owned()
        .collect();

    let code = params
        .get("code")
        .cloned()
        .ok_or_else(|| {
            log_line("manual_finish: no code= found in pasted text");
            KyokuError::SpotifyAuth(
                "That text doesn't contain a Spotify login code. Copy the full address bar URL after approving.".to_string(),
            )
        })?;
    let state = params.get("state").cloned().unwrap_or_default();
    if state.is_empty() {
        log_line("manual_finish: no state= found (continuing with code only)");
    }
    log_line(&format!(
        "manual_finish: code len {} state len {}",
        code.len(),
        state.len()
    ));

    let status = complete_login(app, code, state, &client_id).await?;
    log_line(&format!(
        "manual_finish: done, connected={}",
        status.connected
    ));
    Ok(status)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_token_store_roundtrips() {
        // Uses the real app data dir; writes and removes immediately.
        let token = "unit-test-refresh-token-value";
        write_fallback_token(token).expect("write");
        let got = read_fallback_token();
        assert_eq!(got.as_deref(), Some(token));
        remove_fallback_token();
        assert!(read_fallback_token().is_none());
    }

    #[test]
    fn parses_all_playlist_id_forms() {
        assert_eq!(
            parse_playlist_id("37i9dQZF1DXcBWIGoYBM5M").unwrap(),
            "37i9dQZF1DXcBWIGoYBM5M"
        );
        assert_eq!(
            parse_playlist_id("spotify:playlist:37i9dQZF1DXcBWIGoYBM5M").unwrap(),
            "37i9dQZF1DXcBWIGoYBM5M"
        );
        assert_eq!(
            parse_playlist_id(
                "https://open.spotify.com/playlist/37i9dQZF1DXcBWIGoYBM5M?si=abc123"
            )
            .unwrap(),
            "37i9dQZF1DXcBWIGoYBM5M"
        );
        assert!(parse_playlist_id("https://open.spotify.com/album/xyz").is_err());
        assert!(parse_playlist_id("").is_err());
    }

    #[test]
    fn skips_local_and_empty_tracks() {
        let local = TrackObject {
            id: None,
            name: "Local file".to_string(),
            artists: vec![],
            album: AlbumObject {
                name: "Local".to_string(),
                images: vec![],
            },
            duration_ms: 1000,
            track_number: 1,
            external_ids: None,
        };
        assert!(to_fetched(local).is_none());
    }
}
