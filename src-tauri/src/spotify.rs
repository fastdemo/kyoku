use crate::error::{KyokuError, KyokuResult};
use serde::Deserialize;
use std::collections::HashMap;
use std::sync::Mutex;

const TOTP_SECRET_URL: &str =
    "https://code.thetadev.de/ThetaDev/spotify-secrets/raw/branch/main/secrets/secretDict.json";
/// Hardcoded fallback (mirrors SpotipyFree/spotapi clients).
const FALLBACK_TOTP_VERSION: i64 = 61;
const FALLBACK_TOTP_SECRET: &[u8] = &[
    44, 55, 47, 42, 70, 40, 34, 114, 76, 74, 50, 111, 120, 97, 75, 76, 94, 102, 43,
    69, 49, 120, 118, 80, 64, 78,
];
const WEB_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36";

#[derive(Debug, Clone)]
struct WebSession {
    access_token: String,
    client_token: String,
    client_version: String,
}

/// version + raw secret bytes, live first, fallback second.
async fn totp_secret(client: &reqwest::Client) -> (i64, Vec<u8>) {
    if let Ok(res) = client.get(TOTP_SECRET_URL).send().await {
        if let Ok(map) = res.json::<HashMap<String, Vec<i64>>>().await {
            if let Some((ver, list)) = map.iter().max_by_key(|(k, _)| k.parse::<i64>().unwrap_or(0)) {
                if let Ok(version) = ver.parse::<i64>() {
                    let raw: Vec<u8> = list.iter().map(|v| *v as u8).collect();
                    if !raw.is_empty() {
                        return (version, raw);
                    }
                }
            }
        }
    }
    (FALLBACK_TOTP_VERSION, FALLBACK_TOTP_SECRET.to_vec())
}

fn totp_now(secret: &[u8], _version: i64) -> String {
    // Mirrors spotapi generate_totp: transform, hex, b32, TOTP-SHA1 6-digit.
    let transformed: Vec<u8> = secret
        .iter()
        .enumerate()
        .map(|(i, e)| e ^ ((i % 33) as u8 + 9))
        .collect();
    let joined: String = transformed.iter().map(|n| n.to_string()).collect();
    let hexed = hex::encode(joined.as_bytes());
    let raw = hex::decode(&hexed).unwrap_or_default();
    let b32 = data_encoding::BASE32_NOPAD.encode(&raw);
    totp_sha1(&b32)
}

fn totp_sha1(b32_secret: &str) -> String {
    use hmac::Mac;
    let key = data_encoding::BASE32.decode(b32_secret.as_bytes()).unwrap_or_default();
    let counter =
        (std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) / 30).to_be_bytes();
    let mut mac = hmac::Hmac::<sha1::Sha1>::new_from_slice(&key).unwrap_or_else(|_| {
        hmac::Hmac::<sha1::Sha1>::new_from_slice(&[0u8; 20]).unwrap()
    });
    mac.update(&counter);
    let h = mac.finalize().into_bytes();
    let o = (h[19] & 0xf) as usize;
    let code = u32::from_be_bytes([h[o] & 0x7f, h[o + 1], h[o + 2], h[o + 3]]) % 1_000_000;
    format!("{:06}", code)
}

static WEB_SESSION: std::sync::OnceLock<Mutex<Option<WebSession>>> = std::sync::OnceLock::new();

fn anonymous_client() -> reqwest::Client {
    let mut headers = reqwest::header::HeaderMap::new();
    headers.insert(
        "Content-Type",
        "application/json;charset=UTF-8".parse().unwrap(),
    );
    headers.insert(
        "Sec-Ch-Ua",
        "\"Chromium\";v=\"120\", \"Not(A:Brand\";v=\"24\", \"Google Chrome\";v=\"120\""
            .parse()
            .unwrap(),
    );
    reqwest::Client::builder()
        .user_agent(WEB_UA)
        .default_headers(headers)
        .cookie_store(true)
        .build()
        .unwrap_or_else(|_| reqwest::Client::new())
}

