//! Аудио-движок и подбор оригинальных треков по архитектуре Spotube (`SourcedTrack` + `MatchAlgorithm`):
//! 1. Строгий локальный кэш сопоставлений `spotify_track_id -> CachedMatch` (в памяти + JSON на диске).
//! 2. Провайдер 1: JioSaavn API (`320kbps` / `160kbps` m4a/mp4 без DRM и без кода 150).
//! 3. Провайдер 2: YouTube Direct — Windows `yt-dlp` (если установлен рядом с `.exe`, в `%LOCALAPPDATA%\spotirust` или в `PATH`)
//!    + кроссплатформенный InnerTube API (`IOS` / `ANDROID` / `ANDROID_VR`) с отбором `audio/mp4` из `adaptiveFormats`.
//! 4. Провайдер 3: параллельный опрос живых зеркал Piped / Invidious.
//! 5. Локальный Range-прокси HTTP-сервер на `127.0.0.1` (CORS-free, `GET`/`HEAD`/`OPTIONS`, умные чанки при 403)
//!    для прямого двухдекового HTML5 `<audio>` (`#sp-audio-0` / `#sp-audio-1`) — полностью без YouTube `<iframe>`.

use crate::auth::WEB_UA;
use regex::Regex;
use reqwest::header::{CONTENT_TYPE, ORIGIN, RANGE, USER_AGENT};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{Mutex, RwLock};
use tokio::task::JoinSet;

const MEMORY_CACHE_TTL: Duration = Duration::from_secs(2 * 3600);
const DISK_URL_TTL_SECS: u64 = 90 * 60;
const DISK_CACHE_SCHEMA_VER: u32 = 3;
const VISIONOS_UA: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 15_7_3) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.0 Safari/605.1.15";

const JIOSAAVN_ENDPOINTS: &[&str] = &[
    "https://saavn.sumit.co/api/search/songs",
    "https://saavn.dev/api/search/songs",
    "https://jiosaavn-api-privatecvc2.vercel.app/search/songs",
];

const PIPED_INSTANCES: &[&str] = &[
    "https://api.piped.private.coffee",
    "https://pipedapi.kavin.rocks",
    "https://pipedapi.tokhmi.xyz",
    "https://pipedapi.adminforge.de",
];

const INVIDIOUS_INSTANCES: &[&str] = &[
    "https://inv.nadeko.net",
    "https://yewtu.be",
    "https://invidious.nerdvpn.de",
    "https://yt.chocolatemoo53.com",
];

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum AudioProvider {
    JioSaavn,
    SoundCloud,
    YtDlp,
    InnerTube,
    Piped,
    Invidious,
}

impl AudioProvider {
    pub fn as_str(&self) -> &'static str {
        match self {
            AudioProvider::JioSaavn => "JioSaavn",
            AudioProvider::SoundCloud => "SoundCloud",
            AudioProvider::YtDlp => "yt-dlp",
            AudioProvider::InnerTube => "InnerTube",
            AudioProvider::Piped => "Piped",
            AudioProvider::Invidious => "Invidious",
        }
    }
}

/// Готовый к воспроизведению трек (аналог `SourcedTrack` в Spotube):
/// содержит основной локальный Range-прокси URL и резервные URL кандидатов (siblings) на случай 403/ошибки `<audio>`.
#[derive(Clone, Debug, Serialize)]
pub struct SourcedTrack {
    #[serde(rename = "streamUrl")]
    pub stream_url: String,
    #[serde(rename = "fallbackUrls")]
    pub fallback_urls: Vec<String>,
    pub provider: String,
    #[serde(rename = "matchedId")]
    pub matched_id: String,
    #[serde(rename = "matchedTitle")]
    pub matched_title: String,
    #[serde(rename = "matchedArtist")]
    pub matched_artist: String,
    #[serde(rename = "durationSec")]
    pub duration_sec: u64,
    pub score: i32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct DiskMatchEntry {
    #[serde(default)]
    schema_ver: u32,
    provider: AudioProvider,
    matched_id: String,
    matched_title: String,
    matched_artist: String,
    duration_sec: u64,
    score: i32,
    audio_url: String,
    user_agent: String,
    cached_at_unix: u64,
}

#[derive(Clone, Debug)]
enum ProxyStreamTarget {
    Upstream {
        url: String,
        ua: String,
        created: Instant,
    },
    Buffered {
        data: Arc<Vec<u8>>,
        content_type: String,
        created: Instant,
    },
}

impl ProxyStreamTarget {
    fn created(&self) -> Instant {
        match self {
            ProxyStreamTarget::Upstream { created, .. } => *created,
            ProxyStreamTarget::Buffered { created, .. } => *created,
        }
    }
}

#[derive(Clone, Debug)]
struct MatchCandidate {
    id: String,
    title: String,
    artist_or_channel: String,
    duration_sec: Option<u64>,
    is_ytm_song: bool,
    direct_url: Option<String>,
    user_agent: String,
    quality_tag: String,
}

#[derive(Clone, Debug)]
struct EvaluatedCandidate {
    cand: MatchCandidate,
    result: Result<i32, &'static str>,
    order: usize,
}

fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Единый глобальный `reqwest::Client` на всё аудио-подсистему (общий TLS/HTTP2 keep-alive пул экономит 300–800 мс на трек).
fn shared_client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .user_agent(WEB_UA)
            .tcp_nodelay(true)
            .pool_idle_timeout(Duration::from_secs(90))
            .pool_max_idle_per_host(16)
            .connect_timeout(Duration::from_secs(3))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new())
    })
}

fn http_client() -> &'static reqwest::Client {
    shared_client()
}

fn stream_client() -> &'static reqwest::Client {
    shared_client()
}

fn yt_visitor_cache() -> &'static RwLock<Option<(String, Instant)>> {
    static CACHE: OnceLock<RwLock<Option<(String, Instant)>>> = OnceLock::new();
    CACHE.get_or_init(|| RwLock::new(None))
}

fn yt_visitor_lock() -> &'static Mutex<()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
}

/// Получает и кэширует `X-Goog-Visitor-Id` YouTube (нужен для быстрого `VISIONOS 1.02` InnerTube без 403).
/// Предпрогревается на старте приложения -> 0 мс на клике по треку.
async fn get_yt_visitor_data(force_refresh: bool) -> Option<String> {
    if !force_refresh {
        if let Some((v, ts)) = yt_visitor_cache().read().await.clone() {
            if ts.elapsed() < Duration::from_secs(4 * 3600) {
                return Some(v);
            }
        }
    }

    let _guard = yt_visitor_lock().lock().await;
    if !force_refresh {
        if let Some((v, ts)) = yt_visitor_cache().read().await.clone() {
            if ts.elapsed() < Duration::from_secs(4 * 3600) {
                return Some(v);
            }
        }
    }

    let t0 = Instant::now();
    let resp = tokio::time::timeout(
        Duration::from_secs(4),
        shared_client()
            .get("https://www.youtube.com/sw.js_data")
            .header(USER_AGENT, VISIONOS_UA)
            .send(),
    )
    .await
    .ok()?
    .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let text = tokio::time::timeout(Duration::from_secs(3), resp.text())
        .await
        .ok()?
        .ok()?;
    static RE_VIS: OnceLock<Regex> = OnceLock::new();
    let re = RE_VIS.get_or_init(|| Regex::new(r#""(Cg[A-Za-z0-9_\-%]{18,})""#).unwrap());
    let visitor = re.captures(&text).map(|c| c[1].to_string())?;
    *yt_visitor_cache().write().await = Some((visitor.clone(), Instant::now()));
    eprintln!(
        "[AUDIO][prewarm] yt visitorData ready in {}ms (len={})",
        t0.elapsed().as_millis(),
        visitor.len()
    );
    Some(visitor)
}

/// Фоновый предпрогрев на старте приложения: прокси 127.0.0.1 + YouTube visitorData + SoundCloud client_id + yt-dlp резерв.
pub async fn prewarm_audio_engines() {
    let (_, _, _, _) = tokio::join!(
        ensure_proxy_server_port(),
        get_yt_visitor_data(false),
        get_soundcloud_client_id(),
        ensure_ytdlp_ready(),
    );
}

fn memory_cache() -> &'static RwLock<HashMap<String, (SourcedTrack, Instant)>> {
    static CACHE: OnceLock<RwLock<HashMap<String, (SourcedTrack, Instant)>>> = OnceLock::new();
    CACHE.get_or_init(|| RwLock::new(HashMap::new()))
}

fn disk_cache_path() -> Option<PathBuf> {
    let base = dirs::data_local_dir().or_else(dirs::config_dir)?;
    Some(base.join("spotirust").join("match_cache.json"))
}

fn disk_cache_mem() -> &'static RwLock<Option<HashMap<String, DiskMatchEntry>>> {
    static CACHE: OnceLock<RwLock<Option<HashMap<String, DiskMatchEntry>>>> = OnceLock::new();
    CACHE.get_or_init(|| RwLock::new(None))
}

async fn load_disk_cache() -> HashMap<String, DiskMatchEntry> {
    if let Some(cached) = disk_cache_mem().read().await.as_ref() {
        return cached.clone();
    }
    let loaded = disk_cache_path()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|s| serde_json::from_str::<HashMap<String, DiskMatchEntry>>(&s).ok())
        .unwrap_or_default();
    *disk_cache_mem().write().await = Some(loaded.clone());
    loaded
}

async fn save_disk_match(track_id: &str, entry: DiskMatchEntry) {
    if track_id.trim().is_empty() {
        return;
    }
    let mut map = load_disk_cache().await;
    map.insert(track_id.to_string(), entry);
    if map.len() > 1500 {
        let mut items: Vec<(String, u64)> = map
            .iter()
            .map(|(k, v)| (k.clone(), v.cached_at_unix))
            .collect();
        items.sort_by_key(|(_, ts)| *ts);
        for (old_k, _) in items.into_iter().take(300) {
            map.remove(&old_k);
        }
    }
    *disk_cache_mem().write().await = Some(map.clone());
    if let Some(path) = disk_cache_path() {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string(&map) {
            let _ = std::fs::write(path, json);
        }
    }
}

fn proxy_stream_map() -> &'static RwLock<HashMap<String, ProxyStreamTarget>> {
    static MAP: OnceLock<RwLock<HashMap<String, ProxyStreamTarget>>> = OnceLock::new();
    MAP.get_or_init(|| RwLock::new(HashMap::new()))
}

static NEXT_PROXY_KEY: AtomicU64 = AtomicU64::new(1);

fn fastest_mirror() -> &'static RwLock<Option<String>> {
    static MIRROR: OnceLock<RwLock<Option<String>>> = OnceLock::new();
    MIRROR.get_or_init(|| RwLock::new(None))
}

fn proxy_server_port() -> &'static Mutex<Option<u16>> {
    static PORT: OnceLock<Mutex<Option<u16>>> = OnceLock::new();
    PORT.get_or_init(|| Mutex::new(None))
}

/// Поднимает локальный Range-прокси сервер на `127.0.0.1` (CORS-free потоки для `<audio>`).
pub async fn ensure_proxy_server_port() -> Result<u16, String> {
    let mut guard = proxy_server_port().lock().await;
    if let Some(p) = *guard {
        return Ok(p);
    }

    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .map_err(|e| format!("Не удалось поднять локальный аудио-прокси: {e}"))?;
    let port = listener
        .local_addr()
        .map_err(|e| e.to_string())?
        .port();

    tokio::spawn(async move {
        loop {
            match listener.accept().await {
                Ok((socket, _)) => {
                    tokio::spawn(handle_proxy_http(socket));
                }
                Err(_) => tokio::time::sleep(Duration::from_millis(50)).await,
            }
        }
    });

    *guard = Some(port);
    Ok(port)
}

async fn register_proxy_stream(url: String, ua: String) -> Option<String> {
    let port = ensure_proxy_server_port().await.ok()?;
    let id = NEXT_PROXY_KEY.fetch_add(1, Ordering::Relaxed);
    let key = format!("s{id}");
    {
        let mut map = proxy_stream_map().write().await;
        if map.len() > 250 {
            let cutoff = Duration::from_secs(90 * 60);
            map.retain(|_, v| v.created().elapsed() < cutoff);
        }
        map.insert(
            key.clone(),
            ProxyStreamTarget::Upstream {
                url,
                ua,
                created: Instant::now(),
            },
        );
    }
    Some(format!("http://127.0.0.1:{port}/stream?key={key}"))
}

async fn register_buffered_stream(data: Vec<u8>, content_type: &str) -> Option<String> {
    if data.is_empty() {
        return None;
    }
    let port = ensure_proxy_server_port().await.ok()?;
    let id = NEXT_PROXY_KEY.fetch_add(1, Ordering::Relaxed);
    let key = format!("b{id}");
    {
        let mut map = proxy_stream_map().write().await;
        // Ограничиваем количество буферизованных аудиотреков в RAM (до ~24 треков ~70-90 МБ)
        let mut buf_keys: Vec<(String, Instant)> = map
            .iter()
            .filter_map(|(k, v)| match v {
                ProxyStreamTarget::Buffered { created, .. } => Some((k.clone(), *created)),
                _ => None,
            })
            .collect();
        if buf_keys.len() >= 24 {
            buf_keys.sort_by_key(|(_, ts)| *ts);
            let drop_n = buf_keys.len() - 20;
            for (old_k, _) in buf_keys.into_iter().take(drop_n) {
                map.remove(&old_k);
            }
        }
        map.insert(
            key.clone(),
            ProxyStreamTarget::Buffered {
                data: Arc::new(data),
                content_type: content_type.to_string(),
                created: Instant::now(),
            },
        );
    }
    Some(format!("http://127.0.0.1:{port}/stream?key={key}"))
}