async fn web_session() -> KyokuResult<WebSession> {
    {
        let guard = WEB_SESSION
            .get_or_init(|| Mutex::new(None))
            .lock()
            .map_err(|_| KyokuError::DbLocked)?;
        if let Some(s) = guard.as_ref() {
            return Ok(s.clone());
        }
    }
    let client = anonymous_client();
    let (version, secret) = totp_secret(&client).await;
    let totp = totp_now(&secret, version);

    // 1. Anonymous web-player token
    let token_res = client
        .get("https://open.spotify.com/api/token")
        .query(&[
            ("reason", "init"),
            ("productType", "web-player"),
            ("totp", &totp),
            ("totpVer", &version.to_string()),
            ("totpServer", &totp),
        ])
        .send()
        .await
        .map_err(|e| KyokuError::Spotify(format!("web session failed: {}", e)))?;
    if !token_res.status().is_success() {
        return Err(KyokuError::Spotify(format!(
            "web session failed: HTTP {}",
            token_res.status()
        )));
    }
    #[derive(Deserialize)]
    struct TokenReply {
        #[serde(rename = "accessToken")]
        access_token: String,
        #[serde(rename = "clientId")]
        client_id: String,
    }
    let reply: TokenReply = token_res
        .json()
        .await
        .map_err(|e| KyokuError::Spotify(format!("web session parse: {}", e)))?;
    log_line("public fetch: anonymous web token OK");

    // 2. Web page for sp_t cookie + server config (client version)
    let home = client.get("https://open.spotify.com").send().await.map_err(|e| {
        KyokuError::Spotify(format!("web home failed: {}", e))
    })?;
    let html = home.text().await.unwrap_or_default();
    let cfgraw = html
        .split("<script id=\"appServerConfig\" type=\"text/plain\">")
        .nth(1)
        .and_then(|s| s.split("</script>").next())
        .unwrap_or("");
    let cfg_bytes: Vec<u8> = data_encoding::BASE64
        .decode(cfgraw.trim().as_bytes())
        .unwrap_or_default();
    let cfg: serde_json::Value =
        serde_json::from_slice::<serde_json::Value>(&cfg_bytes).unwrap_or_default();
    let client_version = cfg
        .get("clientVersion")
        .and_then(|v| v.as_str())
        .unwrap_or("1.2.61.14.gcc0d720c")
        .to_string();

    let sess = client.get("https://open.spotify.com").send().await.map_err(|e| {
        KyokuError::Spotify(format!("web session cookies failed: {}", e))
    })?;
    let mut sp_t = String::new();
    for hv in sess.headers().get_all(reqwest::header::SET_COOKIE) {
        if let Ok(s) = hv.to_str() {
            if let Some(rest) = s.strip_prefix("sp_t=") {
                sp_t = rest.split(';').next().unwrap_or("").to_string();
            }
        }
    }

    // 3. Client token (explicit Accept required — endpoint 200s with an
    // empty body without it, verified live)
    let ct_res = client
        .post("https://clienttoken.spotify.com/v1/clienttoken")
        .header("Authority", "clienttoken.spotify.com")
        .header("Accept", "application/json")
        .json(&serde_json::json!({
            "client_data": {
                "client_version": client_version,
                "client_id": reply.client_id,
                "js_sdk_data": {
                    "device_brand": "unknown",
                    "device_model": "unknown",
                    "os": "windows",
                    "os_version": "NT 10.0",
                    "device_id": sp_t,
                    "device_type": "computer",
                }
            }
        }))
        .send()
        .await
        .map_err(|e| KyokuError::Spotify(format!("client token failed: {}", e)))?;
    let ct_status = ct_res.status();
    let ct_body = ct_res.text().await.unwrap_or_default();
    if ct_body.trim().is_empty() {
        log_line(&format!(
            "public fetch: client token empty body (HTTP {})",
            ct_status
        ));
        return Err(KyokuError::Spotify(
            "Spotify refused the anonymous handshake (empty client token). Try again in a minute.".to_string(),
        ));
    }
    #[derive(Deserialize)]
    struct CtReply {
        #[serde(rename = "granted_token")]
        granted: Option<CtToken>,
    }
    #[derive(Deserialize)]
    struct CtToken {
        token: String,
    }
    let ct: CtReply = serde_json::from_str(&ct_body).map_err(|e| {
        log_line(&format!(
            "public fetch: client token unparseable: {}",
            &ct_body[..ct_body.len().min(120)]
        ));
        KyokuError::Spotify(format!("client token parse: {}", e))
    })?;
    let client_token = ct.granted.map(|g| g.token).ok_or_else(|| {
        KyokuError::Spotify("client token denied".to_string())
    })?;
    log_line("public fetch: client token OK");

    let session = WebSession {
        access_token: reply.access_token,
        client_token,
        client_version,
    };
    if let Ok(mut guard) = WEB_SESSION
        .get_or_init(|| Mutex::new(None))
        .lock()
    {
        *guard = Some(session.clone());
    }
    Ok(session)
}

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


// ---------- Playlist fetching ----------

// ---------- Public pathfinder structs (no OAuth, Exportify-style) ----------
// api-partner.spotify.com/pathfinder/v1/query, operationName=fetchPlaylist.
// Verified live: returns full track metadata + ISRCs with zero auth.

#[derive(Debug, Deserialize)]
struct PathfinderResponse {
    data: PathfinderData,
}

#[derive(Debug, Deserialize)]
struct PathfinderData {
    #[serde(rename = "playlistV2")]
    playlist_v2: PathfinderPlaylist,
}

#[derive(Debug, Deserialize)]
struct PathfinderPlaylist {
    uri: String,
    name: String,
    #[serde(default, rename = "coverArt")]
    cover_art: Option<PathfinderImage>,
    content: PathfinderContent,
}

#[derive(Debug, Deserialize)]
struct PathfinderContent {
    #[serde(rename = "totalCount")]
    total_count: i64,
    #[serde(default)]
    items: Vec<PathfinderItem>,
    // Newer responses nest rows under items[].itemV2 directly at content
    // level — no extra wrapper. Unknown fields are ignored by default.
}

#[derive(Debug, Deserialize)]
struct PathfinderItem {
    #[serde(default, rename = "itemV2")]
    item_v2: Option<PathfinderWrapper>,
}

#[derive(Debug, Deserialize)]
struct PathfinderWrapper {
    data: PathfinderTrackData,
}

#[derive(Debug, Deserialize)]
struct PathfinderTrackData {
    uri: String,
    name: String,
    #[serde(default, rename = "trackDuration")]
    track_duration: Option<PathfinderDuration>,
    #[serde(default, rename = "trackNumber")]
    track_number: Option<i64>,
    #[serde(default)]
    artists: PathfinderArtists,
    #[serde(default, rename = "albumOfTrack")]
    album_of_track: Option<PathfinderAlbumRef>,
    #[serde(default, rename = "associationsV3")]
    associations: Option<PathfinderAssociations>,
}

#[derive(Debug, Deserialize, Default)]
struct PathfinderDuration {
    #[serde(default, rename = "totalMilliseconds")]
    total_ms: i64,
}

#[derive(Debug, Deserialize, Default)]
struct PathfinderArtists {
    #[serde(default)]
    items: Vec<PathfinderArtistItem>,
}

#[derive(Debug, Deserialize)]
struct PathfinderArtistItem {
    #[serde(default)]
    uri: String,
    #[serde(default)]
    profile: PathfinderProfile,
}

#[derive(Debug, Deserialize, Default)]
struct PathfinderProfile {
    #[serde(default)]
    name: String,
}

#[derive(Debug, Deserialize)]
struct PathfinderAlbumRef {
    #[serde(default)]
    uri: String,
    #[serde(default)]
    name: String,
    #[serde(default, rename = "coverArt")]
    cover_art: Option<PathfinderImage>,
}

#[derive(Debug, Deserialize)]
struct PathfinderImage {
    #[serde(default)]
    sources: Vec<PathfinderCover>,
}