async fn serve_buffered_to_socket(
    mut socket: TcpStream,
    data: Arc<Vec<u8>>,
    content_type: &str,
    range_hdr: Option<String>,
    head_only: bool,
) {
    let total = data.len();
    if total == 0 {
        let _ = socket
            .write_all(b"HTTP/1.1 404 Not Found\r\nAccess-Control-Allow-Origin: *\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
            .await;
        return;
    }

    let (status_line, start, end, content_range_hdr) = if let Some(ref rh) = range_hdr {
        if let Some(spec) = rh.trim().strip_prefix("bytes=") {
            let first_range = spec.split(',').next().unwrap_or("").trim();
            if let Some((s_str, e_str)) = first_range.split_once('-') {
                let s_str = s_str.trim();
                let e_str = e_str.trim();
                let parsed = if s_str.is_empty() {
                    // bytes=-SUFFIX
                    e_str.parse::<usize>().ok().map(|suf| {
                        let start = total.saturating_sub(suf);
                        (start, total - 1)
                    })
                } else {
                    s_str.parse::<usize>().ok().map(|s| {
                        let e = if e_str.is_empty() {
                            total - 1
                        } else {
                            e_str.parse::<usize>().unwrap_or(total - 1).min(total - 1)
                        };
                        (s, e)
                    })
                };
                match parsed {
                    Some((s, e)) if s < total && s <= e => (
                        "HTTP/1.1 206 Partial Content",
                        s,
                        e,
                        Some(format!("Content-Range: bytes {s}-{e}/{total}\r\n")),
                    ),
                    _ => {
                        let resp = format!(
                            "HTTP/1.1 416 Range Not Satisfiable\r\nContent-Range: bytes */{total}\r\nAccess-Control-Allow-Origin: *\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                        );
                        let _ = socket.write_all(resp.as_bytes()).await;
                        return;
                    }
                }
            } else {
                ("HTTP/1.1 200 OK", 0, total - 1, None)
            }
        } else {
            ("HTTP/1.1 200 OK", 0, total - 1, None)
        }
    } else {
        ("HTTP/1.1 200 OK", 0, total - 1, None)
    };

    let len = end - start + 1;
    let mut header = format!(
        "{status_line}\r\nContent-Type: {content_type}\r\nAccept-Ranges: bytes\r\nAccess-Control-Allow-Origin: *\r\nAccess-Control-Allow-Headers: Range\r\nAccess-Control-Expose-Headers: Content-Range, Content-Length, Accept-Ranges\r\nContent-Length: {len}\r\n"
    );
    if let Some(cr) = content_range_hdr {
        header.push_str(&cr);
    }
    header.push_str("Connection: close\r\n\r\n");

    if socket.write_all(header.as_bytes()).await.is_err() || head_only {
        return;
    }
    let slice = &data[start..=end];
    for chunk in slice.chunks(65536) {
        if socket.write_all(chunk).await.is_err() {
            break;
        }
    }
}

async fn handle_proxy_http(mut socket: TcpStream) {
    let mut buf = [0u8; 4096];
    let Ok(Ok(n)) = tokio::time::timeout(Duration::from_secs(4), socket.read(&mut buf)).await else {
        return;
    };
    if n == 0 {
        return;
    }
    let req = String::from_utf8_lossy(&buf[..n]);
    let mut first_parts = req.lines().next().unwrap_or_default().split_whitespace();
    let method = first_parts.next().unwrap_or("GET");
    let path = first_parts.next().unwrap_or("/");

    if method.eq_ignore_ascii_case("OPTIONS") {
        let _ = socket
            .write_all(b"HTTP/1.1 204 No Content\r\nAccess-Control-Allow-Origin: *\r\nAccess-Control-Allow-Methods: GET, HEAD, OPTIONS\r\nAccess-Control-Allow-Headers: Range\r\nConnection: close\r\n\r\n")
            .await;
        return;
    }
    let head_only = method.eq_ignore_ascii_case("HEAD");

    let Some(query) = path.strip_prefix("/stream?") else {
        let _ = socket
            .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
            .await;
        return;
    };

    let key = query
        .split('&')
        .find_map(|kv| kv.strip_prefix("key="))
        .and_then(|v| urlencoding::decode(v).ok())
        .map(|s| s.into_owned())
        .unwrap_or_default();

    let range_hdr = req.lines().find_map(|line| {
        let (k, v) = line.split_once(':')?;
        if k.eq_ignore_ascii_case("range") {
            Some(v.trim().to_string())
        } else {
            None
        }
    });

    let target = proxy_stream_map().read().await.get(&key).cloned();
    let Some(t) = target else {
        let _ = socket
            .write_all(b"HTTP/1.1 404 Not Found\r\nAccess-Control-Allow-Origin: *\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
            .await;
        return;
    };

    match t {
        ProxyStreamTarget::Upstream { url, ua, .. } => {
            stream_upstream_to_socket(socket, &url, &ua, range_hdr, head_only).await;
        }
        ProxyStreamTarget::Buffered {
            data, content_type, ..
        } => {
            serve_buffered_to_socket(socket, data, &content_type, range_hdr, head_only).await;
        }
    }
}

/// Проксирует поток с поддержкой `Range` (перемотка) и CORS.
/// Для `googlevideo.com`, если открытый запрос без верхней границы (`bytes=0-`) получил 403,
/// автоматически повторяет с ограниченным чанком `bytes={start}-{start+499999}` (`206 Partial Content`).
async fn stream_upstream_to_socket(
    mut socket: TcpStream,
    audio_url: &str,
    ua: &str,
    range_hdr: Option<String>,
    head_only: bool,
) {
    let mut req = if head_only {
        stream_client().head(audio_url).header(USER_AGENT, ua)
    } else {
        stream_client().get(audio_url).header(USER_AGENT, ua)
    };
    if let Some(ref r) = range_hdr {
        req = req.header(RANGE, r);
    }

    let mut resp = match req.send().await {
        Ok(r) => r,
        Err(_) => {
            let _ = socket
                .write_all(b"HTTP/1.1 502 Bad Gateway\r\nAccess-Control-Allow-Origin: *\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                .await;
            return;
        }
    };

    // Если googlevideo вернул 403 на открытый Range (например `bytes=0-` или без Range) — пробуем ограниченный чанк 500 КБ
    if resp.status().as_u16() == 403 && !head_only && audio_url.contains("googlevideo.com") {
        let start_byte: u64 = range_hdr
            .as_deref()
            .and_then(|r| r.strip_prefix("bytes="))
            .and_then(|r| r.split('-').next())
            .and_then(|s| s.trim().parse::<u64>().ok())
            .unwrap_or(0);
        let bounded = format!("bytes={start_byte}-{}", start_byte + 499_999);
        if let Ok(r2) = stream_client()
            .get(audio_url)
            .header(USER_AGENT, ua)
            .header(RANGE, &bounded)
            .send()
            .await
        {
            resp = r2;
        }
    }

    let status_code = resp.status().as_u16();
    if status_code >= 400 {
        let _ = socket
            .write_all(b"HTTP/1.1 502 Bad Gateway\r\nAccess-Control-Allow-Origin: *\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
            .await;
        return;
    }

    let status_line = if status_code == 206 {
        "HTTP/1.1 206 Partial Content"
    } else {
        "HTTP/1.1 200 OK"
    };
    let content_type = resp
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("audio/mp4");
    let mut header = format!(
        "{status_line}\r\nContent-Type: {content_type}\r\nAccept-Ranges: bytes\r\nAccess-Control-Allow-Origin: *\r\nAccess-Control-Allow-Headers: Range\r\nAccess-Control-Expose-Headers: Content-Range, Content-Length, Accept-Ranges\r\n"
    );
    if let Some(cl) = resp
        .headers()
        .get("content-length")
        .and_then(|v| v.to_str().ok())
    {
        header.push_str(&format!("Content-Length: {cl}\r\n"));
    }
    if let Some(cr) = resp
        .headers()
        .get("content-range")
        .and_then(|v| v.to_str().ok())
    {
        header.push_str(&format!("Content-Range: {cr}\r\n"));
    }
    header.push_str("Connection: close\r\n\r\n");

    if socket.write_all(header.as_bytes()).await.is_err() || head_only {
        return;
    }

    while let Ok(Some(chunk)) = resp.chunk().await {
        if socket.write_all(&chunk).await.is_err() {
            break;
        }
    }
}

/// Быстрая валидация прямой ссылки: `Range: bytes=0-1` (таймаут 2с), отбрасывает 403/404/5xx.
async fn validate_stream_url(url: &str, ua: &str) -> bool {
    let req = stream_client()
        .get(url)
        .header(USER_AGENT, ua)
        .header(RANGE, "bytes=0-1")
        .send();
    match tokio::time::timeout(Duration::from_secs(2), req).await {
        Ok(Ok(resp)) => resp.status().is_success() || resp.status().as_u16() == 206,
        _ => false,
    }
}

/// Полная валидация аудиопотока: для `googlevideo.com` дополнительно проверяет смещение 1.5 МБ
/// (`206` или `416` для коротких файлов = поток НЕ режется YouTube 403 на 0:56!).
async fn validate_full_stream_url(url: &str, ua: &str) -> bool {
    if !validate_stream_url(url, ua).await {
        return false;
    }
    if url.contains("googlevideo.com") {
        let req2 = stream_client()
            .get(url)
            .header(USER_AGENT, ua)
            .header(RANGE, "bytes=1500000-1500001")
            .send();
        return match tokio::time::timeout(Duration::from_secs(2), req2).await {
            Ok(Ok(resp)) => {
                let code = resp.status().as_u16();
                code == 200 || code == 206 || code == 416
            }
            _ => false,
        };
    }
    true
}

// ============================================================================
// МАТЧИНГ-АЛГОРИТМ ПО МОДЕЛИ SPOTUBE (`MatchAlgorithm`)
// ============================================================================

pub fn parse_duration_text(raw: &str) -> Option<u64> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let mut total: u64 = 0;
    let mut count = 0usize;
    for part in trimmed.split(':') {
        let val = part.trim().parse::<u64>().ok()?;
        total = total.checked_mul(60)?.checked_add(val)?;
        count += 1;
    }
    if count >= 2 && total > 0 {
        Some(total)
    } else {
        None
    }
}

fn decode_basic_entities(s: &str) -> String {
    s.replace("&quot;", "\"")
        .replace("&amp;", "&")
        .replace("&#039;", "'")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
}

fn normalize_text(s: &str) -> String {
    s.to_lowercase()
        .replace('ё', "е")
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn extract_tokens(s: &str) -> Vec<String> {
    let norm = normalize_text(s);
    let mut out = Vec::new();
    for w in norm.split_whitespace() {
        if w.chars().count() >= 2 && !matches!(w, "feat" | "ft" | "the" | "and" | "prod") {
            out.push(w.to_string());
        }
    }
    if out.is_empty() {
        for w in norm.split_whitespace() {
            out.push(w.to_string());
        }
    }
    out
}

fn translit_ru_to_lat(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            'а' => out.push('a'),
            'б' => out.push('b'),
            'в' => out.push('v'),
            'г' => out.push('g'),
            'д' => out.push('d'),
            'е' | 'ё' | 'э' => out.push('e'),
            'ж' => out.push_str("zh"),
            'з' => out.push('z'),
            'и' | 'й' | 'ы' => out.push('i'),
            'к' => out.push('k'),
            'л' => out.push('l'),
            'м' => out.push('m'),
            'н' => out.push('n'),
            'о' => out.push('o'),
            'п' => out.push('p'),
            'р' => out.push('r'),
            'с' => out.push('s'),
            'т' => out.push('t'),
            'у' => out.push('u'),
            'ф' => out.push('f'),
            'х' => out.push_str("kh"),
            'ц' => out.push_str("ts"),
            'ч' => out.push_str("ch"),
            'ш' => out.push_str("sh"),
            'щ' => out.push_str("shch"),
            'ю' => out.push_str("yu"),
            'я' => out.push_str("ya"),
            'ь' | 'ъ' => {}
            _ => out.push(ch),
        }
    }
    out
}

fn contains_token_or_translit(haystack_norm: &str, haystack_lat: &str, token: &str) -> bool {
    if token.chars().count() <= 2 {
        if haystack_norm.contains(&format!(" {token} ")) {
            return true;
        }
        let tok_lat = translit_ru_to_lat(token);
        return !tok_lat.is_empty() && haystack_lat.contains(&format!(" {tok_lat} "));
    }
    if haystack_norm.contains(token) {
        return true;
    }
    let tok_lat = translit_ru_to_lat(token);
    tok_lat.len() >= 3 && haystack_lat.contains(&tok_lat)
}

/// Алгоритм точного матчинга (по модели Spotube `MatchAlgorithm`):
/// - Жёстко отбрасывает кандидатов без совпадения названия ИЛИ без совпадения артиста.
/// - Точное совпадение названия + приоритет `- Topic`, `VEVO`, официальному каналу и YouTube Music Songs.
/// - Допуск длительности ±10–15с (`+45` / `+25`), при разнице > 30с — жёсткий штраф (`-140`).
/// - Жёсткий штраф (`-100`) за `slowed`, `reverb`, `sped up`, `nightcore`, `remix`, `cover`, `karaoke`, `instrumental`,
///   `live`, `concert`, `8d`, `mashup`, `acoustic`, `клип`, если их нет в оригинальном названии из Spotify.
fn score_candidate(
    cand: &MatchCandidate,
    expected_duration_sec: u64,
    artist: &str,
    track_title: &str,
) -> Result<i32, &'static str> {
    let mut score: i32 = 0;

    let Some(dur) = cand.duration_sec else {
        return Err("no_duration_or_live");
    };

    let clean_target_title = crate::lyrics::clean_track_title(track_title);
    let title_tokens = extract_tokens(&clean_target_title);
    let primary_artist = crate::artist::primary_artist_name(artist);
    let primary_artist_tokens = extract_tokens(&primary_artist);
    let all_artist_tokens = extract_tokens(artist);

    let cand_title_norm = format!(" {} ", normalize_text(&cand.title));
    let cand_channel_norm = format!(" {} ", normalize_text(&cand.artist_or_channel));
    let cand_combined_norm = format!("{cand_title_norm}{cand_channel_norm}");
    let cand_title_lat = format!(" {} ", translit_ru_to_lat(&cand_title_norm));
    let cand_combined_lat = format!(" {} ", translit_ru_to_lat(&cand_combined_norm));

    let query_combined_norm = format!(
        " {} {} ",
        normalize_text(artist),
        normalize_text(track_title)
    );

    // 1. Проверка ключевых слов названия
    let mut title_matched = 0usize;
    for tok in &title_tokens {
        if contains_token_or_translit(&cand_title_norm, &cand_title_lat, tok) {
            title_matched += 1;
        }
    }
    if !title_tokens.is_empty() {
        if title_matched == 0 {
            return Err("no_title_match");
        }
        if title_matched == title_tokens.len() {
            score += 140;
            if normalize_text(&cand.title) == normalize_text(&clean_target_title) {
                score += 40;
            }
        } else if title_matched * 2 >= title_tokens.len() {
            score += 75;
        } else {
            return Err("weak_title_match");
        }
    }

    // 2. Жёсткая проверка основного или любого артиста трека
    let primary_artist_matched = primary_artist_tokens
        .iter()
        .any(|tok| contains_token_or_translit(&cand_combined_norm, &cand_combined_lat, tok));
    let any_artist_matched = primary_artist_matched
        || all_artist_tokens
            .iter()
            .any(|tok| contains_token_or_translit(&cand_combined_norm, &cand_combined_lat, tok));

    if !all_artist_tokens.is_empty() && !any_artist_matched {
        return Err("no_artist_match");
    }

    let ch_lc = cand.artist_or_channel.to_lowercase();
    let is_official_channel = ch_lc.ends_with("- topic")
        || ch_lc.contains(" - topic")
        || ch_lc.contains("vevo")
        || primary_artist_tokens
            .first()
            .map(|a| {
                contains_token_or_translit(
                    &cand_channel_norm,
                    &translit_ru_to_lat(&cand_channel_norm),
                    a,
                )
            })
            .unwrap_or(false);

    if is_official_channel && primary_artist_matched {
        score += 65;
    } else if primary_artist_matched {
        score += 45;
    } else if any_artist_matched {
        score += 20;
    }

    // 3. Приоритет официальному каталогу YouTube Music (Songs) и official audio
    if cand.is_ytm_song && title_matched > 0 && any_artist_matched {
        score += 100;
    }
    let vt_raw = cand.title.to_lowercase().replace('ё', "е");
    if vt_raw.contains("official audio") || vt_raw.contains("official music") {
        score += 20;
    }

    // 4. Сравнение длительности с duration_ms из Spotify
    if expected_duration_sec > 0 {
        if expected_duration_sec >= 90 && dur < 55 {
            return Err("short_teaser");
        }
        let diff = dur.abs_diff(expected_duration_sec);
        if diff <= 5 {
            score += 45;
        } else if diff <= 15 {
            score += 25;
        } else if diff > 30 {
            score -= 140;
        }
    } else if dur < 55 {
        score -= 160;
    }

    // 5. Жёсткий отсев караоке/трибьютов/колыбельных, которых нет в оригинале из Spotify
    const HARD_REJECT_WORDS: &[&str] = &[
        "karaoke",
        "караоке",
        "made popular by",
        "in the style of",
        "originally performed by",
        "vocal version",
        "lullaby",
        "lullabies",
        "tribute",
        "реакция",
        "reaction",
        "разбор",
        "type beat",
        "тайп бит",
    ];
    for kw in HARD_REJECT_WORDS {
        if (vt_raw.contains(kw) || cand_combined_norm.contains(kw))
            && !query_combined_norm.contains(kw)
        {
            return Err("karaoke_or_tribute");
        }
    }

    // 6. Жёсткий штраф за ремиксы/каверы/замедления, которых нет в оригинале из Spotify
    const JUNK_WORDS: &[&str] = &[
        "slowed",
        "reverb",
        "sped up",
        "nightcore",
        "remix",
        "ремикс",
        "cover",
        "covers",
        "кавер",
        "karaoke",
        "караоке",
        "instrumental",
        "минус",
        "techno",
        "ambient",
        "piano",
        "lofi",
        "lo-fi",
        "tribute",
        "lullaby",
        "lullabies",
        "music box",
        "sleep",
        "soothing",
        "ringtone",
        "8-bit",
        "live",
        "concert",
        "концерт",
        "8d",
        "mashup",
        "мэшап",
        "bass boosted",
        "acoustic",
        "акустик",
        "клип",
        "выступление",
        " ai ",
        " ии ",
        "suno",
        "udio",
        "нейросет",
        "shorts",
        "teaser",
        "тизер",
        "snippet",
        "сниппет",
        "1 hour",
    ];
    for kw in JUNK_WORDS {
        let in_cand = if kw.starts_with(' ') || kw.ends_with(' ') {
            cand_combined_norm.contains(kw)
        } else {
            vt_raw.contains(kw) || cand_combined_norm.contains(kw)
        };
        let in_orig = query_combined_norm.contains(kw);
        if in_cand && !in_orig {
            score -= 100;
        }
    }

    Ok(score)
}

fn evaluate_and_rank(
    candidates: Vec<MatchCandidate>,
    expected_duration_sec: u64,
    artist: &str,
    track_title: &str,
    min_score: i32,
) -> (Vec<(MatchCandidate, i32)>, Vec<EvaluatedCandidate>) {
    let mut best_by_id: HashMap<String, EvaluatedCandidate> = HashMap::new();

    for (idx, c) in candidates.into_iter().enumerate() {
        let res = score_candidate(&c, expected_duration_sec, artist, track_title);
        let key = if c.id.is_empty() {
            format!("idx-{idx}")
        } else {
            c.id.clone()
        };
        let entry = EvaluatedCandidate {
            cand: c,
            result: res,
            order: idx,
        };
        best_by_id
            .entry(key)
            .and_modify(|existing| {
                let replace = match (existing.result, res) {
                    (Err(_), Ok(_)) => true,
                    (Ok(old), Ok(new)) => new > old,
                    _ => false,
                };
                if replace {
                    *existing = entry.clone();
                }
            })
            .or_insert(entry);
    }

    let mut evaluated: Vec<EvaluatedCandidate> = best_by_id.into_values().collect();
    evaluated.sort_by(|a, b| match (a.result, b.result) {
        (Ok(sa), Ok(sb)) => sb.cmp(&sa).then_with(|| a.order.cmp(&b.order)),
        (Ok(_), Err(_)) => std::cmp::Ordering::Less,
        (Err(_), Ok(_)) => std::cmp::Ordering::Greater,
        (Err(_), Err(_)) => a.order.cmp(&b.order),
    });

    let accepted: Vec<(MatchCandidate, i32)> = evaluated
        .iter()
        .filter_map(|e| match e.result {
            Ok(sc) if sc >= min_score => Some((e.cand.clone(), sc)),
            _ => None,
        })
        .take(8)
        .collect();

    (accepted, evaluated)
}

// ============================================================================
// ИСТОЧНИК 1: JIOSAAVN API (320kbps / 160kbps m4a/mp4)
// ============================================================================

fn parse_jiosaavn_results(json: &serde_json::Value) -> Vec<MatchCandidate> {
    let items = json["data"]["results"]
        .as_array()
        .or_else(|| json["results"].as_array());
    let Some(items) = items else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for it in items.iter().take(8) {
        let title_raw = it["name"]
            .as_str()
            .or_else(|| it["title"].as_str())
            .unwrap_or_default();
        let title = decode_basic_entities(title_raw).trim().to_string();
        if title.is_empty() {
            continue;
        }
        let artists = if let Some(prim) = it["artists"]["primary"].as_array() {
            prim.iter()
                .filter_map(|a| a["name"].as_str())
                .map(decode_basic_entities)
                .collect::<Vec<_>>()
                .join(", ")
        } else if let Some(pa) = it["primaryArtists"].as_str() {
            decode_basic_entities(pa)
        } else {
            String::new()
        };
        let duration_sec = it["duration"]
            .as_u64()
            .or_else(|| it["duration"].as_str().and_then(|s| s.parse::<u64>().ok()))
            .filter(|&d| d > 0);

        let dl_arr = it["downloadUrl"].as_array();
        let best_dl = dl_arr.and_then(|arr| {
            let pick = |q: &str| {
                arr.iter().find_map(|d| {
                    let qual = d["quality"].as_str().unwrap_or_default();
                    let u = d["url"].as_str().or_else(|| d["link"].as_str())?;
                    if qual.contains(q) && u.starts_with("http") {
                        Some((u.to_string(), qual.to_string()))
                    } else {
                        None
                    }
                })
            };
            pick("320")
                .or_else(|| pick("160"))
                .or_else(|| pick("96"))
                .or_else(|| {
                    arr.iter().rev().find_map(|d| {
                        let u = d["url"].as_str().or_else(|| d["link"].as_str())?;
                        if u.starts_with("http") {
                            Some((
                                u.to_string(),
                                d["quality"].as_str().unwrap_or("audio").to_string(),
                            ))
                        } else {
                            None
                        }
                    })
                })
        });
        let Some((best_url, quality_tag)) = best_dl else {
            continue;
        };

        out.push(MatchCandidate {
            id: it["id"].as_str().unwrap_or_default().to_string(),
            title,
            artist_or_channel: artists,
            duration_sec,
            is_ytm_song: false,
            direct_url: Some(best_url),
            user_agent: WEB_UA.to_string(),
            quality_tag,
        });
    }
    out
}

async fn fetch_jiosaavn_endpoint(endpoint: &str, query: &str) -> Vec<MatchCandidate> {
    let url = format!("{endpoint}?query={}&limit=8", urlencoding::encode(query));
    let Ok(Ok(resp)) = tokio::time::timeout(Duration::from_secs(3), http_client().get(&url).send()).await else {
        return Vec::new();
    };
    if !resp.status().is_success() {
        return Vec::new();
    }
    let Ok(json) = resp.json::<serde_json::Value>().await else {
        return Vec::new();
    };
    parse_jiosaavn_results(&json)
}

async fn resolve_from_jiosaavn(
    artist: &str,
    title: &str,
    expected_duration_sec: u64,
) -> Option<Vec<(MatchCandidate, i32)>> {
    let primary_artist = crate::artist::primary_artist_name(artist);
    let clean_title = crate::lyrics::clean_track_title(title);
    let q = format!("{primary_artist} {clean_title}");

    let mut set = JoinSet::new();
    for &ep in JIOSAAVN_ENDPOINTS {
        let qs = q.clone();
        set.spawn(async move { fetch_jiosaavn_endpoint(ep, &qs).await });
    }

    let deadline = tokio::time::Instant::now() + Duration::from_millis(2400);
    while tokio::time::Instant::now() < deadline {
        let rem = deadline.saturating_duration_since(tokio::time::Instant::now());
        match tokio::time::timeout(rem, set.join_next()).await {
            Ok(Some(Ok(cands))) if !cands.is_empty() => {
                set.abort_all();
                let filtered: Vec<MatchCandidate> = cands
                    .into_iter()
                    .filter(|c| {
                        if expected_duration_sec == 0 {
                            return true;
                        }
                        c.duration_sec
                            .map(|d| d.abs_diff(expected_duration_sec) <= 15)
                            .unwrap_or(false)
                    })
                    .collect();
                let (accepted, _) =
                    evaluate_and_rank(filtered, expected_duration_sec, artist, title, 140);
                if !accepted.is_empty() {
                    return Some(accepted);
                }
                return None;
            }
            Ok(Some(_)) => {}
            Ok(None) | Err(_) => {
                set.abort_all();
                break;
            }
        }
    }
    None
}

// ============================================================================
// ИСТОЧНИК 2: SOUNDCLOUD API (160kbps НЕЗАШИФРОВАННЫЙ AAC fMP4 / PROGRESSIVE)
// ============================================================================

fn sc_client_id_cache() -> &'static RwLock<Option<(String, Instant)>> {
    static CACHE: OnceLock<RwLock<Option<(String, Instant)>>> = OnceLock::new();
    CACHE.get_or_init(|| RwLock::new(None))
}

async fn get_soundcloud_client_id() -> Option<String> {
    if let Some((cid, ts)) = sc_client_id_cache().read().await.clone() {
        if ts.elapsed() < Duration::from_secs(6 * 3600) {
            return Some(cid);
        }
    }

    let html = tokio::time::timeout(
        Duration::from_secs(4),
        http_client().get("https://soundcloud.com").send(),
    )
    .await
    .ok()?
    .ok()?
    .text()
    .await
    .ok()?;

    static RE_JS: OnceLock<Regex> = OnceLock::new();
    static RE_CID: OnceLock<Regex> = OnceLock::new();
    let re_js = RE_JS
        .get_or_init(|| Regex::new(r#"https://a-v2\.sndcdn\.com/assets/[0-9a-zA-Z\-]+\.js"#).unwrap());
    let re_cid = RE_CID.get_or_init(|| Regex::new(r#"client_id:"([a-zA-Z0-9]{20,40})""#).unwrap());

    let mut urls: Vec<String> = re_js.find_iter(&html).map(|m| m.as_str().to_string()).collect();
    urls.dedup();
    // Последние бандлы SoundCloud содержат client_id
    for js_url in urls.into_iter().rev().take(6) {
        if let Ok(Ok(resp)) =
            tokio::time::timeout(Duration::from_secs(3), http_client().get(&js_url).send()).await
        {
            if let Ok(js) = resp.text().await {
                if let Some(cap) = re_cid.captures(&js) {
                    let cid = cap[1].to_string();
                    *sc_client_id_cache().write().await = Some((cid.clone(), Instant::now()));
                    eprintln!("[SpotiRust][SoundCloud] extracted client_id={cid}");
                    return Some(cid);
                }
            }
        }
    }
    None
}

async fn download_soundcloud_hls_fmp4(m3u8_url: &str) -> Option<(Vec<u8>, &'static str)> {
    let m3u8_bytes = tokio::time::timeout(
        Duration::from_secs(5),
        stream_client()
            .get(m3u8_url)
            .header(USER_AGENT, WEB_UA)
            .send(),
    )
    .await
    .ok()?
    .ok()?
    .bytes()
    .await
    .ok()?;

    let txt = String::from_utf8_lossy(&m3u8_bytes);
    // Отбрасываем DRM / SAMPLE-AES зашифрованные потоки
    if txt.contains("#EXT-X-KEY") {
        return None;
    }

    static RE_MAP: OnceLock<Regex> = OnceLock::new();
    let re_map = RE_MAP.get_or_init(|| Regex::new(r#"#EXT-X-MAP:URI="([^"]+)""#).unwrap());
    let init_url = re_map.captures(&txt).map(|c| c[1].to_string());
    let seg_urls: Vec<String> = txt
        .lines()
        .map(str::trim)
        .filter(|l| l.starts_with("http"))
        .map(ToString::to_string)
        .collect();
    if seg_urls.is_empty() || seg_urls.len() > 140 {
        return None;
    }

    let mut all_urls: Vec<String> = Vec::with_capacity(seg_urls.len() + 1);
    let content_type = if let Some(iu) = init_url {
        all_urls.push(iu);
        "audio/mp4"
    } else {
        "audio/mpeg"
    };
    all_urls.extend(seg_urls);

    let total_parts = all_urls.len();
    let mut parts: Vec<Option<Vec<u8>>> = vec![None; total_parts];
    let mut queue = all_urls.into_iter().enumerate();
    let mut set = JoinSet::new();

    for _ in 0..10 {
        if let Some((idx, url)) = queue.next() {
            set.spawn(async move {
                let bytes = tokio::time::timeout(
                    Duration::from_secs(6),
                    stream_client().get(&url).header(USER_AGENT, WEB_UA).send(),
                )
                .await
                .ok()?
                .ok()?
                .error_for_status()
                .ok()?
                .bytes()
                .await
                .ok()?;
                Some((idx, bytes.to_vec()))
            });
        }
    }

    let deadline = tokio::time::Instant::now() + Duration::from_secs(12);
    while tokio::time::Instant::now() < deadline {
        let rem = deadline.saturating_duration_since(tokio::time::Instant::now());
        match tokio::time::timeout(rem, set.join_next()).await {
            Ok(Some(Ok(Some((idx, bytes))))) => {
                parts[idx] = Some(bytes);
                if let Some((nidx, nurl)) = queue.next() {
                    set.spawn(async move {
                        let bytes = tokio::time::timeout(
                            Duration::from_secs(6),
                            stream_client().get(&nurl).header(USER_AGENT, WEB_UA).send(),
                        )
                        .await
                        .ok()?
                        .ok()?
                        .error_for_status()
                        .ok()?
                        .bytes()
                        .await
                        .ok()?;
                        Some((nidx, bytes.to_vec()))
                    });
                }
            }
            Ok(Some(_)) => {
                set.abort_all();
                return None;
            }
            Ok(None) => break,
            Err(_) => {
                set.abort_all();
                return None;
            }
        }
    }

    let mut stitched = Vec::new();
    for p in parts {
        let bytes = p?;
        stitched.extend_from_slice(&bytes);
    }
    if stitched.len() < 16_384 {
        return None;
    }
    Some((stitched, content_type))
}

#[derive(Clone, Debug)]
struct ScResolved {
    proxy_url: String,
    id: String,
    title: String,
    artist: String,
    duration_sec: u64,
    score: i32,
}

async fn resolve_from_soundcloud(
    artist: &str,
    title: &str,
    expected_duration_sec: u64,
) -> Option<ScResolved> {
    let cid = get_soundcloud_client_id().await?;
    let primary_artist = crate::artist::primary_artist_name(artist);
    let clean_title = crate::lyrics::clean_track_title(title);
    let q = format!("{primary_artist} {clean_title}");
    let url = format!(
        "https://api-v2.soundcloud.com/search/tracks?q={}&client_id={}&limit=10",
        urlencoding::encode(&q),
        cid
    );

    let resp = tokio::time::timeout(Duration::from_secs(4), http_client().get(&url).send())
        .await
        .ok()?
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let json: serde_json::Value = resp.json().await.ok()?;
    let items = json["collection"].as_array()?;

    // Храним метаданные трансcode URL и track_authorization отдельно по id
    let mut meta_by_id: HashMap<String, (String, String, bool, String)> = HashMap::new();
    let mut cands = Vec::new();

    for item in items {
        let dur_ms = item["duration"].as_u64().unwrap_or(0);
        let dur_sec = dur_ms / 1000;
        if dur_sec < 45 {
            continue;
        }
        if expected_duration_sec > 0 && dur_sec.abs_diff(expected_duration_sec) > 18 {
            continue;
        }
        let Some(transcodings) = item["media"]["transcodings"].as_array() else {
            continue;
        };
        // Берём ТОЛЬКО незашифрованные потоки (protocol == "progressive" или "hls", snipped == false)
        let chosen_tc = transcodings
            .iter()
            .find(|tc| {
                tc["format"]["protocol"].as_str() == Some("progressive")
                    && tc["snipped"].as_bool() != Some(true)
            })
            .or_else(|| {
                transcodings.iter().find(|tc| {
                    tc["format"]["protocol"].as_str() == Some("hls")
                        && tc["format"]["mime_type"]
                            .as_str()
                            .unwrap_or_default()
                            .starts_with("audio/mp4")
                        && tc["snipped"].as_bool() != Some(true)
                })
            })
            .or_else(|| {
                transcodings.iter().find(|tc| {
                    tc["format"]["protocol"].as_str() == Some("hls")
                        && tc["snipped"].as_bool() != Some(true)
                })
            });
        let Some(tc) = chosen_tc else {
            continue;
        };
        let Some(tc_url) = tc["url"].as_str() else {
            continue;
        };
        let is_progressive = tc["format"]["protocol"].as_str() == Some("progressive");
        let preset = tc["preset"].as_str().unwrap_or("aac_160k").to_string();
        let ta = item["track_authorization"]
            .as_str()
            .unwrap_or_default()
            .to_string();
        let sc_id = item["id"].as_u64().map(|n| n.to_string()).unwrap_or_default();
        if sc_id.is_empty() {
            continue;
        }
        let sc_title = item["title"].as_str().unwrap_or_default().to_string();
        let sc_user = item["user"]["username"].as_str().unwrap_or_default().to_string();
        meta_by_id.insert(sc_id.clone(), (tc_url.to_string(), ta, is_progressive, preset.clone()));
        cands.push(MatchCandidate {
            id: sc_id,
            title: sc_title,
            artist_or_channel: sc_user,
            duration_sec: Some(dur_sec),
            is_ytm_song: false,
            direct_url: None,
            user_agent: WEB_UA.to_string(),
            quality_tag: preset,
        });
    }

    let (accepted, _) = evaluate_and_rank(cands, expected_duration_sec, artist, title, 180);
    for (cand, sc) in accepted.into_iter().take(2) {
        let Some((tc_url, ta, is_progressive, preset)) = meta_by_id.get(&cand.id).cloned() else {
            continue;
        };
        let mut resolve_url = format!("{tc_url}?client_id={cid}");
        if !ta.is_empty() {
            resolve_url.push_str(&format!("&track_authorization={}", urlencoding::encode(&ta)));
        }
        let Ok(Ok(r)) =
            tokio::time::timeout(Duration::from_secs(4), http_client().get(&resolve_url).send())
                .await
        else {
            continue;
        };
        if !r.status().is_success() {
            continue;
        }
        let Ok(j) = r.json::<serde_json::Value>().await else {
            continue;
        };
        let Some(media_url) = j["url"].as_str() else {
            continue;
        };

        if is_progressive {
            if validate_stream_url(media_url, WEB_UA).await {
                if let Some(proxy_url) =
                    register_proxy_stream(media_url.to_string(), WEB_UA.to_string()).await
                {
                    return Some(ScResolved {
                        proxy_url,
                        id: cand.id,
                        title: cand.title,
                        artist: cand.artist_or_channel,
                        duration_sec: cand.duration_sec.unwrap_or(expected_duration_sec),
                        score: sc,
                    });
                }
            }
        } else if let Some((stitched, ct)) = download_soundcloud_hls_fmp4(media_url).await {
            let kb = stitched.len() / 1024;
            if let Some(proxy_url) = register_buffered_stream(stitched, ct).await {
                eprintln!(
                    "[SpotiRust][SoundCloud] BUFFERED fMP4 {kb}KB ({preset}, {ct}) for \"{} - {}\"",
                    cand.artist_or_channel, cand.title
                );
                return Some(ScResolved {
                    proxy_url,
                    id: cand.id,
                    title: cand.title,
                    artist: cand.artist_or_channel,
                    duration_sec: cand.duration_sec.unwrap_or(expected_duration_sec),
                    score: sc,
                });
            }
        }
    }
    None
}

// ============================================================================
// ИСТОЧНИК 3A (WINDOWS): YT-DLP AUTO-ENGINE (АНАЛОГ YtDlpEngine В SPOTUBE)
// ============================================================================

#[cfg(target_os = "windows")]
fn ytdlp_download_lock() -> &'static Mutex<()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
}

#[cfg(target_os = "windows")]
fn find_ytdlp_binary() -> Option<PathBuf> {
    if let Ok(cur) = std::env::current_exe() {
        if let Some(dir) = cur.parent() {
            let local = dir.join("yt-dlp.exe");
            if local.exists() {
                return Some(local);
            }
        }
    }
    if let Some(data_dir) = dirs::data_local_dir() {
        let app_ytdlp = data_dir.join("spotirust").join("yt-dlp.exe");
        if app_ytdlp.exists() && std::fs::metadata(&app_ytdlp).map(|m| m.len() > 1_000_000).unwrap_or(false) {
            return Some(app_ytdlp);
        }
    }
    None
}

/// На Windows автоматически однократно скачивает официальный `yt-dlp.exe` в `%LOCALAPPDATA%\spotirust\yt-dlp.exe`,
/// если его нет рядом с `.exe` (как в Spotube `YtDlpEngine`).
#[cfg(target_os = "windows")]
pub async fn ensure_ytdlp_ready() -> Option<PathBuf> {
    if let Some(p) = find_ytdlp_binary() {
        return Some(p);
    }
    let _guard = ytdlp_download_lock().lock().await;
    if let Some(p) = find_ytdlp_binary() {
        return Some(p);
    }
    let dir = dirs::data_local_dir()?.join("spotirust");
    let _ = std::fs::create_dir_all(&dir);
    let target = dir.join("yt-dlp.exe");
    let tmp = dir.join("yt-dlp.exe.tmp");

    eprintln!("[SpotiRust][yt-dlp] Автозагрузка yt-dlp.exe в {}...", target.display());
    let resp = shared_client()
        .get("https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe")
        .timeout(Duration::from_secs(90))
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        eprintln!("[SpotiRust][yt-dlp] Не удалось скачать yt-dlp.exe: HTTP {}", resp.status());
        return None;
    }
    let bytes = resp.bytes().await.ok()?;
    if bytes.len() < 1_000_000 {
        return None;
    }
    if std::fs::write(&tmp, &bytes).is_ok() && std::fs::rename(&tmp, &target).is_ok() {
        eprintln!("[SpotiRust][yt-dlp] Готово ({} МБ)!", bytes.len() / 1_048_576);
        return Some(target);
    }
    let _ = std::fs::remove_file(&tmp);
    None
}

#[cfg(not(target_os = "windows"))]
pub async fn ensure_ytdlp_ready() -> Option<PathBuf> {
    None
}

#[cfg(target_os = "windows")]
async fn run_ytdlp_for_video(vid: &str, format_spec: &str) -> Option<(String, String)> {
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let bin = match find_ytdlp_binary() {
        Some(p) => p,
        None => PathBuf::from("yt-dlp"),
    };
    let watch_url = format!("https://www.youtube.com/watch?v={vid}");
    let mut cmd = tokio::process::Command::new(&bin);
    cmd.args([
        "--no-playlist",
        "--no-warnings",
        "-f",
        format_spec,
        "--dump-json",
        &watch_url,
    ])
    .creation_flags(CREATE_NO_WINDOW);

    let out = tokio::time::timeout(Duration::from_secs(10), cmd.output())
        .await
        .ok()?
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let stdout = String::from_utf8_lossy(&out.stdout);
    let line = stdout.lines().next()?;
    let v: serde_json::Value = serde_json::from_str(line).ok()?;
    let media_url = v["url"].as_str()?.to_string();
    let ua = v["http_headers"]["User-Agent"]
        .as_str()
        .unwrap_or(WEB_UA)
        .to_string();
    if validate_full_stream_url(&media_url, &ua).await {
        Some((media_url, ua))
    } else {
        None
    }
}

#[cfg(not(target_os = "windows"))]
async fn run_ytdlp_for_video(_vid: &str, _format_spec: &str) -> Option<(String, String)> {
    None
}

// ============================================================================
// ИСТОЧНИК 2B / 3: YOUTUBE MUSIC SEARCH + INNERTUBE + PIPED / INVIDIOUS
// ============================================================================

fn join_runs_text(val: &serde_json::Value) -> String {
    if let Some(s) = val["simpleText"].as_str() {
        return s.to_string();
    }
    if let Some(runs) = val["runs"].as_array() {
        let mut out = String::new();
        for r in runs {
            if let Some(t) = r["text"].as_str() {
                out.push_str(t);
            }
        }
        return out;
    }
    String::new()
}

fn collect_ytm_song_candidates(val: &serde_json::Value, out: &mut Vec<MatchCandidate>) {
    if out.len() >= 10 {
        return;
    }
    match val {
        serde_json::Value::Object(map) => {
            if let Some(item) = map.get("musicResponsiveListItemRenderer") {
                if let Some(vid) = item["playlistItemData"]["videoId"].as_str() {
                    if vid.len() == 11 {
                        let cols = item["flexColumns"].as_array();
                        let title = cols
                            .and_then(|c| c.first())
                            .map(|c| {
                                join_runs_text(&c["musicResponsiveListItemFlexColumnRenderer"]["text"])
                            })
                            .unwrap_or_default();
                        let meta_col = cols
                            .and_then(|c| c.get(1))
                            .map(|c| &c["musicResponsiveListItemFlexColumnRenderer"]["text"]);
                        let mut channel_parts = Vec::new();
                        let mut duration_sec = None;
                        if let Some(runs) = meta_col.and_then(|m| m["runs"].as_array()) {
                            for r in runs {
                                let txt = r["text"].as_str().unwrap_or_default().trim();
                                if txt.is_empty() || txt == "•" || txt == "·" {
                                    continue;
                                }
                                if let Some(d) = parse_duration_text(txt) {
                                    duration_sec = Some(d);
                                } else {
                                    channel_parts.push(txt.to_string());
                                }
                            }
                        }
                        out.push(MatchCandidate {
                            id: vid.to_string(),
                            title,
                            artist_or_channel: channel_parts.join(" "),
                            duration_sec,
                            is_ytm_song: true,
                            direct_url: None,
                            user_agent: WEB_UA.to_string(),
                            quality_tag: "ytm".to_string(),
                        });
                        if out.len() >= 10 {
                            return;
                        }
                    }
                }
            }
            for v in map.values() {
                collect_ytm_song_candidates(v, out);
                if out.len() >= 10 {
                    return;
                }
            }
        }
        serde_json::Value::Array(arr) => {
            for item in arr {
                collect_ytm_song_candidates(item, out);
                if out.len() >= 10 {
                    return;
                }
            }
        }
        _ => {}
    }
}

fn collect_yt_candidates(val: &serde_json::Value, out: &mut Vec<MatchCandidate>) {
    if out.len() >= 12 {
        return;
    }
    match val {
        serde_json::Value::Object(map) => {
            if let Some(vr) = map.get("videoRenderer") {
                if let Some(vid) = vr["videoId"].as_str() {
                    if vid.len() == 11 {
                        let title = join_runs_text(&vr["title"]);
                        let channel = {
                            let c = join_runs_text(&vr["ownerText"]);
                            if c.is_empty() {
                                join_runs_text(&vr["longBylineText"])
                            } else {
                                c
                            }
                        };
                        let dur_raw = join_runs_text(&vr["lengthText"]);
                        let duration_sec = parse_duration_text(&dur_raw);
                        out.push(MatchCandidate {
                            id: vid.to_string(),
                            title,
                            artist_or_channel: channel,
                            duration_sec,
                            is_ytm_song: false,
                            direct_url: None,
                            user_agent: WEB_UA.to_string(),
                            quality_tag: "yt".to_string(),
                        });
                        if out.len() >= 12 {
                            return;
                        }
                    }
                }
            }
            for v in map.values() {
                collect_yt_candidates(v, out);
                if out.len() >= 12 {
                    return;
                }
            }
        }
        serde_json::Value::Array(arr) => {
            for item in arr {
                collect_yt_candidates(item, out);
                if out.len() >= 12 {
                    return;
                }
            }
        }
        _ => {}
    }
}

async fn search_ytm_songs(query: &str) -> Vec<MatchCandidate> {
    let body = serde_json::json!({
        "context": {
            "client": {
                "clientName": "WEB_REMIX",
                "clientVersion": "1.20250101.01.00",
                "hl": "en",
                "gl": "US"
            }
        },
        "query": query,
        "params": "EgWKAQIIAWoKEAkQBRAKEAMQBA%3D%3D"
    });
    let req = http_client()
        .post("https://music.youtube.com/youtubei/v1/search?prettyPrint=false")
        .header(USER_AGENT, WEB_UA)
        .header(ORIGIN, "https://music.youtube.com")
        .header(CONTENT_TYPE, "application/json")
        .timeout(Duration::from_secs(4))
        .json(&body)
        .send();
    let Ok(Ok(resp)) = tokio::time::timeout(Duration::from_secs(4), req).await else {
        return Vec::new();
    };
    if !resp.status().is_success() {
        return Vec::new();
    }
    let Ok(json) = resp.json::<serde_json::Value>().await else {
        return Vec::new();
    };
    let mut cands = Vec::new();
    collect_ytm_song_candidates(&json, &mut cands);
    cands
}

async fn search_youtube_candidates(query: &str) -> Vec<MatchCandidate> {
    let body = serde_json::json!({
        "context": {
            "client": {
                "clientName": "WEB",
                "clientVersion": "2.20250101.00.00",
                "hl": "en",
                "gl": "US"
            }
        },
        "query": query
    });
    let req = http_client()
        .post("https://www.youtube.com/youtubei/v1/search?prettyPrint=false")
        .header(USER_AGENT, WEB_UA)
        .header(CONTENT_TYPE, "application/json")
        .timeout(Duration::from_secs(4))
        .json(&body)
        .send();
    let Ok(Ok(resp)) = tokio::time::timeout(Duration::from_secs(4), req).await else {
        return Vec::new();
    };
    if !resp.status().is_success() {
        return Vec::new();
    }
    let Ok(json) = resp.json::<serde_json::Value>().await else {
        return Vec::new();
    };
    let mut cands = Vec::new();
    collect_yt_candidates(&json, &mut cands);
    cands
}

/// Сверхбыстрый прямой YouTube InnerTube (`VISIONOS 1.02`) — отдаёт полный `itag 140` (`audio/mp4`) за ~200–350 мс
/// БЕЗ 403 после 1 МБ, БЕЗ запуска `yt-dlp.exe` и БЕЗ лишнего `HEAD`-запроса.
async fn resolve_stream_from_visionos(vid: &str) -> Option<(String, String, AudioProvider)> {
    for attempt in 0..2 {
        let visitor = get_yt_visitor_data(attempt == 1).await?;
        let body = serde_json::json!({
            "context": {
                "client": {
                    "clientName": "VISIONOS",
                    "clientVersion": "1.02",
                    "deviceMake": "Apple",
                    "deviceModel": "RealityDevice17,1",
                    "userAgent": VISIONOS_UA,
                    "osName": "visionOS",
                    "osVersion": "26.5.23O471",
                    "hl": "en",
                    "timeZone": "UTC",
                    "utcOffsetMinutes": 0,
                    "visitorData": visitor
                }
            },
            "videoId": vid,
            "playbackContext": {
                "contentPlaybackContext": {
                    "html5Preference": "HTML5_PREF_WANTS"
                }
            },
            "contentCheckOk": true,
            "racyCheckOk": true
        });

        let req = shared_client()
            .post("https://www.youtube.com/youtubei/v1/player?prettyPrint=false")
            .header(USER_AGENT, VISIONOS_UA)
            .header(CONTENT_TYPE, "application/json")
            .header("X-Youtube-Client-Name", "101")
            .header("X-Youtube-Client-Version", "1.02")
            .header("X-Goog-Visitor-Id", &visitor)
            .header(ORIGIN, "https://www.youtube.com")
            .timeout(Duration::from_secs(4))
            .json(&body)
            .send();

        let Ok(Ok(resp)) = tokio::time::timeout(Duration::from_secs(4), req).await else {
            return None;
        };
        if !resp.status().is_success() {
            return None;
        }
        let Ok(json) = resp.json::<serde_json::Value>().await else {
            return None;
        };
        if let Some(formats) = json["streamingData"]["adaptiveFormats"].as_array() {
            let best = formats
                .iter()
                .filter(|f| {
                    f["mimeType"]
                        .as_str()
                        .unwrap_or_default()
                        .to_lowercase()
                        .starts_with("audio/mp4")
                        && f["url"].as_str().is_some()
                })
                .max_by_key(|f| f["bitrate"].as_u64().unwrap_or(0))
                .or_else(|| {
                    formats.iter().find(|f| {
                        f["mimeType"]
                            .as_str()
                            .unwrap_or_default()
                            .to_lowercase()
                            .starts_with("audio/")
                            && f["url"].as_str().is_some()
                    })
                });
            if let Some(audio_url) = best.and_then(|f| f["url"].as_str()) {
                return Some((
                    audio_url.to_string(),
                    VISIONOS_UA.to_string(),
                    AudioProvider::InnerTube,
                ));
            }
        }
        let status = json["playabilityStatus"]["status"]
            .as_str()
            .unwrap_or_default();
        if status == "LOGIN_REQUIRED" && attempt == 0 {
            continue;
        }
        break;
    }
    None
}

async fn resolve_stream_from_innertube(
    vid: &str,
    client_name: &str,
    client_ver: &str,
    ua: &str,
) -> Option<(String, String, AudioProvider)> {
    let (client_obj, client_id_hdr) = match client_name {
        "IOS" => (
            serde_json::json!({
                "clientName": "IOS",
                "clientVersion": client_ver,
                "deviceMake": "Apple",
                "deviceModel": "iPhone16,2",
                "osName": "iPhone",
                "osVersion": "18.3.2.22D82",
                "hl": "en",
                "gl": "US"
            }),
            "5",
        ),
        "ANDROID" => (
            serde_json::json!({
                "clientName": "ANDROID",
                "clientVersion": client_ver,
                "androidSdkVersion": 30,
                "userAgent": ua,
                "hl": "en",
                "gl": "US"
            }),
            "3",
        ),
        _ => (
            serde_json::json!({
                "clientName": "ANDROID_VR",
                "clientVersion": client_ver,
                "deviceMake": "Oculus",
                "deviceModel": "Quest 3",
                "osName": "Android",
                "osVersion": "12L",
                "androidSdkVersion": 32,
                "hl": "en",
                "gl": "US"
            }),
            "28",
        ),
    };
    let body = serde_json::json!({
        "context": { "client": client_obj },
        "videoId": vid,
        "contentCheckOk": true,
        "racyCheckOk": true
    });
    let req = http_client()
        .post("https://youtubei.googleapis.com/youtubei/v1/player?prettyPrint=false")
        .header(USER_AGENT, ua)
        .header(CONTENT_TYPE, "application/json")
        .header("X-YouTube-Client-Name", client_id_hdr)
        .header("X-YouTube-Client-Version", client_ver)
        .json(&body)
        .send();
    let resp = tokio::time::timeout(Duration::from_secs(4), req)
        .await
        .ok()?
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let json: serde_json::Value = resp.json().await.ok()?;
    let formats = json["streamingData"]["adaptiveFormats"].as_array()?;
    let best = formats
        .iter()
        .filter(|f| {
            f["mimeType"]
                .as_str()
                .unwrap_or_default()
                .to_lowercase()
                .starts_with("audio/mp4")
                && f["url"].as_str().is_some()
        })
        .max_by_key(|f| f["bitrate"].as_u64().unwrap_or(0))
        .or_else(|| {
            formats.iter().find(|f| {
                f["mimeType"]
                    .as_str()
                    .unwrap_or_default()
                    .to_lowercase()
                    .starts_with("audio/")
                    && f["url"].as_str().is_some()
            })
        })?;
    let audio_url = best["url"].as_str()?.to_string();
    if validate_full_stream_url(&audio_url, ua).await {
        Some((audio_url, ua.to_string(), AudioProvider::InnerTube))
    } else {
        None
    }
}

async fn resolve_stream_from_piped(base: &str, vid: &str) -> Option<(String, String, AudioProvider)> {
    let url = format!("{base}/streams/{vid}");
    let resp = tokio::time::timeout(Duration::from_secs(3), http_client().get(&url).send())
        .await
        .ok()?
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let json: serde_json::Value = resp.json().await.ok()?;
    let streams = json["audioStreams"].as_array()?;
    let audio_url = streams
        .iter()
        .find(|s| {
            s["mimeType"]
                .as_str()
                .unwrap_or_default()
                .to_lowercase()
                .starts_with("audio/mp4")
        })
        .or_else(|| streams.first())
        .and_then(|s| s["url"].as_str())?
        .to_string();
    if validate_stream_url(&audio_url, WEB_UA).await {
        *fastest_mirror().write().await = Some(base.to_string());
        Some((audio_url, WEB_UA.to_string(), AudioProvider::Piped))
    } else {
        None
    }
}

async fn resolve_stream_from_invidious(
    base: &str,
    vid: &str,
) -> Option<(String, String, AudioProvider)> {
    let url = format!("{base}/api/v1/videos/{vid}");
    let resp = tokio::time::timeout(Duration::from_secs(3), http_client().get(&url).send())
        .await
        .ok()?
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let json: serde_json::Value = resp.json().await.ok()?;
    let formats = json["adaptiveFormats"].as_array()?;
    let audio_url = formats
        .iter()
        .find(|f| {
            f["type"]
                .as_str()
                .unwrap_or_default()
                .to_lowercase()
                .starts_with("audio/mp4")
                && f["url"].as_str().is_some()
        })
        .or_else(|| {
            formats.iter().find(|f| {
                f["type"]
                    .as_str()
                    .unwrap_or_default()
                    .to_lowercase()
                    .starts_with("audio/")
                    && f["url"].as_str().is_some()
            })
        })
        .and_then(|f| f["url"].as_str())?
        .to_string();
    if validate_stream_url(&audio_url, WEB_UA).await {
        *fastest_mirror().write().await = Some(base.to_string());
        Some((audio_url, WEB_UA.to_string(), AudioProvider::Invidious))
    } else {
        None
    }
}

/// Резервное извлечение потока для YouTube `video_id` (вызывается ТОЛЬКО если быстрый `VISIONOS` InnerTube не справился):
/// сначала параллельно InnerTube (`IOS`/`ANDROID`/`ANDROID_VR`) + Piped + Invidious, и только в самом крайнем случае `yt-dlp.exe`.
async fn extract_yt_audio_stream_fallback(vid: &str) -> Option<(String, String, AudioProvider)> {
    let mut set = JoinSet::new();
    {
        let v = vid.to_string();
        set.spawn(async move {
            resolve_stream_from_innertube(
                &v,
                "IOS",
                "20.10.4",
                "com.google.ios.youtube/20.10.4 (iPhone16,2; U; CPU iOS 18_3_2 like Mac OS X;)",
            )
            .await
        });
    }
    {
        let v = vid.to_string();
        set.spawn(async move {
            resolve_stream_from_innertube(
                &v,
                "ANDROID_VR",
                "1.61.48",
                "com.google.android.apps.youtube.vr.oculus/1.61.48 (Linux; U; Android 12L; eureka-user Build/SQ3A.220605.009.A1) gzip",
            )
            .await
        });
    }
    if let Some(m) = fastest_mirror().read().await.clone() {
        let v = vid.to_string();
        if m.contains("piped") {
            set.spawn(async move { resolve_stream_from_piped(&m, &v).await });
        } else {
            set.spawn(async move { resolve_stream_from_invidious(&m, &v).await });
        }
    }
    for &p in PIPED_INSTANCES.iter().take(2) {
        let v = vid.to_string();
        set.spawn(async move { resolve_stream_from_piped(p, &v).await });
    }
    for &inv in INVIDIOUS_INSTANCES.iter().take(2) {
        let v = vid.to_string();
        set.spawn(async move { resolve_stream_from_invidious(inv, &v).await });
    }

    let deadline = tokio::time::Instant::now() + Duration::from_secs(4);
    while tokio::time::Instant::now() < deadline {
        let rem = deadline.saturating_duration_since(tokio::time::Instant::now());
        match tokio::time::timeout(rem, set.join_next()).await {
            Ok(Some(Ok(Some(found)))) => {
                set.abort_all();
                return Some(found);
            }
            Ok(Some(_)) => {}
            Ok(None) | Err(_) => {
                set.abort_all();
                break;
            }
        }
    }

    // Крайний резерв на Windows: yt-dlp (только если быстрые HTTP API не справились!)
    let t_yt = Instant::now();
    if let Some((u, ua)) = run_ytdlp_for_video(vid, "bestaudio[ext=m4a]/bestaudio").await {
        eprintln!(
            "[AUDIO][stage] yt_dlp_fallback={}ms vid={vid}",
            t_yt.elapsed().as_millis()
        );
        return Some((u, ua, AudioProvider::YtDlp));
    }
    None
}

struct FastResolved {
    sourced: SourcedTrack,
    raw_url: String,
    ua: String,
    provider_enum: AudioProvider,
}

enum ParallelRaceOutcome {
    Ready(FastResolved),
    YtCandidatesOnly(Vec<(MatchCandidate, i32)>),
    Miss,
}

async fn race_jiosaavn_fast(
    artist: String,
    title: String,
    expected_duration_sec: u64,
) -> ParallelRaceOutcome {
    let t0 = Instant::now();
    let Some(jio_ranked) = resolve_from_jiosaavn(&artist, &title, expected_duration_sec).await else {
        eprintln!(
            "[AUDIO][stage] jiosaavn={}ms (miss)",
            t0.elapsed().as_millis()
        );
        return ParallelRaceOutcome::Miss;
    };

    // БЕЗ лишнего HEAD-запроса перед стартом: регистрируем сразу топ-1 и топ-2 (sibling fallback для <audio onerror>)
    let mut registered: Vec<(MatchCandidate, i32, String)> = Vec::new();
    for (cand, sc) in jio_ranked.into_iter().take(2) {
        if let Some(ref raw_url) = cand.direct_url {
            if let Some(proxy_url) =
                register_proxy_stream(raw_url.clone(), cand.user_agent.clone()).await
            {
                registered.push((cand, sc, proxy_url));
            }
        }
    }
    if registered.is_empty() {
        return ParallelRaceOutcome::Miss;
    }

    let (win, win_score, main_proxy) = registered.remove(0);
    let fallbacks: Vec<String> = registered.into_iter().map(|(_, _, u)| u).collect();
    let raw_url = win.direct_url.clone().unwrap_or_default();
    let dur = win.duration_sec.unwrap_or(expected_duration_sec);
    eprintln!(
        "[AUDIO][stage] jiosaavn={}ms (HIT quality={}, score={}, siblings={})",
        t0.elapsed().as_millis(),
        win.quality_tag,
        win_score,
        fallbacks.len()
    );
    ParallelRaceOutcome::Ready(FastResolved {
        sourced: SourcedTrack {
            stream_url: main_proxy,
            fallback_urls: fallbacks,
            provider: AudioProvider::JioSaavn.as_str().to_string(),
            matched_id: win.id,
            matched_title: win.title,
            matched_artist: win.artist_or_channel,
            duration_sec: dur,
            score: win_score,
        },
        raw_url,
        ua: win.user_agent,
        provider_enum: AudioProvider::JioSaavn,
    })
}

async fn race_youtube_visionos_fast(
    artist: String,
    title: String,
    expected_duration_sec: u64,
) -> ParallelRaceOutcome {
    let t_search = Instant::now();
    let primary_artist = crate::artist::primary_artist_name(&artist);
    let clean_title = crate::lyrics::clean_track_title(&title);
    let ytm_q = format!("{primary_artist} {clean_title}");
    let yt_q = format!("{primary_artist} - {clean_title}");

    let mut set = JoinSet::new();
    {
        let q = ytm_q.clone();
        set.spawn(async move { search_ytm_songs(&q).await });
    }
    {
        let q = yt_q.clone();
        set.spawn(async move { search_youtube_candidates(&q).await });
    }

    let mut all_cands = Vec::new();
    let deadline = tokio::time::Instant::now() + Duration::from_millis(3200);
    while tokio::time::Instant::now() < deadline {
        let rem = deadline.saturating_duration_since(tokio::time::Instant::now());
        match tokio::time::timeout(rem, set.join_next()).await {
            Ok(Some(Ok(batch))) => {
                let has_strong_ytm = batch.iter().any(|c| {
                    c.is_ytm_song
                        && matches!(
                            score_candidate(c, expected_duration_sec, &artist, &title),
                            Ok(sc) if sc >= 220
                        )
                });
                all_cands.extend(batch);
                if has_strong_ytm {
                    set.abort_all();
                    break;
                }
            }
            Ok(Some(Err(_))) => {}
            Ok(None) | Err(_) => {
                set.abort_all();
                break;
            }
        }
    }

    let (mut ranked, evaluated) =
        evaluate_and_rank(all_cands, expected_duration_sec, &artist, &title, -150);

    if ranked.is_empty() {
        let clean_q = format!(
            "{} {}",
            normalize_text(&primary_artist),
            normalize_text(&clean_title)
        );
        let fb_cands = search_youtube_candidates(&clean_q).await;
        let (fb_ranked, _) =
            evaluate_and_rank(fb_cands, expected_duration_sec, &artist, &title, -150);
        ranked = fb_ranked;
    }

    let search_ms = t_search.elapsed().as_millis();
    for (idx, ev) in evaluated.iter().take(3).enumerate() {
        let dur_s = ev
            .cand
            .duration_sec
            .map(|d| format!("{d}s"))
            .unwrap_or_else(|| "LIVE".into());
        let score_str = match ev.result {
            Ok(sc) => format!("score={sc}"),
            Err(why) => format!("REJECTED({why})"),
        };
        eprintln!(
            "[AUDIO][yt-cand] #{} {} | {} | {} | ch=\"{}\" | title=\"{}\"",
            idx + 1,
            ev.cand.id,
            dur_s,
            score_str,
            ev.cand.artist_or_channel,
            ev.cand.title
        );
    }

    if ranked.is_empty() {
        eprintln!("[AUDIO][stage] yt_search={search_ms}ms (no_match)");
        return ParallelRaceOutcome::Miss;
    }

    // Берём первый рабочий поток через сверхбыстрый прямой VISIONOS InnerTube (без HEAD и без ожидания #2!)
    let t_player = Instant::now();
    for (cand, sc) in ranked.iter().take(2) {
        if let Some((raw_url, ua, prov)) = resolve_stream_from_visionos(&cand.id).await {
            if let Some(proxy_url) = register_proxy_stream(raw_url.clone(), ua.clone()).await {
                let player_ms = t_player.elapsed().as_millis();
                let dur = cand.duration_sec.unwrap_or(expected_duration_sec);
                eprintln!(
                    "[AUDIO][stage] yt_search={search_ms}ms, innertube_visionos={player_ms}ms (HIT id={}, score={sc})",
                    cand.id
                );
                return ParallelRaceOutcome::Ready(FastResolved {
                    sourced: SourcedTrack {
                        stream_url: proxy_url,
                        fallback_urls: Vec::new(),
                        provider: prov.as_str().to_string(),
                        matched_id: cand.id.clone(),
                        matched_title: cand.title.clone(),
                        matched_artist: cand.artist_or_channel.clone(),
                        duration_sec: dur,
                        score: *sc,
                    },
                    raw_url,
                    ua,
                    provider_enum: prov,
                });
            }
        }
    }

    eprintln!(
        "[AUDIO][stage] yt_search={search_ms}ms, innertube_visionos={}ms (miss -> fallback)",
        t_player.elapsed().as_millis()
    );
    ParallelRaceOutcome::YtCandidatesOnly(ranked)
}

// ============================================================================
// ГЛАВНЫЙ РЕЗОЛВЕР `SourcedTrack::resolve` (ПАРАЛЛЕЛЬНАЯ ГОНКА < 1–1.5 СЕК)
// ============================================================================

pub async fn resolve_audio_url(
    track_id: &str,
    artist: &str,
    title: &str,
    duration_ms: u64,
) -> Result<SourcedTrack, String> {
    let t_total = Instant::now();
    let expected_duration_sec = duration_ms / 1000;

    // Кэш строго по spotify_track_id!
    let clean_id = track_id.trim();
    let cache_key = if !clean_id.is_empty() {
        Some(format!("track_id:{clean_id}"))
    } else {
        None
    };

    // 1. Мгновенный кэш в памяти (0 мс)
    if let Some(ref key) = cache_key {
        if let Some((cached, ts)) = memory_cache().read().await.get(key).cloned() {
            if ts.elapsed() < MEMORY_CACHE_TTL {
                eprintln!(
                    "[AUDIO] resolved in {} ms via {} (mem_cache) | \"{artist} - {title}\" -> id={}",
                    t_total.elapsed().as_millis(),
                    cached.provider,
                    cached.matched_id
                );
                return Ok(cached);
            }
        }
    }

    // 2. Дисковый кэш сопоставлений (без блокирующей HEAD-проверки для свежих ссылок!)
    if !clean_id.is_empty() {
        let disk = load_disk_cache().await;
        if let Some(entry) = disk.get(clean_id).cloned() {
            let age = now_unix_secs().saturating_sub(entry.cached_at_unix);
            if entry.schema_ver == DISK_CACHE_SCHEMA_VER && age < DISK_URL_TTL_SECS {
                if let Some(proxy_url) =
                    register_proxy_stream(entry.audio_url.clone(), entry.user_agent.clone()).await
                {
                    let sourced = SourcedTrack {
                        stream_url: proxy_url,
                        fallback_urls: Vec::new(),
                        provider: entry.provider.as_str().to_string(),
                        matched_id: entry.matched_id.clone(),
                        matched_title: entry.matched_title.clone(),
                        matched_artist: entry.matched_artist.clone(),
                        duration_sec: entry.duration_sec,
                        score: entry.score,
                    };
                    eprintln!(
                        "[AUDIO] resolved in {} ms via {} (disk_cache) | \"{artist} - {title}\" -> id={}",
                        t_total.elapsed().as_millis(),
                        sourced.provider,
                        sourced.matched_id
                    );
                    if let Some(ref key) = cache_key {
                        memory_cache()
                            .write()
                            .await
                            .insert(key.clone(), (sourced.clone(), Instant::now()));
                    }
                    return Ok(sourced);
                }
            } else if entry.schema_ver >= 2
                && matches!(
                    entry.provider,
                    AudioProvider::YtDlp
                        | AudioProvider::InnerTube
                        | AudioProvider::Piped
                        | AudioProvider::Invidious
                )
                && entry.matched_id.len() == 11
            {
                // URL истёк, но video_id известен -> быстрое обновление через VISIONOS (~250 мс) без поиска!
                let t_ref = Instant::now();
                let refreshed = match resolve_stream_from_visionos(&entry.matched_id).await {
                    Some(v) => Some(v),
                    None => extract_yt_audio_stream_fallback(&entry.matched_id).await,
                };
                if let Some((fresh_url, ua, prov)) = refreshed {
                    if let Some(proxy_url) = register_proxy_stream(fresh_url.clone(), ua.clone()).await {
                        let sourced = SourcedTrack {
                            stream_url: proxy_url,
                            fallback_urls: Vec::new(),
                            provider: prov.as_str().to_string(),
                            matched_id: entry.matched_id.clone(),
                            matched_title: entry.matched_title.clone(),
                            matched_artist: entry.matched_artist.clone(),
                            duration_sec: entry.duration_sec,
                            score: entry.score,
                        };
                        eprintln!(
                            "[AUDIO] resolved in {} ms via {} (disk_refresh={}ms) | \"{artist} - {title}\" -> id={}",
                            t_total.elapsed().as_millis(),
                            sourced.provider,
                            t_ref.elapsed().as_millis(),
                            sourced.matched_id
                        );
                        let clean_id_owned = clean_id.to_string();
                        let entry_to_save = DiskMatchEntry {
                            schema_ver: DISK_CACHE_SCHEMA_VER,
                            provider: prov,
                            matched_id: entry.matched_id,
                            matched_title: entry.matched_title,
                            matched_artist: entry.matched_artist,
                            duration_sec: entry.duration_sec,
                            score: entry.score,
                            audio_url: fresh_url,
                            user_agent: ua,
                            cached_at_unix: now_unix_secs(),
                        };
                        tokio::spawn(async move {
                            save_disk_match(&clean_id_owned, entry_to_save).await;
                        });
                        if let Some(ref key) = cache_key {
                            memory_cache()
                                .write()
                                .await
                                .insert(key.clone(), (sourced.clone(), Instant::now()));
                        }
                        return Ok(sourced);
                    }
                }
            }
        }
    }

    eprintln!(
        "[AUDIO] start track_id=\"{clean_id}\" | \"{artist} - {title}\" ({duration_ms}ms)"
    );

    // ------------------------------------------------------------------------
    // НАСТОЯЩАЯ ПАРАЛЛЕЛЬНАЯ ГОНКА: JioSaavn API vs YouTube Music + VISIONOS InnerTube
    // Кто первый вернул валидный оригинал по скорингу — того сразу отдаём, второго отменяем!
    // ------------------------------------------------------------------------
    let mut race = JoinSet::new();
    {
        let a = artist.to_string();
        let t = title.to_string();
        race.spawn(async move { race_jiosaavn_fast(a, t, expected_duration_sec).await });
    }
    {
        let a = artist.to_string();
        let t = title.to_string();
        race.spawn(async move { race_youtube_visionos_fast(a, t, expected_duration_sec).await });
    }

    let mut fallback_yt_cands: Vec<(MatchCandidate, i32)> = Vec::new();
    while let Some(joined) = race.join_next().await {
        match joined {
            Ok(ParallelRaceOutcome::Ready(win)) => {
                race.abort_all();
                let total_ms = t_total.elapsed().as_millis();
                eprintln!(
                    "[AUDIO] resolved in {total_ms} ms via {} | \"{artist} - {title}\" -> id={} dur={}s score={}",
                    win.sourced.provider,
                    win.sourced.matched_id,
                    win.sourced.duration_sec,
                    win.sourced.score
                );
                if !clean_id.is_empty() {
                    let clean_id_owned = clean_id.to_string();
                    let disk_entry = DiskMatchEntry {
                        schema_ver: DISK_CACHE_SCHEMA_VER,
                        provider: win.provider_enum,
                        matched_id: win.sourced.matched_id.clone(),
                        matched_title: win.sourced.matched_title.clone(),
                        matched_artist: win.sourced.matched_artist.clone(),
                        duration_sec: win.sourced.duration_sec,
                        score: win.sourced.score,
                        audio_url: win.raw_url,
                        user_agent: win.ua,
                        cached_at_unix: now_unix_secs(),
                    };
                    tokio::spawn(async move {
                        save_disk_match(&clean_id_owned, disk_entry).await;
                    });
                }
                if let Some(key) = cache_key {
                    memory_cache()
                        .write()
                        .await
                        .insert(key, (win.sourced.clone(), Instant::now()));
                }
                return Ok(win.sourced);
            }
            Ok(ParallelRaceOutcome::YtCandidatesOnly(cands)) => {
                fallback_yt_cands = cands;
            }
            Ok(ParallelRaceOutcome::Miss) | Err(_) => {}
        }
    }

    // ------------------------------------------------------------------------
    // КРАЙНИЙ РЕЗЕРВ (ТОЛЬКО если оба быстрых API не справились):
    // Параллельно запускаем SoundCloud и fallback YouTube (Piped / Invidious / yt-dlp)
    // ------------------------------------------------------------------------
    let t_fb = Instant::now();
    let mut fb_race = JoinSet::new();
    {
        let a = artist.to_string();
        let t = title.to_string();
        fb_race.spawn(async move {
            let sc = resolve_from_soundcloud(&a, &t, expected_duration_sec).await?;
            Some((
                SourcedTrack {
                    stream_url: sc.proxy_url,
                    fallback_urls: Vec::new(),
                    provider: AudioProvider::SoundCloud.as_str().to_string(),
                    matched_id: sc.id,
                    matched_title: sc.title,
                    matched_artist: sc.artist,
                    duration_sec: sc.duration_sec,
                    score: sc.score,
                },
                None::<DiskMatchEntry>,
            ))
        });
    }
    if !fallback_yt_cands.is_empty() {
        fb_race.spawn(async move {
            for (cand, sc) in fallback_yt_cands.into_iter().take(2) {
                if let Some((raw_url, ua, prov)) = extract_yt_audio_stream_fallback(&cand.id).await {
                    if let Some(proxy_url) = register_proxy_stream(raw_url.clone(), ua.clone()).await {
                        let dur = cand.duration_sec.unwrap_or(expected_duration_sec);
                        let sourced = SourcedTrack {
                            stream_url: proxy_url,
                            fallback_urls: Vec::new(),
                            provider: prov.as_str().to_string(),
                            matched_id: cand.id.clone(),
                            matched_title: cand.title.clone(),
                            matched_artist: cand.artist_or_channel.clone(),
                            duration_sec: dur,
                            score: sc,
                        };
                        let entry = DiskMatchEntry {
                            schema_ver: DISK_CACHE_SCHEMA_VER,
                            provider: prov,
                            matched_id: cand.id,
                            matched_title: cand.title,
                            matched_artist: cand.artist_or_channel,
                            duration_sec: dur,
                            score: sc,
                            audio_url: raw_url,
                            user_agent: ua,
                            cached_at_unix: now_unix_secs(),
                        };
                        return Some((sourced, Some(entry)));
                    }
                }
            }
            None
        });
    }

    while let Some(joined) = fb_race.join_next().await {
        if let Ok(Some((sourced, disk_opt))) = joined {
            fb_race.abort_all();
            eprintln!(
                "[AUDIO] resolved in {} ms via {} (fallback={}ms) | \"{artist} - {title}\" -> id={} dur={}s score={}",
                t_total.elapsed().as_millis(),
                sourced.provider,
                t_fb.elapsed().as_millis(),
                sourced.matched_id,
                sourced.duration_sec,
                sourced.score
            );
            if let Some(entry) = disk_opt {
                if !clean_id.is_empty() {
                    let clean_id_owned = clean_id.to_string();
                    tokio::spawn(async move {
                        save_disk_match(&clean_id_owned, entry).await;
                    });
                }
            }
            if let Some(key) = cache_key {
                memory_cache()
                    .write()
                    .await
                    .insert(key, (sourced.clone(), Instant::now()));
            }
            return Ok(sourced);
        }
    }

    eprintln!(
        "[AUDIO] FAILED in {} ms for track_id=\"{clean_id}\" (\"{artist} - {title}\")",
        t_total.elapsed().as_millis()
    );
    Err(format!(
        "Не удалось найти доступный аудиопоток для «{artist} — {title}». Проверь интернет или VPN."
    ))
}

/// Информация об официальном клипе для режима «Клип» и фона экрана текста
#[derive(Clone, Debug, PartialEq)]
pub struct MusicVideoInfo {
    pub video_id: String,
    pub title: String,
    pub channel: String,
    pub stream_url: Option<String>,
    pub thumbnail_url: String,
}

fn clip_cache() -> &'static RwLock<HashMap<String, Option<MusicVideoInfo>>> {
    static CACHE: OnceLock<RwLock<HashMap<String, Option<MusicVideoInfo>>>> = OnceLock::new();
    CACHE.get_or_init(|| RwLock::new(HashMap::new()))
}

fn score_clip_candidate(
    cand: &MatchCandidate,
    expected_duration_sec: u64,
    artist: &str,
    track_title: &str,
) -> Result<i32, &'static str> {
    let Some(dur) = cand.duration_sec else {
        return Err("no_duration_or_live");
    };
    if dur < 45 {
        return Err("short_teaser");
    }

    let clean_target_title = crate::lyrics::clean_track_title(track_title);
    let title_tokens = extract_tokens(&clean_target_title);
    let primary_artist = crate::artist::primary_artist_name(artist);
    let primary_artist_tokens = extract_tokens(&primary_artist);
    let all_artist_tokens = extract_tokens(artist);

    let cand_title_norm = format!(" {} ", normalize_text(&cand.title));
    let cand_channel_norm = format!(" {} ", normalize_text(&cand.artist_or_channel));
    let cand_combined_norm = format!("{cand_title_norm}{cand_channel_norm}");
    let cand_title_lat = format!(" {} ", translit_ru_to_lat(&cand_title_norm));
    let cand_combined_lat = format!(" {} ", translit_ru_to_lat(&cand_combined_norm));
    let query_combined_norm = format!(
        " {} {} ",
        normalize_text(artist),
        normalize_text(track_title)
    );
    let vt_raw = cand.title.to_lowercase().replace('ё', "е");

    const CLIP_REJECT_WORDS: &[&str] = &[
        "karaoke",
        "караоке",
        "реакция",
        "reaction",
        "разбор",
        "type beat",
        "тайп бит",
        "lullaby",
        "lullabies",
        "tribute",
        "slowed",
        "reverb",
        "sped up",
        "nightcore",
        "cover",
        "кавер",
        "live",
        "concert",
        "концерт",
        "shorts",
        "made popular by",
        "in the style of",
        "commercial",
        "реклама",
        "promo video",
        "teaser",
        "тизер",
    ];
    for kw in CLIP_REJECT_WORDS {
        if (vt_raw.contains(kw) || cand_combined_norm.contains(kw))
            && !query_combined_norm.contains(kw)
        {
            return Err("rejected_clip_kw");
        }
    }

    let mut title_matched = 0usize;
    for tok in &title_tokens {
        if contains_token_or_translit(&cand_title_norm, &cand_title_lat, tok) {
            title_matched += 1;
        }
    }
    if !title_tokens.is_empty() && title_matched == 0 {
        return Err("no_title_match");
    }
    if !title_tokens.is_empty() && title_matched * 2 < title_tokens.len() {
        return Err("weak_title_match");
    }

    let primary_artist_matched = primary_artist_tokens
        .iter()
        .any(|tok| contains_token_or_translit(&cand_combined_norm, &cand_combined_lat, tok));
    let any_artist_matched = primary_artist_matched
        || all_artist_tokens
            .iter()
            .any(|tok| contains_token_or_translit(&cand_combined_norm, &cand_combined_lat, tok));
    if !all_artist_tokens.is_empty() && !any_artist_matched {
        return Err("no_artist_match");
    }

    let mut score: i32 = if title_matched == title_tokens.len() {
        120
    } else {
        70
    };
    if primary_artist_matched {
        score += 50;
    } else {
        score += 20;
    }

    let ch_lc = cand.artist_or_channel.to_lowercase();
    let is_artist_channel = ch_lc.contains("vevo")
        || primary_artist_tokens
            .first()
            .map(|a| {
                contains_token_or_translit(
                    &cand_channel_norm,
                    &translit_ru_to_lat(&cand_channel_norm),
                    a,
                )
            })
            .unwrap_or(false);
    if is_artist_channel {
        score += 55;
    }
    if vt_raw.contains("official music video")
        || vt_raw.contains("official video")
        || vt_raw.contains("премьера клипа")
        || vt_raw.contains("клип")
        || ch_lc.contains("vevo")
    {
        score += 110;
    } else if vt_raw.contains("music video") || vt_raw.contains("visualizer") {
        score += 60;
    } else if vt_raw.contains("lyric") {
        score -= 40;
    }

    if expected_duration_sec > 0 {
        let diff = dur.abs_diff(expected_duration_sec);
        if diff <= 45 {
            score += 40;
        } else if diff > 180 {
            score -= 100;
        }
    }

    Ok(score)
}

async fn resolve_video_from_innertube(
    vid: &str,
    client_name: &str,
    client_ver: &str,
    ua: &str,
) -> Option<(String, String)> {
    let (client_obj, client_id_hdr) = if client_name == "IOS" {
        (
            serde_json::json!({
                "clientName": "IOS",
                "clientVersion": client_ver,
                "deviceMake": "Apple",
                "deviceModel": "iPhone16,2",
                "osName": "iPhone",
                "osVersion": "18.3.2.22D82",
                "hl": "en",
                "gl": "US"
            }),
            "5",
        )
    } else {
        (
            serde_json::json!({
                "clientName": "ANDROID",
                "clientVersion": client_ver,
                "androidSdkVersion": 30,
                "userAgent": ua,
                "hl": "en",
                "gl": "US"
            }),
            "3",
        )
    };
    let body = serde_json::json!({
        "context": { "client": client_obj },
        "videoId": vid,
        "contentCheckOk": true,
        "racyCheckOk": true
    });
    let req = http_client()
        .post("https://youtubei.googleapis.com/youtubei/v1/player?prettyPrint=false")
        .header(USER_AGENT, ua)
        .header(CONTENT_TYPE, "application/json")
        .header("X-YouTube-Client-Name", client_id_hdr)
        .header("X-YouTube-Client-Version", client_ver)
        .json(&body)
        .send();
    let resp = tokio::time::timeout(Duration::from_secs(4), req)
        .await
        .ok()?
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let json: serde_json::Value = resp.json().await.ok()?;

    // Предпочитаем 480p (itag 135) -> 720p (itag 136) -> 360p (itag 134) H.264 video/mp4
    let mut best_url: Option<String> = None;
    if let Some(adaptive) = json["streamingData"]["adaptiveFormats"].as_array() {
        for pref_itag in [135u64, 136u64, 134u64] {
            if let Some(u) = adaptive.iter().find_map(|f| {
                let itag = f["itag"].as_u64().unwrap_or(0);
                let mime = f["mimeType"].as_str().unwrap_or_default().to_lowercase();
                if itag == pref_itag && mime.contains("video/mp4") && mime.contains("avc1") {
                    f["url"].as_str().map(ToString::to_string)
                } else {
                    None
                }
            }) {
                best_url = Some(u);
                break;
            }
        }
        if best_url.is_none() {
            best_url = adaptive.iter().find_map(|f| {
                let mime = f["mimeType"].as_str().unwrap_or_default().to_lowercase();
                if mime.starts_with("video/mp4") && mime.contains("avc1") {
                    f["url"].as_str().map(ToString::to_string)
                } else {
                    None
                }
            });
        }
    }
    if best_url.is_none() {
        if let Some(formats) = json["streamingData"]["formats"].as_array() {
            best_url = formats.iter().find_map(|f| {
                let itag = f["itag"].as_u64().unwrap_or(0);
                if itag == 18 {
                    f["url"].as_str().map(ToString::to_string)
                } else {
                    None
                }
            });
        }
    }
    let video_url = best_url?;
    if validate_stream_url(&video_url, ua).await {
        Some((video_url, ua.to_string()))
    } else {
        None
    }
}

async fn resolve_video_from_visionos(vid: &str) -> Option<(String, String)> {
    let visitor = get_yt_visitor_data(false).await?;
    let body = serde_json::json!({
        "context": {
            "client": {
                "clientName": "VISIONOS",
                "clientVersion": "1.02",
                "deviceMake": "Apple",
                "deviceModel": "RealityDevice17,1",
                "userAgent": VISIONOS_UA,
                "osName": "visionOS",
                "osVersion": "26.5.23O471",
                "hl": "en",
                "timeZone": "UTC",
                "utcOffsetMinutes": 0,
                "visitorData": visitor
            }
        },
        "videoId": vid,
        "playbackContext": {
            "contentPlaybackContext": {
                "html5Preference": "HTML5_PREF_WANTS"
            }
        },
        "contentCheckOk": true,
        "racyCheckOk": true
    });
    let req = shared_client()
        .post("https://www.youtube.com/youtubei/v1/player?prettyPrint=false")
        .header(USER_AGENT, VISIONOS_UA)
        .header(CONTENT_TYPE, "application/json")
        .header("X-Youtube-Client-Name", "101")
        .header("X-Youtube-Client-Version", "1.02")
        .header("X-Goog-Visitor-Id", &visitor)
        .header(ORIGIN, "https://www.youtube.com")
        .timeout(Duration::from_secs(4))
        .json(&body)
        .send();
    let resp = tokio::time::timeout(Duration::from_secs(4), req)
        .await
        .ok()?
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let json: serde_json::Value = resp.json().await.ok()?;
    if let Some(adaptive) = json["streamingData"]["adaptiveFormats"].as_array() {
        for pref_itag in [135u64, 136u64, 134u64] {
            if let Some(u) = adaptive.iter().find_map(|f| {
                let itag = f["itag"].as_u64().unwrap_or(0);
                let mime = f["mimeType"].as_str().unwrap_or_default().to_lowercase();
                if itag == pref_itag && mime.contains("video/mp4") && mime.contains("avc1") {
                    f["url"].as_str().map(ToString::to_string)
                } else {
                    None
                }
            }) {
                return Some((u, VISIONOS_UA.to_string()));
            }
        }
    }
    if let Some(formats) = json["streamingData"]["formats"].as_array() {
        if let Some(u) = formats.iter().find_map(|f| {
            if f["itag"].as_u64().unwrap_or(0) == 18 {
                f["url"].as_str().map(ToString::to_string)
            } else {
                None
            }
        }) {
            return Some((u, VISIONOS_UA.to_string()));
        }
    }
    None
}

async fn extract_yt_video_stream(vid: &str) -> Option<(String, String)> {
    // Сначала быстрый прямой VISIONOS (~250 мс), и только при неудаче — yt-dlp / IOS / ANDROID
    if let Some(found) = resolve_video_from_visionos(vid).await {
        return Some(found);
    }
    if let Some(found) = run_ytdlp_for_video(
        vid,
        "bestvideo[ext=mp4][height<=720][vcodec^=avc1]/best[ext=mp4][height<=720]",
    )
    .await
    {
        return Some(found);
    }

    let mut set = JoinSet::new();
    {
        let v = vid.to_string();
        set.spawn(async move {
            resolve_video_from_innertube(
                &v,
                "IOS",
                "20.10.4",
                "com.google.ios.youtube/20.10.4 (iPhone16,2; U; CPU iOS 18_3_2 like Mac OS X;)",
            )
            .await
        });
    }
    {
        let v = vid.to_string();
        set.spawn(async move {
            resolve_video_from_innertube(
                &v,
                "ANDROID",
                "20.10.38",
                "com.google.android.youtube/20.10.38 (Linux; U; Android 11) gzip",
            )
            .await
        });
    }

    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    while tokio::time::Instant::now() < deadline {
        let rem = deadline.saturating_duration_since(tokio::time::Instant::now());
        match tokio::time::timeout(rem, set.join_next()).await {
            Ok(Some(Ok(Some(found)))) => {
                set.abort_all();
                return Some(found);
            }
            Ok(Some(_)) => {}
            Ok(None) | Err(_) => {
                set.abort_all();
                break;
            }
        }
    }
    None
}

/// Ищет официальный клип для трека и возвращает проксированный `http://127.0.0.1:PORT/stream?key=...` URL.
pub async fn resolve_music_video(
    track_id: &str,
    artist: &str,
    title: &str,
    duration_ms: u64,
) -> Option<MusicVideoInfo> {
    let clean_id = track_id.trim();
    let cache_key = if !clean_id.is_empty() {
        clean_id.to_string()
    } else {
        format!("{}|{}", artist.to_lowercase(), title.to_lowercase())
    };
    if let Some(cached) = clip_cache().read().await.get(&cache_key).cloned() {
        eprintln!(
            "[SpotiRust][Clip] CACHE HIT key=\"{cache_key}\" found={}",
            cached.is_some()
        );
        return cached;
    }

    let expected_duration_sec = duration_ms / 1000;
    let primary_artist = crate::artist::primary_artist_name(artist);
    let clean_title = crate::lyrics::clean_track_title(title);
    let q1 = format!("{primary_artist} {clean_title} official music video");
    let q2 = format!("{primary_artist} {clean_title} клип");
    eprintln!("[SpotiRust][Clip] SEARCH key=\"{cache_key}\" q1=\"{q1}\" q2=\"{q2}\"");

    let (b1, b2) = tokio::join!(search_youtube_candidates(&q1), search_youtube_candidates(&q2));
    let mut seen = HashMap::<String, (MatchCandidate, i32)>::new();
    for c in b1.into_iter().chain(b2.into_iter()) {
        if let Ok(sc) = score_clip_candidate(&c, expected_duration_sec, artist, title) {
            seen.entry(c.id.clone())
                .and_modify(|e| {
                    if sc > e.1 {
                        *e = (c.clone(), sc);
                    }
                })
                .or_insert((c, sc));
        }
    }
    let mut ranked: Vec<(MatchCandidate, i32)> = seen.into_values().collect();
    ranked.sort_by(|a, b| b.1.cmp(&a.1));

    for (idx, (c, sc)) in ranked.iter().take(3).enumerate() {
        eprintln!(
            "[SpotiRust][Clip]   #{} {} | score={} | ch=\"{}\" | title=\"{}\"",
            idx + 1,
            c.id,
            sc,
            c.artist_or_channel,
            c.title
        );
    }

    let mut result: Option<MusicVideoInfo> = None;
    for (cand, _sc) in ranked.into_iter().take(3) {
        if let Some((raw_url, ua)) = extract_yt_video_stream(&cand.id).await {
            if let Some(proxy_url) = register_proxy_stream(raw_url, ua).await {
                eprintln!(
                    "[SpotiRust][Clip] SELECTED vid={} title=\"{}\" url={proxy_url}",
                    cand.id, cand.title
                );
                result = Some(MusicVideoInfo {
                    thumbnail_url: format!("https://i.ytimg.com/vi/{}/hqdefault.jpg", cand.id),
                    video_id: cand.id,
                    title: cand.title,
                    channel: cand.artist_or_channel,
                    stream_url: Some(proxy_url),
                });
                break;
            }
        }
    }

    if result.is_none() {
        eprintln!("[SpotiRust][Clip] NONE found for \"{artist} - {title}\"");
    }

    clip_cache().write().await.insert(cache_key, result.clone());
    result
}

#[cfg(test)]
mod tests {
    use super::{
        collect_yt_candidates, evaluate_and_rank, parse_duration_text, parse_jiosaavn_results,
        score_candidate, MatchCandidate,
    };

    fn make_cand(
        id: &str,
        title: &str,
        ch: &str,
        dur: Option<u64>,
        is_ytm: bool,
    ) -> MatchCandidate {
        MatchCandidate {
            id: id.into(),
            title: title.into(),
            artist_or_channel: ch.into(),
            duration_sec: dur,
            is_ytm_song: is_ytm,
            direct_url: None,
            user_agent: String::new(),
            quality_tag: String::new(),
        }
    }

    #[test]
    fn parses_youtube_duration_strings() {
        assert_eq!(parse_duration_text("3:42"), Some(222));
        assert_eq!(parse_duration_text("0:35"), Some(35));
        assert_eq!(parse_duration_text("1:02:15"), Some(3735));
        assert_eq!(parse_duration_text("LIVE"), None);
        assert_eq!(parse_duration_text(""), None);
    }

    #[test]
    fn jiosaavn_rejects_karaoke_and_selects_320kbps_original() {
        let sample = serde_json::json!({
            "success": true,
            "data": {
                "results": [
                    {
                        "id": "fake1",
                        "name": "Blinding Lights (Nightcore)",
                        "duration": 137,
                        "artists": { "primary": [{ "name": "Novacore" }] },
                        "downloadUrl": [{ "quality": "320kbps", "url": "https://aac.saavncdn.com/fake_320.mp4" }]
                    },
                    {
                        "id": "karaoke2",
                        "name": "Blinding Lights (By The Weeknd) (Melody Karaoke Version)",
                        "duration": 201,
                        "artists": { "primary": [{ "name": "ZZang KARAOKE" }] },
                        "downloadUrl": [{ "quality": "320kbps", "url": "https://aac.saavncdn.com/kar_320.mp4" }]
                    },
                    {
                        "id": "orig3",
                        "name": "Blinding Lights",
                        "duration": 200,
                        "artists": { "primary": [{ "name": "The Weeknd" }] },
                        "downloadUrl": [
                            { "quality": "160kbps", "url": "https://aac.saavncdn.com/orig_160.mp4" },
                            { "quality": "320kbps", "url": "https://aac.saavncdn.com/orig_320.mp4" }
                        ]
                    }
                ]
            }
        });
        let cands = parse_jiosaavn_results(&sample);
        assert_eq!(cands.len(), 3);
        let (accepted, _) = evaluate_and_rank(cands, 200, "The Weeknd", "Blinding Lights", 140);
        let (winner, _) = accepted.first().expect("original must be picked");
        assert_eq!(winner.id, "orig3");
        assert_eq!(winner.quality_tag, "320kbps");
        assert!(winner
            .direct_url
            .as_deref()
            .unwrap_or_default()
            .ends_with("orig_320.mp4"));
    }

    #[test]
    fn prefers_official_ytm_song_and_penalizes_non_originals() {
        let cands = vec![
            make_cand("slow1111111", "Забытый бала (slowed + reverb)", "Chill Vibes", Some(265), false),
            make_cand("ai222222222", "Забытый бала (AI Cover Suno)", "Neural Music - Topic", Some(222), false),
            make_cand("wrong333333", "Доза", "22 Герца", Some(129), true),
            make_cand("tfRddjhml5U", "Забытый бала", "Santiz - Topic", Some(223), true),
        ];
        let (ranked, _) = evaluate_and_rank(cands, 222, "Santiz", "Забытый бала", -150);
        assert_eq!(ranked.first().map(|(c, _)| c.id.as_str()), Some("tfRddjhml5U"));
        assert!(!ranked.iter().any(|(c, _)| c.id == "wrong333333"));
    }

    #[test]
    fn keeps_acoustic_or_remix_when_present_in_original_spotify_title() {
        let acoustic = make_cand("acou1111111", "Song Name (Acoustic)", "Artist - Topic", Some(200), true);
        let sc_orig_acoustic = score_candidate(&acoustic, 200, "Artist", "Song Name (Acoustic)").unwrap();
        let sc_orig_studio = score_candidate(&acoustic, 200, "Artist", "Song Name").unwrap();
        assert!(sc_orig_acoustic > sc_orig_studio + 70);
    }

    #[test]
    fn strictly_rejects_unrelated_artist_even_if_first_result() {
        let cands = vec![
            make_cand("other111111", "Лирика", "Совершенно Другой Артист - Topic", Some(173), true),
            make_cand("wrong222222", "Другая песня", "Вектор А - Topic", Some(173), true),
        ];
        let (ranked, _) = evaluate_and_rank(cands, 173, "Вектор А", "Лирика", -150);
        assert!(ranked.is_empty());
    }

    #[test]
    fn collects_candidates_with_duration_from_youtubei_json() {
        let sample = serde_json::json!({
            "contents": [
                {
                    "videoRenderer": {
                        "videoId": "1QVd3MnXJH8",
                        "title": { "runs": [{ "text": "Untouchable" }] },
                        "ownerText": { "runs": [{ "text": "Miyagi - Topic" }] },
                        "lengthText": { "simpleText": "3:33" }
                    }
                }
            ]
        });
        let mut out = Vec::new();
        collect_yt_candidates(&sample, &mut out);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].id, "1QVd3MnXJH8");
        assert_eq!(out[0].duration_sec, Some(213));
        assert_eq!(out[0].artist_or_channel, "Miyagi - Topic");
    }

    #[tokio::test]
    #[ignore]
    async fn live_resolves_music_video_clip() {
        let info = super::resolve_music_video(
            "sp:weeknd_clip_test",
            "The Weeknd",
            "Blinding Lights",
            200_000,
        )
        .await
        .expect("music video clip must resolve");
        assert!(!info.video_id.is_empty());
        let url = info.stream_url.expect("proxy video stream URL must exist");
        assert!(url.starts_with("http://127.0.0.1:"));
        println!(
            "LIVE CLIP OK: vid={} title=\"{}\" ch=\"{}\" url={}",
            info.video_id, info.title, info.channel, url
        );
    }

    #[test]
    fn clip_scoring_prefers_official_music_video_over_lyrics_and_reaction() {
        let cands = vec![
            make_cand("lyr11111111", "The Weeknd - Blinding Lights (Lyrics)", "7clouds", Some(200), false),
            make_cand("rea22222222", "The Weeknd - Blinding Lights Реакция", "Blogger", Some(260), false),
            make_cand("mv333333333", "The Weeknd - Blinding Lights (Official Video)", "TheWeekndVEVO", Some(262), false),
        ];
        let mut best: Option<(String, i32)> = None;
        for c in cands {
            if let Ok(sc) = super::score_clip_candidate(&c, 200, "The Weeknd", "Blinding Lights") {
                if best.as_ref().map(|b| sc > b.1).unwrap_or(true) {
                    best = Some((c.id, sc));
                }
            }
        }
        assert_eq!(best.map(|b| b.0).as_deref(), Some("mv333333333"));
    }

    #[tokio::test]
    #[ignore]
    async fn live_spotube_sourced_track_jiosaavn_and_fallback() {
        // Имитируем предпрогрев на старте приложения (как в main.rs)
        super::prewarm_audio_engines().await;

        let local_client = reqwest::Client::builder()
            .no_proxy()
            .timeout(std::time::Duration::from_secs(10))
            .build()
            .unwrap();

        for (tid, art, title, dur) in [
            ("sp:fast_v3_1", "Arijit Singh", "Kesariya", 268u64),
            ("sp:fast_v3_2", "Big Baby Tape", "Gimme The Loot", 133u64),
            ("sp:fast_v3_3", "Santiz", "Забытый бала", 222u64),
            ("sp:fast_v3_4", "YASMI", "Давай заново 2", 94u64),
            ("sp:fast_v3_5", "The Weeknd", "Blinding Lights", 200u64),
        ] {
            let t0 = std::time::Instant::now();
            let res = super::resolve_audio_url(tid, art, title, dur * 1000)
                .await
                .expect("track must resolve to direct <audio> stream");
            let ms = t0.elapsed().as_millis();
            assert!(res.stream_url.starts_with("http://127.0.0.1:"));

            // Имитируем точный запрос WebView2 <audio>: GET с Range: bytes=0-65535 + проверка CORS + проверка >1.5MB
            let r1 = local_client
                .get(&res.stream_url)
                .header(reqwest::header::RANGE, "bytes=0-65535")
                .send()
                .await
                .expect("proxy start request must succeed");
            assert!(
                r1.status().as_u16() == 200 || r1.status().as_u16() == 206,
                "start status for {} - {} was {}",
                art,
                title,
                r1.status()
            );
            assert_eq!(
                r1.headers()
                    .get("access-control-allow-origin")
                    .and_then(|v| v.to_str().ok()),
                Some("*")
            );
            let start_bytes = r1.bytes().await.expect("must read audio bytes");
            assert!(start_bytes.len() >= 16384, "too few start bytes");

            let r2 = local_client
                .get(&res.stream_url)
                .header(reqwest::header::RANGE, "bytes=1500000-1504095")
                .send()
                .await
                .expect("proxy mid request must succeed");
            let mid_code = r2.status().as_u16();
            assert!(
                mid_code == 200 || mid_code == 206 || mid_code == 416,
                "1.5MB range for {} - {} failed with {}",
                art,
                title,
                mid_code
            );

            let t1 = std::time::Instant::now();
            let res_cached = super::resolve_audio_url(tid, art, title, dur * 1000)
                .await
                .expect("cached track must resolve");
            let cached_ms = t1.elapsed().as_millis();
            assert_eq!(res.provider, res_cached.provider);
            assert!(cached_ms < 50);
            println!(
                "LIVE FULL-AUDIO OK: {} - {} -> provider={} id={} score={} start={}B mid_http={} (first={}ms, cached={}ms)",
                art, title, res.provider, res.matched_id, res.score, start_bytes.len(), mid_code, ms, cached_ms
            );
        }
    }
}