#[derive(Debug, Deserialize)]
struct PathfinderCover {
    #[serde(default)]
    url: String,
    #[serde(default)]
    width: i64,
    #[serde(default)]
    height: i64,
}

#[derive(Debug, Deserialize)]
struct PathfinderAssociations {
    #[serde(default, rename = "audioAssociations")]
    audio: Option<PathfinderAudioPage>,
}

#[derive(Debug, Deserialize)]
struct PathfinderAudioPage {
    #[serde(default)]
    items: Vec<PathfinderAudioItem>,
}

#[derive(Debug, Deserialize)]
struct PathfinderAudioItem {
    #[serde(default, rename = "externalIds")]
    external_ids: Option<PathfinderExternalIds>,
}

#[derive(Debug, Deserialize, Default)]
struct PathfinderExternalIds {
    #[serde(default)]
    isrc: Option<String>,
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

fn uri_id(uri: &str) -> String {
    uri.rsplit(':').next().unwrap_or(uri).to_string()
}

fn best_cover(sources: &[PathfinderCover]) -> Option<String> {
    // Prefer the largest image (width desc), fall back to first non-empty.
    let mut sorted: Vec<&PathfinderCover> = sources.iter().collect();
    sorted.sort_by(|a, b| b.width.cmp(&a.width));
    sorted
        .into_iter()
        .map(|c| c.url.clone())
        .find(|u| !u.is_empty())
}

fn item_to_fetched(item: &PathfinderItem, index: usize) -> Option<FetchedTrack> {
    let wrapper = match item.item_v2.as_ref() {
        Some(w) => w,
        None => {
            if index == 0 {
                log_line("public fetch: first item has no itemV2");
            }
            return None;
        }
    };
    let d = &wrapper.data;
    if d.name.trim().is_empty() {
        if index == 0 {
            log_line("public fetch: first item has empty name");
        }
        return None;
    }
    // Skip non-track rows (episodes, trailers): track URIs only.
    if !d.uri.starts_with("spotify:track:") {
        if index == 0 {
            log_line(&format!("public fetch: first item uri not a track: {}", &d.uri[..d.uri.len().min(60)]));
        }
        return None;
    }
    let artists: Vec<String> = d
        .artists
        .items
        .iter()
        .map(|a| a.profile.name.clone())
        .filter(|n| !n.trim().is_empty())
        .collect();
    let album = d.album_of_track.as_ref();
    let isrc = d
        .associations
        .as_ref()
        .and_then(|a| a.audio.as_ref())
        .and_then(|p| p.items.first())
        .and_then(|i| i.external_ids.as_ref())
        .and_then(|e| e.isrc.clone())
        .filter(|s| !s.trim().is_empty());
    let cover = album
        .and_then(|a| a.cover_art.as_ref())
        .and_then(|c| best_cover(&c.sources));
    Some(FetchedTrack {
        spotify_id: uri_id(&d.uri),
        isrc,
        title: d.name.clone(),
        artists,
        album: album.map(|a| a.name.clone()),
        album_art_url: cover,
        duration_ms: d
            .track_duration
            .as_ref()
            .and_then(|dur| u32::try_from(dur.total_ms).ok()),
        track_number: d
            .track_number
            .and_then(|n| u32::try_from(n).ok())
            .or(Some(index as u32 + 1)),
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

pub async fn fetch_playlist(playlist_id: &str) -> KyokuResult<FetchedPlaylist> {
    // PUBLIC fetch — no OAuth, no Client ID, no Premium requirement.
    // Same endpoint Exportify/spotdl use: the partner pathfinder GraphQL
    // API with the public web client's persisted query. Verified live.
    //
    let client = reqwest::Client::builder()
        .user_agent("Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36")
        .build()
        .map_err(|e| KyokuError::Spotify(e.to_string()))?;

    let query_hash = pathfinder_hash(&client).await?;

    let mut tracks: Vec<FetchedTrack> = Vec::new();
    let mut name = String::new();
    let mut cover_url: Option<String> = None;
    let mut offset: i64 = 0;
    // Upper limit mirrors spotapi's paginator (343/page).
    const LIMIT: i64 = 343;
    loop {
        let page = fetch_playlist_page(&client, &query_hash, playlist_id, offset, LIMIT).await?;
        if offset == 0 {
            name = page.name.clone();
            cover_url = page
                .cover_art
                .as_ref()
                .and_then(|c| best_cover(&c.sources));
        }
        let total = page.content.total_count;
        log_line(&format!(
            "public fetch: page offset {} got {} raw items (total {})",
            offset,
            page.content.items.len(),
            total
        ));
        let base = tracks.len();
        let before = tracks.len();
        tracks.extend(
            page.content
                .items
                .iter()
                .enumerate()
                .filter_map(|(i, item)| item_to_fetched(item, base + i)),
        );
        log_line(&format!(
            "public fetch: page offset {} converted {}/{} rows",
            offset,
            tracks.len() - before,
            page.content.items.len()
        ));
        offset += LIMIT;
        if offset >= total || page.content.items.is_empty() {
            break;
        }
    }

    if name.trim().is_empty() {
        return Err(KyokuError::SpotifyAuth(
            "Playlist not found. It may be private or deleted.".to_string(),
        ));
    }

    Ok(FetchedPlaylist {
        spotify_id: playlist_id.to_string(),
        name,
        // No snapshot without OAuth: use total+first/last ids as a cheap
        // change fingerprint for future delta checks.
        snapshot_id: format!("pub:{}:{}", tracks.len(), tracks.last().map(|t| t.spotify_id.as_str()).unwrap_or("")),
        cover_url,
        tracks,
    })
}

/// Persisted-query hash for operationName=fetchPlaylist. Fetched once from
/// the web client's bundled JS (same trick every public client uses) and
/// cached in-process.
static QUERY_HASH: std::sync::OnceLock<Mutex<String>> = std::sync::OnceLock::new();

async fn pathfinder_hash(client: &reqwest::Client) -> KyokuResult<String> {
    if let Some(cached) = QUERY_HASH.get() {
        if let Ok(guard) = cached.lock() {
            if !guard.is_empty() {
                return Ok(guard.clone());
            }
        }
    }
    crate::spotify::log_line("public fetch: resolving pathfinder query hash");
    // The public web embed exposes the persisted query manifest. Fall back
    // to probing known-good hashes if the manifest layout changes.
    let hash = resolve_query_hash(client).await?;
    let slot = QUERY_HASH.get_or_init(|| Mutex::new(String::new()));
    if let Ok(mut guard) = slot.lock() {
        *guard = hash.clone();
    }
    Ok(hash)
}

async fn resolve_query_hash(client: &reqwest::Client) -> KyokuResult<String> {
    // 1. Try the embed page's script manifest for fetchPlaylist's hash.
    if let Ok(embed) = client
        .get("https://open.spotify.com/embed/playlist/37i9dQZF1DXcBWIGoYBM5M")
        .send()
        .await
    {
        if let Ok(html) = embed.text().await {
            // Script URLs look like /encore/web/.../playlist.js chunks; the
            // persisted hash lives inside the JS as "fetchPlaylist" + hash.
            if let Some(h) = scan_hash_in_scripts(client, &html).await {
                return Ok(h);
            }
        }
    }
    // 2. Live-verified fallback (resolved from the web-player JS bundle;
    //    persisted queries are stable for months at a time).
    Ok("21ea11a6ac75a5f3e01fd365d29c18e0a4a8b7dc09f89bbb5d73910190c6acaf".to_string())
}

async fn scan_hash_in_scripts(client: &reqwest::Client, html: &str) -> Option<String> {
    // Collect script srcs and grep for spotapi's exact registration shape:
    // "fetchPlaylist","query","<64hex>". (Bare proximity matching produced
    // stale hashes — the registration pair is the only reliable signal.)
    let mut count = 0;
    for part in html.split("src=\"").skip(1) {
        let src = part.split('"').next().unwrap_or("");
        if src.is_empty() || count >= 6 {
            continue;
        }
        count += 1;
        let url = if src.starts_with("http") {
            src.to_string()
        } else {
            format!("https://open.spotify.com{}", src)
        };
        let Ok(js) = client.get(&url).send().await else {
            continue;
        };
        let Ok(body) = js.text().await else {
            continue;
        };
        if let Some(h) = hash_registered(&body) {
            crate::spotify::log_line("public fetch: hash found in web JS");
            return Some(h);
        }
    }
    None
}

fn hash_registered(body: &str) -> Option<String> {
    // Mirrors spotapi's part_hash("fetchPlaylist"): the registration reads
    // "fetchPlaylist","query","<sha256>". Byte-scan for the literal pair.
    let needle = "\"fetchPlaylist\",\"query\",\"";
    let mut search = 0;
    while let Some(pos) = body[search..].find(needle) {
        let start = search + pos + needle.len();
        let rest = &body[start..];
        if rest.len() >= 64 {
            let candidate = &rest[..64];
            if candidate.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Some(candidate.to_string());
            }
        }
        search = start;
    }
    None
}

async fn fetch_playlist_page(
    client: &reqwest::Client,
    query_hash: &str,
    playlist_id: &str,
    offset: i64,
    limit: i64,
) -> KyokuResult<PathfinderPlaylist> {
    let variables = serde_json::json!({
        "uri": format!("spotify:playlist:{}", playlist_id),
        "offset": offset,
        "limit": limit,
        "enableWatchFeedEntrypoint": false,
    });
    let extensions = serde_json::json!({
        "persistedQuery": { "version": 1, "sha256Hash": query_hash }
    });
    let session = web_session().await?;
    let res = client
        .post("https://api-partner.spotify.com/pathfinder/v1/query")
        .header("origin", "https://open.spotify.com")
        .header("referer", "https://open.spotify.com/")
        .header("authorization", format!("Bearer {}", session.access_token))
        .header("client-token", session.client_token)
        .header("spotify-app-version", session.client_version)
        .header("app-platform", "WebPlayer")
        .query(&[
            ("operationName", "fetchPlaylist"),
            ("variables", &variables.to_string()),
            ("extensions", &extensions.to_string()),
        ])
        // Explicit Content-Length: reqwest/hyper omits it on bodiless POSTs
        // (unlike requests/curl_cffi) and this endpoint 411s without it.
        .header("content-length", "0")
        .body(Vec::<u8>::new())
        .send()
        .await
        .map_err(|e| KyokuError::Spotify(e.to_string()))?;
    log_line(&format!("public fetch: pathfinder HTTP {}", res.status()));
    if res.status() == reqwest::StatusCode::NOT_FOUND {
        return Err(KyokuError::SpotifyAuth(
            "Playlist not found. It may be private or deleted.".to_string(),
        ));
    }
    if !res.status().is_success() {
        let status = res.status();
        let body = res.text().await.unwrap_or_default();
        crate::spotify::log_line(&format!(
            "public fetch: HTTP {} body: {}",
            status,
            &body[..body.len().min(300)]
        ));
        return Err(KyokuError::Spotify(format!("fetch failed: {}", body)));
    }
    let parsed: PathfinderResponse = res
        .json()
        .await
        .map_err(|e| KyokuError::Spotify(e.to_string()))?;
    Ok(parsed.data.playlist_v2)
}

#[cfg(test)]
mod live_probes {
    // Ignored by default: needs network. Run with
    //   cargo test -- --ignored --nocapture
    use super::*;

    #[tokio::test]
    #[ignore]
    async fn public_fetch_top_hits() {
        let pl = fetch_playlist("37i9dQZF1DXcBWIGoYBM5M")
            .await
            .expect("public fetch works");
        eprintln!("LIVE name={} tracks={}", pl.name, pl.tracks.len());
        eprintln!(
            "LIVE first={:?} isrc={:?} dur={:?}",
            pl.tracks.first().map(|t| (&t.title, &t.artists)),
            pl.tracks.first().and_then(|t| t.isrc.clone()),
            pl.tracks.first().and_then(|t| t.duration_ms),
        );
        assert!(!pl.name.is_empty());
        assert!(!pl.tracks.is_empty());
        let with_isrc = pl.tracks.iter().filter(|t| t.isrc.is_some()).count();
        eprintln!("LIVE isrc coverage: {}/{}", with_isrc, pl.tracks.len());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn login_log_writes() {
        // Login diagnostics must never crash, even in tests.
        log_line("unit test ping");
        let dir = crate::paths::app_data_dir().expect("app data dir");
        assert!(dir.join("login.log").exists());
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

    fn empty_item() -> PathfinderItem {
        PathfinderItem { item_v2: None }
    }

    #[test]
    fn skips_empty_and_nontrack_rows() {
        // No data at all
        assert!(item_to_fetched(&empty_item(), 0).is_none());

        // Episode row (not a track) is skipped even with a name
        let episode = PathfinderItem {
            item_v2: Some(PathfinderWrapper {
                data: PathfinderTrackData {
                    uri: "spotify:episode:abc123".to_string(),
                    name: "Some Episode".to_string(),
                    track_duration: None,
                    track_number: None,
                    artists: PathfinderArtists { items: vec![] },
                    album_of_track: None,
                    associations: None,
                },
            }),
        };
        assert!(item_to_fetched(&episode, 0).is_none());

        // Real track row converts
        // Real track row converts
        let track = PathfinderItem {
            item_v2: Some(PathfinderWrapper {
                data: PathfinderTrackData {
                    uri: "spotify:track:1o9mAOmNm3wT2NdyGV1Ard".to_string(),
                    name: "Babydoll".to_string(),
                    track_duration: Some(PathfinderDuration { total_ms: 178822 }),
                    track_number: Some(1),
                    artists: PathfinderArtists {
                        items: vec![PathfinderArtistItem {
                            uri: "spotify:artist:x".to_string(),
                            profile: PathfinderProfile { name: "Jamie Miller".to_string() },
                        }],
                    },
                    album_of_track: Some(PathfinderAlbumRef {
                        uri: "spotify:album:y".to_string(),
                        name: "Babydoll".to_string(),
                        cover_art: Some(PathfinderImage {
                            sources: vec![PathfinderCover {
                                url: "https://i.scdn.co/image/x".to_string(),
                                width: 640,
                                height: 640,
                            }],
                        }),
                    }),
                    associations: Some(PathfinderAssociations {
                        audio: Some(PathfinderAudioPage {
                            items: vec![PathfinderAudioItem {
                                external_ids: Some(PathfinderExternalIds {
                                    isrc: Some("US1234567890".to_string()),
                                }),
                            }],
                        }),
                    }),
                },
            }),
        };
        let got = item_to_fetched(&track, 0).expect("track converts");
        assert_eq!(got.spotify_id, "1o9mAOmNm3wT2NdyGV1Ard");
        assert_eq!(got.title, "Babydoll");
        assert_eq!(got.artists, vec!["Jamie Miller".to_string()]);
        assert_eq!(got.isrc.as_deref(), Some("US1234567890"));
        assert_eq!(got.duration_ms, Some(178822));
    }

    #[test]
    fn best_cover_picks_largest() {
        let sources = vec![
            PathfinderCover { url: "https://x/64".to_string(), width: 64, height: 64 },
            PathfinderCover { url: "https://x/640".to_string(), width: 640, height: 640 },
            PathfinderCover { url: "https://x/300".to_string(), width: 300, height: 300 },
        ];
        assert_eq!(best_cover(&sources).as_deref(), Some("https://x/640"));
        let empty: Vec<PathfinderCover> = vec![];
        assert!(best_cover(&empty).is_none());
    }

    #[test]
    fn uri_id_takes_last_segment() {
        assert_eq!(uri_id("spotify:track:abc123"), "abc123");
        assert_eq!(uri_id("nocolon"), "nocolon");
    }
}
