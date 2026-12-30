//! Аудио-движок и подбор оригинальных треков по архитектуре Spotube (`SourcedTrack` + `MatchAlgorithm`):
//! 1. Строгий локальный кэш сопоставлений `spotify_track_id -> CachedMatch` (в памяти + JSON на диске).
//! 2. Провайдер 1: JioSaavn API (`320kbps` / `160kbps` m4a/mp4 без DRM и без кода 150).
//! 3. Провайдер 2: YouTube Direct — Windows `yt-dlp` (если установлен рядом с `.exe`, в `%LOCALAPPDATA%\spotirust` или в `PATH`)
//!    + кроссплатформенный InnerTube API (`IOS` / `ANDROID` / `ANDROID_VR`) с отбором `audio/mp4` из `adaptiveFormats`.
//! 4. Провайдер 3: параллельный опрос живых зеркал Piped / Invidious.
//! 5. Локальный Range-прокси HTTP-сервер на `127.0.0.1` (CORS-free, `GET`/`HEAD`/`OPTIONS`, умные чанки при 403)
//!    для прямого двухдекового HTML5 `<audio>` (`#sp-audio-0` / `#sp-audio-1`) — полностью без YouTube `<iframe>`.

use crate::auth::WEB_UA;
use futures_util::StreamExt;
use regex::Regex;
use reqwest::header::{ACCEPT_ENCODING, CONTENT_TYPE, ORIGIN, RANGE, REFERER, USER_AGENT};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::io::SeekFrom;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{Mutex, RwLock};
use tokio::task::JoinSet;

const MEMORY_CACHE_TTL: Duration = Duration::from_secs(45 * 60);
/// Подпись прямых ссылок Яндекс Музыки живёт ~5–10 минут — кэшируем не дольше 6 минут.
const YANDEX_CACHE_TTL: Duration = Duration::from_secs(6 * 60);
const PROXY_HEAD_CACHE_BYTES: usize = 262_144;
const DISK_URL_TTL_SECS: u64 = 90 * 60;
const DISK_CACHE_SCHEMA_VER: u32 = 3;
const MIN_CACHED_AUDIO_BYTES: u64 = 16_384;
const MAX_CACHE_DOWNLOAD_BYTES: u64 = 250 * 1024 * 1024;
const VISIONOS_UA: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 15_7_3) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.0 Safari/605.1.15";

const JIOSAAVN_ENDPOINTS: &[&str] = &[
    "https://saavn.sumit.co/api/search/songs",
    "https://saavn.dev/api/search/songs",
    "https://jiosaavn-api-privatecvc2.vercel.app/search/songs",
];

const PIPED_INSTANCES: &[&str] = &[
    "https://api.piped.private.coffee",
    "https://pipedapi.kavin.rocks",
    "https://pipedapi.adminforge.de",
    "https://pipedapi.drgns.space",
    "https://pipedapi.leptons.xyz",
];

const INVIDIOUS_INSTANCES: &[&str] = &[
    "https://inv.nadeko.net",
    "https://yewtu.be",
    "https://invidious.nerdvpn.de",
    "https://inv.perditum.com",
    "https://yt.artemislena.eu",
];

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AudioProvider {
    Yandex,
    JioSaavn,
    SoundCloud,
    YtDlp,
    InnerTube,
    Piped,
    Invidious,
    Cached,
}

impl AudioProvider {
    pub fn as_str(&self) -> &'static str {
        match self {
            AudioProvider::Yandex => "Yandex Music",
            AudioProvider::JioSaavn => "JioSaavn",
            AudioProvider::SoundCloud => "SoundCloud",
            AudioProvider::YtDlp => "yt-dlp",
            AudioProvider::InnerTube => "InnerTube",
            AudioProvider::Piped => "Piped",
            AudioProvider::Invidious => "Invidious",
            AudioProvider::Cached => "Offline Cache",
        }
    }

    pub fn badge_label(&self) -> &'static str {
        match self {
            AudioProvider::Yandex => "Яндекс",
            AudioProvider::JioSaavn => "JioSaavn",
            AudioProvider::SoundCloud => "SoundCloud",
            AudioProvider::Cached => "Офлайн",
            AudioProvider::YtDlp
            | AudioProvider::InnerTube
            | AudioProvider::Piped
            | AudioProvider::Invidious => "YouTube",
        }
    }

    pub fn badge_label_from_str(provider: &str) -> &'static str {
        match provider.trim() {
            "Yandex Music" | "Яндекс" => "Яндекс",
            "JioSaavn" => "JioSaavn",
            "SoundCloud" => "SoundCloud",
            "Local File" | "Локально" => "Локально",
            "Offline Cache" | "Cached" | "Офлайн" => "Офлайн",
            "yt-dlp" | "InnerTube" | "Piped" | "Invidious" | "YouTube" => "YouTube",
            _ => "YouTube",
        }
    }
}

/// Готовый к воспроизведению трек (аналог `SourcedTrack` в Spotube):
/// содержит основной локальный Range-прокси URL и резервные URL кандидатов (siblings) на случай 403/ошибки `<audio>`.
#[derive(Clone, Debug, Serialize)]
pub struct SourcedTrack {
    #[serde(rename = "trackId", default)]
    pub track_id: String,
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
struct UpstreamHeadCache {
    content_type: String,
    total_len: Option<u64>,
    prefix: Vec<u8>,
}

#[derive(Clone, Debug)]
enum ProxyStreamTarget {
    Upstream {
        url: String,
        ua: String,
        referer: Option<String>,
        head_cache: Arc<RwLock<Option<UpstreamHeadCache>>>,
        head_fetch_lock: Arc<Mutex<()>>,
        created: Instant,
    },
    HlsManifest {
        url: String,
        ua: String,
        referer: Option<String>,
        created: Instant,
    },
    Buffered {
        data: Arc<Vec<u8>>,
        content_type: String,
        created: Instant,
    },
    LocalFile {
        path: PathBuf,
        content_type: String,
        created: Instant,
    },
}

impl ProxyStreamTarget {
    fn created(&self) -> Instant {
        match self {
            ProxyStreamTarget::Upstream { created, .. } => *created,
            ProxyStreamTarget::HlsManifest { created, .. } => *created,
            ProxyStreamTarget::Buffered { created, .. } => *created,
            ProxyStreamTarget::LocalFile { created, .. } => *created,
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

fn shared_client() -> &'static reqwest::Client {
    crate::http_client::fast_search_client()
}

pub(crate) fn shared_http_client() -> &'static reqwest::Client {
    crate::http_client::fast_search_client()
}

fn http_client() -> &'static reqwest::Client {
    crate::http_client::fast_search_client()
}

fn stream_client() -> &'static reqwest::Client {
    crate::http_client::stream_client()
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
        crate::soundcloud::get_client_id(false),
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

fn last_resolve_diag_map() -> &'static std::sync::RwLock<HashMap<String, String>> {
    static MAP: OnceLock<std::sync::RwLock<HashMap<String, String>>> = OnceLock::new();
    MAP.get_or_init(|| std::sync::RwLock::new(HashMap::new()))
}

fn set_last_track_diag(track_id: &str, diag: String) {
    let key = track_id.trim();
    if key.is_empty() || diag.is_empty() {
        return;
    }
    if let Ok(mut map) = last_resolve_diag_map().write() {
        if map.len() > 256 {
            map.clear();
        }
        map.insert(key.to_string(), diag);
    }
}

/// Возвращает последнюю краткую диагностику резолва/провайдеров для `track_id`
/// (например: `YM expired | YT 403 | SC 200 text/html | JS 0`).
pub fn get_last_track_diag(track_id: &str) -> String {
    let key = track_id.trim();
    if key.is_empty() {
        return String::new();
    }
    last_resolve_diag_map()
        .read()
        .ok()
        .and_then(|m| m.get(key).cloned())
        .unwrap_or_default()
}

async fn save_disk_match(track_id: &str, entry: DiskMatchEntry) {
    if track_id.trim().is_empty() {
        return;
    }
    // Прямые подписанные ссылки Яндекса живут 5–10 минут — не сохраняем их в дисковый кэш.
    if entry.provider == AudioProvider::Yandex {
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

fn proxy_server_state() -> &'static Mutex<(Option<u16>, Option<Instant>)> {
    static PORT: OnceLock<Mutex<(Option<u16>, Option<Instant>)>> = OnceLock::new();
    PORT.get_or_init(|| Mutex::new((None, None)))
}

/// Заменяет номер порта в локальном URL `http://127.0.0.1:<old>/...` (или `http://localhost:<old>/...`).
pub fn rewrite_local_proxy_port(url: &str, new_port: u16) -> String {
    for prefix in ["http://127.0.0.1:", "http://localhost:"] {
        if let Some(rest) = url.strip_prefix(prefix) {
            if let Some(slash_idx) = rest.find('/') {
                return format!("{prefix}{new_port}{}", &rest[slash_idx..]);
            }
            return format!("{prefix}{new_port}");
        }
    }
    url.to_string()
}

fn is_local_proxy_url(url: &str) -> bool {
    url.starts_with("http://127.0.0.1:") || url.starts_with("http://localhost:")
}

async fn is_proxy_port_alive(port: u16) -> bool {
    let Ok(Ok(mut stream)) =
        tokio::time::timeout(Duration::from_millis(250), TcpStream::connect(("127.0.0.1", port)))
            .await
    else {
        return false;
    };
    let req = b"GET /ping HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n";
    if tokio::time::timeout(Duration::from_millis(250), stream.write_all(req))
        .await
        .ok()
        .and_then(|r| r.ok())
        .is_none()
    {
        return false;
    }
    let mut buf = [0u8; 24];
    match tokio::time::timeout(Duration::from_millis(250), stream.read(&mut buf)).await {
        Ok(Ok(n)) if n >= 12 => buf[..n].starts_with(b"HTTP/1.1 200"),
        _ => false,
    }
}

async fn rewrite_memory_cache_proxy_port(new_port: u16) {
    let mut cache = memory_cache().write().await;
    for (sourced, _) in cache.values_mut() {
        if is_local_proxy_url(&sourced.stream_url) {
            sourced.stream_url = rewrite_local_proxy_port(&sourced.stream_url, new_port);
        }
        for fb in &mut sourced.fallback_urls {
            if is_local_proxy_url(fb) {
                *fb = rewrite_local_proxy_port(fb, new_port);
            }
        }
    }
}

async fn ensure_proxy_server_port_inner(force_probe: bool) -> Result<u16, String> {
    let mut guard = proxy_server_state().lock().await;
    let old_port = guard.0;
    if let Some(p) = old_port {
        let recently_ok = !force_probe
            && guard
                .1
                .map(|ts| ts.elapsed() < Duration::from_millis(1500))
                .unwrap_or(false);
        if recently_ok {
            return Ok(p);
        }
        if is_proxy_port_alive(p).await {
            guard.1 = Some(Instant::now());
            return Ok(p);
        }
        eprintln!("[PROXY] local TCP listener on 127.0.0.1:{p} is unresponsive, restarting...");
    }

    // При перезапуске сначала пробуем вернуть тот же порт, иначе берём свободный порт от ОС.
    let listener = if let Some(prev) = old_port {
        match TcpListener::bind(("127.0.0.1", prev)).await {
            Ok(l) => l,
            Err(_) => TcpListener::bind("127.0.0.1:0")
                .await
                .map_err(|e| format!("Не удалось поднять локальный аудио-прокси: {e}"))?,
        }
    } else {
        TcpListener::bind("127.0.0.1:0")
            .await
            .map_err(|e| format!("Не удалось поднять локальный аудио-прокси: {e}"))?
    };
    let port = listener
        .local_addr()
        .map_err(|e| e.to_string())?
        .port();

    #[cfg(test)]
    {
        let std_listener = listener.into_std().map_err(|e| e.to_string())?;
        let _ = std_listener.set_nonblocking(true);
        std::thread::spawn(move || {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .expect("test proxy runtime");
            rt.block_on(async move {
                let listener = TcpListener::from_std(std_listener).expect("test proxy listener");
                let mut err_streak = 0u32;
                loop {
                    match listener.accept().await {
                        Ok((socket, _)) => {
                            err_streak = 0;
                            let _ = socket.set_nodelay(true);
                            tokio::spawn(handle_proxy_http(socket, port));
                        }
                        Err(_) => {
                            err_streak += 1;
                            if err_streak >= 8 {
                                break;
                            }
                            tokio::time::sleep(Duration::from_millis(50)).await;
                        }
                    }
                }
            });
        });
    }
    #[cfg(not(test))]
    {
        tokio::spawn(async move {
            let mut err_streak = 0u32;
            loop {
                match listener.accept().await {
                    Ok((socket, _)) => {
                        err_streak = 0;
                        let _ = socket.set_nodelay(true);
                        tokio::spawn(handle_proxy_http(socket, port));
                    }
                    Err(e) => {
                        err_streak += 1;
                        if err_streak >= 5 {
                            eprintln!("[PROXY] accept loop dead on 127.0.0.1:{port} ({e}), clearing port");
                            let mut st = proxy_server_state().lock().await;
                            if st.0 == Some(port) {
                                *st = (None, None);
                            }
                            break;
                        }
                        tokio::time::sleep(Duration::from_millis(50)).await;
                    }
                }
            }
        });
    }

    *guard = (Some(port), Some(Instant::now()));
    drop(guard);

    if old_port.is_some() && old_port != Some(port) {
        eprintln!("[PROXY] restarted local HTTP proxy on new port 127.0.0.1:{port}");
        rewrite_memory_cache_proxy_port(port).await;
    }
    Ok(port)
}

/// Поднимает/проверяет локальный Range-прокси сервер на `127.0.0.1` (CORS-free потоки для `<audio>`).
pub async fn ensure_proxy_server_port() -> Result<u16, String> {
    ensure_proxy_server_port_inner(false).await
}

/// Принудительная проверка живости локального TCP listener (`didBecomeActive`, перед скачиванием/стартом)
/// с автоматическим переподнятием сервера при закрытии сокета iOS в фоне.
pub async fn ensure_proxy_server_alive() -> Result<u16, String> {
    ensure_proxy_server_port_inner(true).await
}

async fn refresh_sourced_proxy_urls(mut sourced: SourcedTrack) -> SourcedTrack {
    let needs_proxy = is_local_proxy_url(&sourced.stream_url)
        || sourced.fallback_urls.iter().any(|u| is_local_proxy_url(u));
    if needs_proxy {
        if let Ok(port) = ensure_proxy_server_port().await {
            if is_local_proxy_url(&sourced.stream_url) {
                sourced.stream_url = rewrite_local_proxy_port(&sourced.stream_url, port);
            }
            for fb in &mut sourced.fallback_urls {
                if is_local_proxy_url(fb) {
                    *fb = rewrite_local_proxy_port(fb, port);
                }
            }
        }
    }
    sourced
}

pub(crate) fn is_clean_direct_https_url(url: &str) -> bool {
    let u = url.to_ascii_lowercase();
    if !u.starts_with("https://") {
        return false;
    }
    if u.contains("googlevideo.com") || u.contains(".m3u8") {
        return false;
    }
    u.contains("saavncdn.com")
        || u.contains("sndcdn.com")
        || u.contains("storage.yandex.net")
        || u.contains("strm.yandex.net")
        || u.contains(".mp3")
        || u.contains(".m4a")
        || u.contains(".mp4")
}

/// На iOS проблемные источники (Яндекс, SoundCloud, YouTube) обязательно проксируются
/// через локальный `127.0.0.1/stream` (фикс CORS/ATS/Range и HTML5 код 2), напрямую идёт
/// только чистый JioSaavn CDN (`saavncdn.com`) с прокси в fallback.
/// На Desktop/Android чистые HTTPS-потоки (`m4a`/`mp3`) отдаются напрямую, с прокси в fallback.
pub(crate) fn select_direct_or_proxy(
    direct_url: String,
    proxy_opt: Option<String>,
) -> (String, Vec<String>) {
    #[cfg(target_os = "ios")]
    {
        let u = direct_url.to_ascii_lowercase();
        if u.starts_with("https://") && u.contains("saavncdn.com") && !u.contains(".m3u8") {
            return (direct_url, proxy_opt.into_iter().collect());
        }
        if let Some(p) = proxy_opt {
            return (p, vec![direct_url]);
        }
        return (direct_url, Vec::new());
    }
    #[cfg(not(target_os = "ios"))]
    {
        if is_clean_direct_https_url(&direct_url) {
            (direct_url, proxy_opt.into_iter().collect())
        } else if let Some(p) = proxy_opt {
            (p, Vec::new())
        } else {
            (direct_url, Vec::new())
        }
    }
}

fn make_proxy_key(prefix: char, seed_a: &str, seed_b: &str) -> String {
    let id = NEXT_PROXY_KEY.fetch_add(1, Ordering::Relaxed);
    let mut hasher = Sha256::new();
    hasher.update(seed_a.as_bytes());
    hasher.update(b"|");
    hasher.update(seed_b.as_bytes());
    let digest = hasher.finalize();
    format!(
        "{prefix}{id}_{:02x}{:02x}{:02x}{:02x}",
        digest[0], digest[1], digest[2], digest[3]
    )
}

fn append_tid_to_proxy_url(url: &str, clean_tid: &str) -> String {
    if clean_tid.is_empty()
        || !url.starts_with("http://127.0.0.1:")
        || url.contains("&tid=")
        || url.contains("?tid=")
    {
        return url.to_string();
    }
    let sep = if url.contains('?') { '&' } else { '?' };
    format!("{url}{sep}tid={}", urlencoding::encode(clean_tid))
}

pub(crate) fn attach_track_id_to_sourced(mut sourced: SourcedTrack, track_id: &str) -> SourcedTrack {
    let clean_tid = track_id.trim();
    if !clean_tid.is_empty() {
        sourced.track_id = clean_tid.to_string();
        sourced.stream_url = append_tid_to_proxy_url(&sourced.stream_url, clean_tid);
        sourced.fallback_urls = sourced
            .fallback_urls
            .into_iter()
            .map(|u| append_tid_to_proxy_url(&u, clean_tid))
            .collect();
    }
    sourced
}

pub(crate) async fn register_proxy_stream(url: String, ua: String) -> Option<String> {
    register_proxy_stream_with_referer(url, ua, None).await
}

pub(crate) async fn register_proxy_stream_with_referer(
    url: String,
    ua: String,
    referer: Option<String>,
) -> Option<String> {
    let port = ensure_proxy_server_port().await.ok()?;
    let key = make_proxy_key('s', &url, &ua);
    {
        let mut map = proxy_stream_map().write().await;
        if map.len() > 1200 {
            let cutoff = Duration::from_secs(90 * 60);
            map.retain(|_, v| v.created().elapsed() < cutoff);
        }
        map.insert(
            key.clone(),
            ProxyStreamTarget::Upstream {
                url,
                ua,
                referer,
                head_cache: Arc::new(RwLock::new(None)),
                head_fetch_lock: Arc::new(Mutex::new(())),
                created: Instant::now(),
            },
        );
    }
    Some(format!("http://127.0.0.1:{port}/stream?key={key}"))
}

/// Регистрирует видеопоток вкладки «Кино» (HLS `.m3u8` с переписыванием сегментов или прямой `.mp4`/`.vtt`)
/// в локальном HTTP-прокси `127.0.0.1` с нужными `Referer`/`User-Agent` и поддержкой `206 Partial Content`.
pub async fn register_cinema_proxy_stream(
    url: String,
    ua: String,
    referer: Option<String>,
    is_hls_hint: bool,
) -> Option<String> {
    let trimmed = url.trim().to_string();
    if trimmed.is_empty() {
        return None;
    }
    let port = ensure_proxy_server_port().await.ok()?;
    let looks_hls = is_hls_hint || trimmed.to_ascii_lowercase().contains(".m3u8");
    if looks_hls {
        let key = make_proxy_key('m', &trimmed, &ua);
        {
            let mut map = proxy_stream_map().write().await;
            if map.len() > 4096 {
                let cutoff = Duration::from_secs(120 * 60);
                map.retain(|_, v| v.created().elapsed() < cutoff);
            }
            map.insert(
                key.clone(),
                ProxyStreamTarget::HlsManifest {
                    url: trimmed,
                    ua,
                    referer,
                    created: Instant::now(),
                },
            );
        }
        Some(format!("http://127.0.0.1:{port}/stream.m3u8?key={key}"))
    } else {
        register_proxy_stream_with_referer(trimmed, ua, referer).await
    }
}

/// Регистрирует синтетический master `.m3u8` манифест (например, фиксированное разрешение `1080p` +
/// привязанная к нему `#EXT-X-MEDIA:TYPE=AUDIO` дорожка) с переписыванием всех ссылок на `127.0.0.1`.
pub async fn register_cinema_synthetic_m3u8(
    manifest_text: &str,
    base_url: &str,
    ua: String,
    referer: Option<String>,
) -> Option<String> {
    let port = ensure_proxy_server_port().await.ok()?;
    let mut pending_inserts: Vec<(String, ProxyStreamTarget)> = Vec::new();
    let rewritten = rewrite_hls_manifest_text(manifest_text, base_url, |abs_url, is_sub_m3u8| {
        if is_sub_m3u8 {
            let sub_key = make_proxy_key('m', &abs_url, &ua);
            pending_inserts.push((
                sub_key.clone(),
                ProxyStreamTarget::HlsManifest {
                    url: abs_url,
                    ua: ua.clone(),
                    referer: referer.clone(),
                    created: Instant::now(),
                },
            ));
            format!("http://127.0.0.1:{port}/stream.m3u8?key={sub_key}")
        } else {
            let sub_key = make_proxy_key('v', &abs_url, &ua);
            pending_inserts.push((
                sub_key.clone(),
                ProxyStreamTarget::Upstream {
                    url: abs_url,
                    ua: ua.clone(),
                    referer: referer.clone(),
                    head_cache: Arc::new(RwLock::new(None)),
                    head_fetch_lock: Arc::new(Mutex::new(())),
                    created: Instant::now(),
                },
            ));
            format!("http://127.0.0.1:{port}/stream?key={sub_key}")
        }
    });
    if !pending_inserts.is_empty() {
        let mut map = proxy_stream_map().write().await;
        if map.len() + pending_inserts.len() > 4096 {
            let cutoff = Duration::from_secs(120 * 60);
            map.retain(|_, v| v.created().elapsed() < cutoff);
        }
        for (k, v) in pending_inserts {
            map.insert(k, v);
        }
    }
    register_buffered_stream(rewritten.into_bytes(), "application/vnd.apple.mpegurl").await
}

/// Тихий фоновый прогрев первых `256 KB` + `Content-Length` для прокси-потока `127.0.0.1/stream?key=...`,
/// чтобы первый запрос `<audio>`, probe `Range: bytes=0-1` и бесшовный gapless-переход отдавались за 0 мс из RAM.
pub async fn warm_proxy_head(stream_url: &str) -> bool {
    let Some(key) = stream_url
        .split("key=")
        .nth(1)
        .map(|s| s.split('&').next().unwrap_or(s))
        .filter(|s| !s.is_empty())
    else {
        return false;
    };
    let target = proxy_stream_map().read().await.get(key).cloned();
    match target {
        Some(ProxyStreamTarget::LocalFile { .. }) | Some(ProxyStreamTarget::Buffered { .. }) => {
            true
        }
        Some(ProxyStreamTarget::Upstream {
            url,
            ua,
            referer,
            head_cache,
            head_fetch_lock,
            ..
        }) => {
            if head_cache.read().await.is_some() {
                return true;
            }
            fetch_and_cache_upstream_head(
                &url,
                &ua,
                referer.as_deref(),
                &head_cache,
                &head_fetch_lock,
                true,
            )
            .await
            .is_some()
        }
        Some(ProxyStreamTarget::HlsManifest { .. }) | None => false,
    }
}

/// Прямой источник потока для нативного декодера iOS (`symphonia`):
/// избегает лишнего HTTP-запроса на `127.0.0.1` для локальных файлов и RAM-буферов,
/// а HLS-манифесты сразу направляет в фолбэк `AVQueuePlayer`.
#[derive(Clone, Debug)]
pub enum ResolvedStreamSource {
    LocalFile(PathBuf),
    Buffered(Arc<Vec<u8>>),
    Hls,
    Http(String),
}

/// Определяет реальный источник для `stream_url` / `track_id` (локальный кэш -> RAM-буфер -> HLS -> HTTP).
pub async fn lookup_stream_source(stream_url: &str, track_id: &str) -> ResolvedStreamSource {
    let trimmed = stream_url.trim();
    if trimmed.contains(".m3u8") || trimmed.contains("/stream.m3u8") {
        return ResolvedStreamSource::Hls;
    }
    if let Some(key) = trimmed
        .split("key=")
        .nth(1)
        .map(|s| s.split('&').next().unwrap_or(s))
        .filter(|s| !s.is_empty())
    {
        if let Some(target) = proxy_stream_map().read().await.get(key).cloned() {
            match target {
                ProxyStreamTarget::LocalFile { path, .. } if path.exists() => {
                    return ResolvedStreamSource::LocalFile(path);
                }
                ProxyStreamTarget::Buffered { data, .. } if !data.is_empty() => {
                    return ResolvedStreamSource::Buffered(data);
                }
                ProxyStreamTarget::HlsManifest { .. } => {
                    return ResolvedStreamSource::Hls;
                }
                _ => {}
            }
        }
    }
    if !track_id.is_empty() && is_track_cached(track_id) {
        let p = cached_audio_path(track_id);
        if p.exists() {
            return ResolvedStreamSource::LocalFile(p);
        }
    }
    ResolvedStreamSource::Http(trimmed.to_string())
}

pub(crate) async fn register_buffered_stream(data: Vec<u8>, content_type: &str) -> Option<String> {
    if data.is_empty() {
        return None;
    }
    let port = ensure_proxy_server_port().await.ok()?;
    let head_sig = format!(
        "{}:{:02x?}",
        data.len(),
        &data[..data.len().min(32)]
    );
    let key = make_proxy_key('b', content_type, &head_sig);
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
    if content_type.eq_ignore_ascii_case("application/vnd.apple.mpegurl")
        || content_type.eq_ignore_ascii_case("application/x-mpegurl")
    {
        Some(format!("http://127.0.0.1:{port}/stream.m3u8?key={key}"))
    } else {
        Some(format!("http://127.0.0.1:{port}/stream?key={key}"))
    }
}

pub async fn register_file_stream(path: PathBuf, content_type: &str) -> Result<String, String> {
    let port = ensure_proxy_server_port().await?;
    let key = make_proxy_key('f', &path.to_string_lossy(), content_type);
    {
        let mut map = proxy_stream_map().write().await;
        if map.len() > 250 {
            let cutoff = Duration::from_secs(90 * 60);
            map.retain(|_, v| v.created().elapsed() < cutoff);
        }
        map.insert(
            key.clone(),
            ProxyStreamTarget::LocalFile {
                path,
                content_type: content_type.to_string(),
                created: Instant::now(),
            },
        );
    }
    Ok(format!("http://127.0.0.1:{port}/stream?key={key}"))
}

/// Определяет реальный аудио MIME-тип по магическим байтам файла (для кэшированных треков,
/// сохранённых под `.m4a`, которые фактически могут быть MP3 / AAC / FLAC / OGG / WAV).
fn detect_audio_mime_from_header(head: &[u8], fallback: &str) -> String {
    if head.len() >= 12 && &head[4..8] == b"ftyp" {
        return "audio/mp4".to_string();
    }
    if head.len() >= 3 && &head[0..3] == b"ID3" {
        return "audio/mpeg".to_string();
    }
    if head.len() >= 4 && &head[0..4] == b"fLaC" {
        return "audio/flac".to_string();
    }
    if head.len() >= 4 && &head[0..4] == b"OggS" {
        return "audio/ogg".to_string();
    }
    if head.len() >= 12 && &head[0..4] == b"RIFF" && &head[8..12] == b"WAVE" {
        return "audio/wav".to_string();
    }
    if head.len() >= 2 && head[0] == 0xFF && (head[1] & 0xE0) == 0xE0 {
        // ADTS AAC has layer bits (bits 1..2) == 00 (e.g. 0xFF 0xF1 / 0xFF 0xF9); MP3 has layer != 00
        if (head[1] & 0x06) == 0 {
            return "audio/aac".to_string();
        }
        return "audio/mpeg".to_string();
    }
    fallback.to_string()
}

async fn serve_file_to_socket(
    mut socket: TcpStream,
    path: PathBuf,
    content_type: &str,
    range_hdr: Option<String>,
    head_only: bool,
) {
    let Ok(mut file) = tokio::fs::File::open(&path).await else {
        let _ = socket
            .write_all(b"HTTP/1.1 404 Not Found\r\nAccess-Control-Allow-Origin: *\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
            .await;
        return;
    };
    let Ok(meta) = file.metadata().await else {
        let _ = socket
            .write_all(b"HTTP/1.1 404 Not Found\r\nAccess-Control-Allow-Origin: *\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
            .await;
        return;
    };
    let total = meta.len();
    if total == 0 {
        let _ = socket
            .write_all(b"HTTP/1.1 404 Not Found\r\nAccess-Control-Allow-Origin: *\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
            .await;
        return;
    }

    let mut magic = [0u8; 16];
    let magic_len = file.read(&mut magic).await.unwrap_or(0);
    let effective_content_type = detect_audio_mime_from_header(&magic[..magic_len], content_type);

    let (status_line, start, end, content_range_hdr) = if let Some(ref rh) = range_hdr {
        let trimmed = rh.trim();
        let spec_opt = trimmed
            .strip_prefix("bytes=")
            .or_else(|| trimmed.strip_prefix("BYTES="));
        if let Some(spec) = spec_opt {
            let first_range = spec.split(',').next().unwrap_or("").trim();
            if let Some((s_str, e_str)) = first_range.split_once('-') {
                let s_str = s_str.trim();
                let e_str = e_str.trim();
                let parsed = if s_str.is_empty() {
                    // bytes=-SUFFIX
                    e_str.parse::<u64>().ok().filter(|&suf| suf > 0).map(|suf| {
                        let start = total.saturating_sub(suf);
                        (start, total - 1)
                    })
                } else {
                    s_str.parse::<u64>().ok().and_then(|s| {
                        if e_str.is_empty() {
                            Some((s, total - 1))
                        } else {
                            e_str.parse::<u64>().ok().map(|e| (s, e.min(total - 1)))
                        }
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
        "{status_line}\r\nContent-Type: {effective_content_type}\r\nAccept-Ranges: bytes\r\nCache-Control: no-store, no-cache, must-revalidate\r\nPragma: no-cache\r\nAccess-Control-Allow-Origin: *\r\nAccess-Control-Allow-Headers: Range\r\nAccess-Control-Expose-Headers: Content-Range, Content-Length, Accept-Ranges\r\nContent-Length: {len}\r\n"
    );
    if let Some(cr) = content_range_hdr {
        header.push_str(&cr);
    }
    header.push_str("Connection: close\r\n\r\n");

    if socket.write_all(header.as_bytes()).await.is_err() {
        return;
    }
    if head_only {
        let _ = socket.flush().await;
        return;
    }

    if file.seek(SeekFrom::Start(start)).await.is_err() {
        return;
    }

    let mut buf = vec![0u8; 65536];
    let mut remaining = len;
    while remaining > 0 {
        let to_read = remaining.min(buf.len() as u64) as usize;
        match file.read(&mut buf[..to_read]).await {
            Ok(0) => break,
            Ok(n) => {
                if socket.write_all(&buf[..n]).await.is_err() {
                    break;
                }
                remaining -= n as u64;
            }
            Err(_) => break,
        }
    }
    let _ = socket.flush().await;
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
        let trimmed = rh.trim();
        let spec_opt = trimmed
            .strip_prefix("bytes=")
            .or_else(|| trimmed.strip_prefix("BYTES="));
        if let Some(spec) = spec_opt {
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
        "{status_line}\r\nContent-Type: {content_type}\r\nAccept-Ranges: bytes\r\nCache-Control: no-store, no-cache, must-revalidate\r\nPragma: no-cache\r\nAccess-Control-Allow-Origin: *\r\nAccess-Control-Allow-Headers: Range\r\nAccess-Control-Expose-Headers: Content-Range, Content-Length, Accept-Ranges\r\nContent-Length: {len}\r\n"
    );
    if let Some(cr) = content_range_hdr {
        header.push_str(&cr);
    }
    header.push_str("Connection: close\r\n\r\n");

    if socket.write_all(header.as_bytes()).await.is_err() {
        return;
    }
    if head_only {
        let _ = socket.flush().await;
        return;
    }
    let slice = &data[start..=end];
    for chunk in slice.chunks(65536) {
        if socket.write_all(chunk).await.is_err() {
            break;
        }
    }
    let _ = socket.flush().await;
}

async fn handle_proxy_http(mut socket: TcpStream, proxy_port: u16) {
    let mut buf = [0u8; 16384];
    let mut n = 0usize;
    loop {
        if n >= buf.len() {
            break;
        }
        let Ok(Ok(read_now)) =
            tokio::time::timeout(Duration::from_secs(4), socket.read(&mut buf[n..])).await
        else {
            return;
        };
        if read_now == 0 {
            if n == 0 {
                return;
            }
            break;
        }
        n += read_now;
        if buf[..n].windows(4).any(|w| w == b"\r\n\r\n")
            || buf[..n].windows(2).any(|w| w == b"\n\n")
        {
            break;
        }
    }
    if n == 0 {
        return;
    }
    let req = String::from_utf8_lossy(&buf[..n]);
    let mut first_parts = req.lines().next().unwrap_or_default().split_whitespace();
    let method = first_parts.next().unwrap_or("GET");
    let path = first_parts.next().unwrap_or("/");

    if method.eq_ignore_ascii_case("OPTIONS") {
        let _ = socket
            .write_all(b"HTTP/1.1 204 No Content\r\nAccess-Control-Allow-Origin: *\r\nAccess-Control-Allow-Methods: GET, HEAD, OPTIONS\r\nAccess-Control-Allow-Headers: Range, Origin, Content-Type, Accept\r\nConnection: close\r\n\r\n")
            .await;
        return;
    }
    if path == "/ping" {
        let _ = socket
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nOK")
            .await;
        return;
    }
    let head_only = method.eq_ignore_ascii_case("HEAD");

    // Локальный HTML-эндпоинт для резервного YouTube iframe (даёт валидный HTTP Referer
    // вместо схемы dioxus://, устраняя «Ошибку 153» в WKWebView на iOS).
    if let Some(eq) = path.strip_prefix("/yt-embed?") {
        let vid = eq
            .split('&')
            .find_map(|kv| kv.strip_prefix("v="))
            .and_then(|v| urlencoding::decode(v).ok())
            .map(|s| s.into_owned())
            .unwrap_or_default();
        let valid_vid = (6..=20).contains(&vid.len())
            && vid
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
        if !valid_vid {
            let _ = socket
                .write_all(b"HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                .await;
            return;
        }
        let mute_flag = if eq.split('&').any(|kv| kv == "mute=0") {
            "0"
        } else {
            "1"
        };
        let html = format!(
            "<!doctype html><html><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1,maximum-scale=1,user-scalable=no\"><meta name=\"referrer\" content=\"strict-origin-when-cross-origin\"><style>html,body,iframe{{margin:0;padding:0;width:100%;height:100%;background:#000;border:0;overflow:hidden;}}</style></head><body><iframe src=\"https://www.youtube.com/embed/{vid}?playsinline=1&amp;rel=0&amp;autoplay=1&amp;mute={mute_flag}&amp;origin=https://www.youtube.com\" referrerpolicy=\"strict-origin-when-cross-origin\" allow=\"autoplay; encrypted-media; picture-in-picture; fullscreen\" allowfullscreen></iframe></body></html>"
        );
        let resp = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nReferrer-Policy: strict-origin-when-cross-origin\r\nCache-Control: no-store\r\nAccess-Control-Allow-Origin: *\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            html.len(),
            if head_only { "" } else { html.as_str() }
        );
        let _ = socket.write_all(resp.as_bytes()).await;
        return;
    }

    let Some(query) = path
        .strip_prefix("/stream?")
        .or_else(|| path.strip_prefix("/stream.m3u8?"))
    else {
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

    let tid = query
        .split('&')
        .find_map(|kv| kv.strip_prefix("tid="))
        .and_then(|v| urlencoding::decode(v).ok())
        .map(|s| s.into_owned())
        .unwrap_or_default();

    let direct_url_param = query
        .split('&')
        .find_map(|kv| kv.strip_prefix("url="))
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

    // Офлайн-приоритет: если в запросе передан `tid` и файл трека уже есть в локальном дисковом кэше,
    // отдаём его мгновенно прямо с диска (`206 Partial Content`) без обращения к сети!
    if !tid.is_empty() {
        if let Some(cached_path) = existing_cached_audio_path(&tid) {
            touch_file_mtime(&cached_path);
            serve_file_to_socket(socket, cached_path, "audio/mp4", range_hdr, head_only).await;
            return;
        }
    }

    // Поддержка прямого URL-прокси `/stream?url=<encoded>&ref=<encoded>&ua=<encoded>` (HLS + MP4 + сегменты)
    if key.is_empty() && (direct_url_param.starts_with("http://") || direct_url_param.starts_with("https://")) {
        let ref_param = query
            .split('&')
            .find_map(|kv| kv.strip_prefix("ref="))
            .and_then(|v| urlencoding::decode(v).ok())
            .map(|s| s.into_owned())
            .filter(|s| !s.trim().is_empty());
        let ua_param = query
            .split('&')
            .find_map(|kv| kv.strip_prefix("ua="))
            .and_then(|v| urlencoding::decode(v).ok())
            .map(|s| s.into_owned())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| WEB_UA.to_string());
        if path.starts_with("/stream.m3u8?") || direct_url_param.to_ascii_lowercase().contains(".m3u8") {
            serve_hls_manifest_to_socket(
                socket,
                proxy_port,
                &direct_url_param,
                &ua_param,
                ref_param.as_deref(),
                head_only,
            )
            .await;
        } else {
            let hc = Arc::new(RwLock::new(None));
            let hlock = Arc::new(Mutex::new(()));
            stream_upstream_to_socket(
                socket,
                &direct_url_param,
                &ua_param,
                ref_param.as_deref(),
                &hc,
                &hlock,
                range_hdr,
                head_only,
            )
            .await;
        }
        return;
    }

    let target = proxy_stream_map().read().await.get(&key).cloned();
    let Some(t) = target else {
        let _ = socket
            .write_all(b"HTTP/1.1 404 Not Found\r\nAccess-Control-Allow-Origin: *\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
            .await;
        return;
    };

    match t {
        ProxyStreamTarget::Upstream {
            url,
            ua,
            referer,
            head_cache,
            head_fetch_lock,
            ..
        } => {
            stream_upstream_to_socket(
                socket,
                &url,
                &ua,
                referer.as_deref(),
                &head_cache,
                &head_fetch_lock,
                range_hdr,
                head_only,
            )
            .await;
        }
        ProxyStreamTarget::HlsManifest {
            url, ua, referer, ..
        } => {
            serve_hls_manifest_to_socket(
                socket,
                proxy_port,
                &url,
                &ua,
                referer.as_deref(),
                head_only,
            )
            .await;
        }
        ProxyStreamTarget::Buffered {
            data, content_type, ..
        } => {
            serve_buffered_to_socket(socket, data, &content_type, range_hdr, head_only).await;
        }
        ProxyStreamTarget::LocalFile {
            path, content_type, ..
        } => {
            serve_file_to_socket(socket, path, &content_type, range_hdr, head_only).await;
        }
    }
}

/// Разрешает относительный URL внутри HLS `.m3u8` манифеста относительно `base_url`.
pub(crate) fn resolve_hls_uri(base_url: &str, raw_uri: &str) -> String {
    let uri = raw_uri.trim();
    if uri.starts_with("http://") || uri.starts_with("https://") {
        return uri.to_string();
    }
    if uri.starts_with("//") {
        let scheme = if base_url.starts_with("http://") {
            "http:"
        } else {
            "https:"
        };
        return format!("{scheme}{uri}");
    }
    let base_no_q = base_url.split('?').next().unwrap_or(base_url);
    if uri.starts_with('/') {
        if let Some(scheme_pos) = base_no_q.find("://") {
            let rest = &base_no_q[(scheme_pos + 3)..];
            let host_end = rest.find('/').map(|i| scheme_pos + 3 + i).unwrap_or(base_no_q.len());
            return format!("{}{}", &base_no_q[..host_end], uri);
        }
        return uri.to_string();
    }
    if let Some(last_slash) = base_no_q.rfind('/') {
        format!("{}{}", &base_no_q[..=last_slash], uri)
    } else {
        uri.to_string()
    }
}

/// Переписывает все URL сегментов, вложенных плейлистов и `URI="..."` атрибутов в HLS `.m3u8`
/// с помощью переданной функции `rewrite_fn(absolute_url, is_manifest)`.
pub(crate) fn rewrite_hls_manifest_text<F>(
    manifest: &str,
    base_url: &str,
    mut rewrite_fn: F,
) -> String
where
    F: FnMut(String, bool) -> String,
{
    let mut out = String::with_capacity(manifest.len() + 512);
    let mut prev_was_stream_inf = false;
    for line in manifest.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            out.push('\n');
            continue;
        }
        if trimmed.starts_with('#') {
            prev_was_stream_inf = trimmed.starts_with("#EXT-X-STREAM-INF")
                || trimmed.starts_with("#EXT-X-I-FRAME-STREAM-INF");
            if let Some(uri_idx) = trimmed.find("URI=\"") {
                let after = &trimmed[(uri_idx + 5)..];
                if let Some(end_q) = after.find('"') {
                    let raw_uri = &after[..end_q];
                    let abs = resolve_hls_uri(base_url, raw_uri);
                    let is_sub_m3u8 = trimmed.starts_with("#EXT-X-MEDIA")
                        || trimmed.starts_with("#EXT-X-I-FRAME-STREAM-INF")
                        || abs.to_ascii_lowercase().contains(".m3u8");
                    let proxied = rewrite_fn(abs, is_sub_m3u8);
                    out.push_str(&trimmed[..(uri_idx + 5)]);
                    out.push_str(&proxied);
                    out.push_str(&after[end_q..]);
                    out.push('\n');
                    continue;
                }
            }
            out.push_str(trimmed);
            out.push('\n');
        } else {
            let abs = resolve_hls_uri(base_url, trimmed);
            let is_sub_m3u8 = prev_was_stream_inf || abs.to_ascii_lowercase().contains(".m3u8");
            prev_was_stream_inf = false;
            let proxied = rewrite_fn(abs, is_sub_m3u8);
            out.push_str(&proxied);
            out.push('\n');
        }
    }
    out
}

async fn serve_hls_manifest_to_socket(
    mut socket: TcpStream,
    port: u16,
    manifest_url: &str,
    ua: &str,
    referer: Option<&str>,
    head_only: bool,
) {
    let mut req = stream_client()
        .get(manifest_url)
        .header(USER_AGENT, ua)
        .header(ACCEPT_ENCODING, "identity");
    if let Some(r) = referer.filter(|s| !s.trim().is_empty()) {
        req = req.header(REFERER, r);
    }
    let Ok(Ok(resp)) = tokio::time::timeout(Duration::from_secs(12), req.send()).await else {
        let _ = socket
            .write_all(b"HTTP/1.1 502 Bad Gateway\r\nAccess-Control-Allow-Origin: *\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
            .await;
        return;
    };
    if !resp.status().is_success() {
        let _ = socket
            .write_all(b"HTTP/1.1 502 Bad Gateway\r\nAccess-Control-Allow-Origin: *\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
            .await;
        return;
    }
    let final_url = resp.url().as_str().to_string();
    let Ok(Ok(body)) = tokio::time::timeout(Duration::from_secs(12), resp.text()).await else {
        let _ = socket
            .write_all(b"HTTP/1.1 502 Bad Gateway\r\nAccess-Control-Allow-Origin: *\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
            .await;
        return;
    };
    let mut pending_inserts: Vec<(String, ProxyStreamTarget)> = Vec::new();
    let ua_owned = ua.to_string();
    let ref_owned = referer.map(ToString::to_string);
    let rewritten = rewrite_hls_manifest_text(&body, &final_url, |abs_url, is_sub_m3u8| {
        if port == 0 {
            return abs_url;
        }
        if is_sub_m3u8 {
            let sub_key = make_proxy_key('m', &abs_url, &ua_owned);
            pending_inserts.push((
                sub_key.clone(),
                ProxyStreamTarget::HlsManifest {
                    url: abs_url,
                    ua: ua_owned.clone(),
                    referer: ref_owned.clone(),
                    created: Instant::now(),
                },
            ));
            format!("http://127.0.0.1:{port}/stream.m3u8?key={sub_key}")
        } else {
            let sub_key = make_proxy_key('v', &abs_url, &ua_owned);
            pending_inserts.push((
                sub_key.clone(),
                ProxyStreamTarget::Upstream {
                    url: abs_url,
                    ua: ua_owned.clone(),
                    referer: ref_owned.clone(),
                    head_cache: Arc::new(RwLock::new(None)),
                    head_fetch_lock: Arc::new(Mutex::new(())),
                    created: Instant::now(),
                },
            ));
            format!("http://127.0.0.1:{port}/stream?key={sub_key}")
        }
    });
    if !pending_inserts.is_empty() {
        let mut map = proxy_stream_map().write().await;
        if map.len() + pending_inserts.len() > 4096 {
            let cutoff = Duration::from_secs(120 * 60);
            map.retain(|_, v| v.created().elapsed() < cutoff);
        }
        for (k, v) in pending_inserts {
            map.insert(k, v);
        }
    }
    let bytes = rewritten.as_bytes();
    let header = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/vnd.apple.mpegurl\r\nCache-Control: no-store, no-cache\r\nAccess-Control-Allow-Origin: *\r\nAccess-Control-Allow-Headers: Range, Origin, Content-Type, Accept\r\nAccess-Control-Expose-Headers: Content-Length, Content-Type\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        bytes.len()
    );
    if socket.write_all(header.as_bytes()).await.is_ok() && !head_only {
        let _ = socket.write_all(bytes).await;
    }
    let _ = socket.flush().await;
}

fn is_invalid_upstream_content_type(raw: Option<&str>) -> bool {
    let Some(ct) = raw else {
        return false;
    };
    let base = ct.split(';').next().unwrap_or("").trim().to_ascii_lowercase();
    if base == "text/vtt" {
        return false;
    }
    base.starts_with("text/")
        || base.contains("html")
        || base.contains("json")
        || base.contains("xml")
        || base.starts_with("image/")
}

fn is_ios_incompatible_audio(mime: &str, url: &str) -> bool {
    let m = mime.to_ascii_lowercase();
    let u = url.to_ascii_lowercase();
    m.contains("webm")
        || m.contains("opus")
        || m.contains("ogg")
        || m.contains("vorbis")
        || u.contains(".webm")
        || u.contains("mime=audio%2fwebm")
        || u.contains("mime=audio/webm")
        || u.contains(".ogg")
        || u.contains(".opus")
        || u.contains("itag=251")
        || u.contains("itag=250")
        || u.contains("itag=249")
}

fn is_allowed_audio_mime_for_platform(mime: &str, url: &str) -> bool {
    let m = mime.to_ascii_lowercase();
    if is_invalid_upstream_content_type(Some(&m)) {
        return false;
    }
    #[cfg(target_os = "ios")]
    {
        if is_ios_incompatible_audio(&m, url) {
            return false;
        }
        m.starts_with("audio/mp4")
            || m.starts_with("audio/m4a")
            || m.starts_with("audio/aac")
            || m.starts_with("audio/mpeg")
            || m.starts_with("audio/mp3")
            || m.contains("mpegurl")
    }
    #[cfg(not(target_os = "ios"))]
    {
        let _ = url;
        m.starts_with("audio/") || m.contains("mpegurl")
    }
}

fn looks_like_html_or_json(bytes: &[u8]) -> bool {
    let trimmed = bytes
        .iter()
        .copied()
        .skip_while(|b| b.is_ascii_whitespace())
        .take(32)
        .collect::<Vec<u8>>();
    if trimmed.is_empty() {
        return false;
    }
    let s = String::from_utf8_lossy(&trimmed).to_ascii_lowercase();
    s.starts_with("<!doctype")
        || s.starts_with("<html")
        || s.starts_with("<?xml")
        || s.starts_with("{\"error")
}

fn normalize_audio_content_type(raw: Option<&str>, url: &str) -> String {
    if let Some(ct) = raw {
        let base = ct.split(';').next().unwrap_or("").trim().to_ascii_lowercase();
        if base == "application/vnd.apple.mpegurl"
            || base == "application/x-mpegurl"
            || base == "audio/mpegurl"
            || base == "audio/x-mpegurl"
        {
            return "application/vnd.apple.mpegurl".to_string();
        }
        if base == "text/vtt" {
            return "text/vtt; charset=utf-8".to_string();
        }
        if base == "video/mp2t" || base == "video/iso.segment" {
            return base;
        }
        if base == "application/octet-stream"
            && (url.contains(".ts") || (url.contains("hls") && !url.contains("mime=video") && !url.contains("mime=audio")))
        {
            return "video/mp2t".to_string();
        }
        if base == "video/mp4" || base == "video/m4v" {
            return "video/mp4".to_string();
        }
        if base.starts_with("video/") {
            #[cfg(target_os = "ios")]
            {
                return "video/mp4".to_string();
            }
            #[cfg(not(target_os = "ios"))]
            {
                return base;
            }
        }
        if base == "audio/mp4" || base == "audio/m4a" || base == "audio/aac" || base == "audio/x-m4a" {
            return "audio/mp4".to_string();
        }
        if base == "audio/mpeg" || base == "audio/mp3" {
            return "audio/mpeg".to_string();
        }
        if base.starts_with("audio/") && !base.contains("mpegurl") {
            #[cfg(not(target_os = "ios"))]
            {
                return base;
            }
        }
    }
    let u = url.to_ascii_lowercase();
    if u.contains(".m3u8") {
        "application/vnd.apple.mpegurl".to_string()
    } else if u.contains(".vtt") {
        "text/vtt; charset=utf-8".to_string()
    } else if u.contains(".ts") && !u.contains(".mp4") && !u.contains(".m4a") {
        "video/mp2t".to_string()
    } else if u.contains(".m4s") {
        "video/iso.segment".to_string()
    } else if u.contains("mime=video%2fmp4")
        || u.contains("mime=video/mp4")
        || u.contains("itag=18")
        || u.contains("itag=22")
        || u.contains("itag=134")
        || u.contains("itag=135")
        || u.contains("itag=136")
    {
        "video/mp4".to_string()
    } else if u.contains(".mp3")
        || u.contains("get-mp3")
        || u.contains("mpeg")
        || u.contains("sndcdn.com")
    {
        "audio/mpeg".to_string()
    } else if !cfg!(target_os = "ios") && (u.contains(".webm") || u.contains("mime=audio%2fwebm")) {
        "audio/webm".to_string()
    } else if !cfg!(target_os = "ios") && (u.contains(".ogg") || u.contains(".opus")) {
        "audio/ogg".to_string()
    } else {
        "audio/mp4".to_string()
    }
}

fn parse_requested_byte_range(range_hdr: &str) -> Option<(u64, Option<u64>)> {
    let trimmed = range_hdr.trim();
    let spec = trimmed
        .strip_prefix("bytes=")
        .or_else(|| trimmed.strip_prefix("BYTES="))?;
    let first = spec.split(',').next()?.trim();
    let (s_str, e_str) = first.split_once('-')?;
    let s = s_str.trim().parse::<u64>().ok()?;
    let e = if e_str.trim().is_empty() {
        None
    } else {
        Some(e_str.trim().parse::<u64>().ok()?)
    };
    if let Some(end) = e {
        if end < s {
            return None;
        }
    }
    Some((s, e))
}

fn parse_content_range_start(header_val: &str) -> Option<u64> {
    let trimmed = header_val.trim();
    let rest = trimmed
        .strip_prefix("bytes ")
        .or_else(|| trimmed.strip_prefix("BYTES "))?;
    let (range_part, _) = rest.split_once('/')?;
    let (start_str, _) = range_part.split_once('-')?;
    start_str.trim().parse::<u64>().ok()
}

fn apply_optional_referer(
    req: reqwest::RequestBuilder,
    referer: Option<&str>,
) -> reqwest::RequestBuilder {
    if let Some(r) = referer.map(str::trim).filter(|s| !s.is_empty()) {
        req.header(REFERER, r)
    } else {
        req
    }
}

async fn wait_client_disconnect(rd: &mut tokio::net::tcp::OwnedReadHalf) {
    let mut tmp = [0u8; 64];
    loop {
        match rd.read(&mut tmp).await {
            Ok(0) | Err(_) => return,
            Ok(_) => continue,
        }
    }
}

async fn fetch_and_cache_upstream_head(
    audio_url: &str,
    ua: &str,
    referer: Option<&str>,
    head_cache: &Arc<RwLock<Option<UpstreamHeadCache>>>,
    head_fetch_lock: &Arc<Mutex<()>>,
    full_warm: bool,
) -> Option<UpstreamHeadCache> {
    if let Some(existing) = head_cache.read().await.clone() {
        return Some(existing);
    }
    let _guard = head_fetch_lock.lock().await;
    if let Some(existing) = head_cache.read().await.clone() {
        return Some(existing);
    }
    let range_req = format!("bytes=0-{}", PROXY_HEAD_CACHE_BYTES - 1);
    let resp = tokio::time::timeout(
        Duration::from_secs(5),
        apply_optional_referer(
            stream_client()
                .get(audio_url)
                .header(USER_AGENT, ua)
                .header(ACCEPT_ENCODING, "identity")
                .header(RANGE, &range_req),
            referer,
        )
        .send(),
    )
    .await
    .ok()?
    .ok()?;

    let status = resp.status().as_u16();
    let raw_ct = resp
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .map(ToString::to_string);
    if status >= 400 {
        eprintln!(
            "[PROXY][err] head status={status} ct={}",
            raw_ct.as_deref().unwrap_or("none")
        );
        return None;
    }
    if is_invalid_upstream_content_type(raw_ct.as_deref()) {
        eprintln!(
            "[PROXY][err] head invalid ct={}",
            raw_ct.as_deref().unwrap_or("none")
        );
        return None;
    }
    #[cfg(target_os = "ios")]
    if is_ios_incompatible_audio(raw_ct.as_deref().unwrap_or(""), audio_url) {
        eprintln!(
            "[PROXY][err] head ios_incompatible ct={}",
            raw_ct.as_deref().unwrap_or("none")
        );
        return None;
    }
    let content_type = normalize_audio_content_type(raw_ct.as_deref(), audio_url);
    let total_len = resp
        .headers()
        .get("content-range")
        .and_then(|v| v.to_str().ok())
        .and_then(parse_content_range_total)
        .or_else(|| {
            if status == 200 {
                resp.headers()
                    .get("content-length")
                    .and_then(|v| v.to_str().ok())
                    .and_then(|s| s.trim().parse::<u64>().ok())
            } else {
                None
            }
        });

    let target_prefix_len = total_len
        .map(|t| (t as usize).min(PROXY_HEAD_CACHE_BYTES))
        .unwrap_or(PROXY_HEAD_CACHE_BYTES);
    let mut prefix = Vec::with_capacity(target_prefix_len);
    let mut body_stream = resp.bytes_stream();
    while prefix.len() < target_prefix_len {
        // При фоновом прогреве (`full_warm = true`) спокойно докачиваем все 256 KB для бесшовного gapless;
        // при живом probe iOS (`full_warm = false`) не задерживаем ответ дольше 600мс после первых байт!
        let chunk_timeout = if prefix.is_empty() {
            Duration::from_secs(4)
        } else if full_warm {
            Duration::from_secs(3)
        } else {
            Duration::from_millis(600)
        };
        match tokio::time::timeout(chunk_timeout, body_stream.next()).await {
            Ok(Some(Ok(chunk))) => {
                let need = target_prefix_len - prefix.len();
                let take = need.min(chunk.len());
                prefix.extend_from_slice(&chunk[..take]);
                if prefix.len() >= target_prefix_len {
                    break;
                }
            }
            _ => break,
        }
    }
    // Если апстрим оборвал head-поток совсем пустым или меньше 2 байт — делаем 1 быструю попытку;
    // если хотя бы 2 байта уже получены, сразу отдаём 206 Partial Content без лишней задержки!
    if let Some(t_len) = total_len {
        let want = (t_len as usize).min(PROXY_HEAD_CACHE_BYTES);
        let mut retries = 0u8;
        while prefix.len() < want.min(2) && retries < 1 {
            retries += 1;
            tokio::time::sleep(Duration::from_millis(80)).await;
            let r_hdr = format!("bytes={}-{}", prefix.len(), want - 1);
            let Ok(Ok(r2)) = tokio::time::timeout(
                Duration::from_secs(3),
                apply_optional_referer(
                    stream_client()
                        .get(audio_url)
                        .header(USER_AGENT, ua)
                        .header(ACCEPT_ENCODING, "identity")
                        .header(RANGE, &r_hdr),
                    referer,
                )
                .send(),
            )
            .await
            else {
                continue;
            };
            if r2.status().as_u16() != 206 {
                break;
            }
            let mut s2 = r2.bytes_stream();
            while prefix.len() < want {
                let ct = if prefix.is_empty() {
                    Duration::from_secs(3)
                } else {
                    Duration::from_millis(600)
                };
                match tokio::time::timeout(ct, s2.next()).await {
                    Ok(Some(Ok(chunk))) if !chunk.is_empty() => {
                        let need = want - prefix.len();
                        let take = need.min(chunk.len());
                        prefix.extend_from_slice(&chunk[..take]);
                    }
                    _ => break,
                }
            }
        }
    }
    if prefix.is_empty() || looks_like_html_or_json(&prefix) {
        return None;
    }
    let total_final = total_len.or_else(|| {
        if prefix.len() < PROXY_HEAD_CACHE_BYTES {
            Some(prefix.len() as u64)
        } else {
            None
        }
    });
    let cached = UpstreamHeadCache {
        content_type,
        total_len: total_final,
        prefix,
    };
    *head_cache.write().await = Some(cached.clone());
    Some(cached)
}

/// Проксирует поток с поддержкой `Range` (перемотка), `Accept-Encoding: identity` и CORS.
/// - Кэширует `Content-Length` + первые `64 KB` трека для мгновенного `206 Partial Content`
///   на пробный запрос iOS `Range: bytes=0-1` и старта за 0 мс.
/// - Никогда не отдаёт `application/octet-stream`, HTML, сжатый контент или 4xx/5xx в `<audio>`.
/// - При обрыве апстрима на середине потока автоматически переподключается с точного `Range`,
///   чтобы iOS не выбрасывал `HTML5 код 2` (`MEDIA_ERR_NETWORK`).
async fn stream_upstream_to_socket(
    socket: TcpStream,
    audio_url: &str,
    ua: &str,
    referer: Option<&str>,
    head_cache: &Arc<RwLock<Option<UpstreamHeadCache>>>,
    head_fetch_lock: &Arc<Mutex<()>>,
    range_hdr: Option<String>,
    head_only: bool,
) {
    let (mut sock_rd, mut socket) = socket.into_split();
    let client_closed = wait_client_disconnect(&mut sock_rd);
    tokio::pin!(client_closed);

    let parsed_range = range_hdr.as_deref().and_then(parse_requested_byte_range);

    // 1. Быстрая обработка пробного запроса iOS `Range: bytes=0-1` и любых мелких диапазонов в первых 256 KB
    //    (если head_cache ещё не прогрет — прогреваем только при req_start == 0, а seek в середину идёт напрямую!)
    if let Some((req_start, Some(req_end))) = parsed_range {
        if !head_only && req_end < PROXY_HEAD_CACHE_BYTES as u64 {
            let existing = head_cache.read().await.clone();
            let cached_opt = if existing.is_some() {
                existing
            } else if req_start == 0 {
                tokio::select! {
                    biased;
                    _ = &mut client_closed => return,
                    res = fetch_and_cache_upstream_head(audio_url, ua, referer, head_cache, head_fetch_lock, false) => res,
                }
            } else {
                None
            };
            if let Some(hc) = cached_opt {
                if (req_start as usize) < hc.prefix.len() {
                    let eff_end = (req_end as usize).min(hc.prefix.len() - 1);
                    let slice = &hc.prefix[(req_start as usize)..=eff_end];
                    let total = hc
                        .total_len
                        .unwrap_or(hc.prefix.len() as u64)
                        .max((eff_end as u64) + 1);
                    let header = format!(
                        "HTTP/1.1 206 Partial Content\r\nContent-Type: {}\r\nAccept-Ranges: bytes\r\nCache-Control: no-store, no-cache, must-revalidate\r\nPragma: no-cache\r\nAccess-Control-Allow-Origin: *\r\nAccess-Control-Allow-Headers: Range\r\nAccess-Control-Expose-Headers: Content-Range, Content-Length, Accept-Ranges\r\nContent-Range: bytes {req_start}-{eff_end}/{total}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        hc.content_type,
                        slice.len()
                    );
                    if socket.write_all(header.as_bytes()).await.is_ok() {
                        let _ = socket.write_all(slice).await;
                        let _ = socket.flush().await;
                    }
                    return;
                }
            } else if req_start == 0 {
                // Апстрим вернул 403/404/5xx или HTML — немедленно отдаём 502, чтобы сработал fallback!
                let _ = socket
                    .write_all(b"HTTP/1.1 502 Bad Gateway\r\nAccess-Control-Allow-Origin: *\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                    .await;
                return;
            }
        }
    }

    // 2. Если первые 64 KB уже в кэше и клиент просит начало файла (`bytes=0-` или без Range) —
    //    мгновенно отдаём заголовок + 64 KB из RAM, а хвост стримим через `bytes_stream()` с переподключением!
    if !head_only && matches!(parsed_range, None | Some((0, None))) {
        if let Some(hc) = head_cache.read().await.clone() {
            if let Some(total) = hc.total_len.filter(|&t| t >= hc.prefix.len() as u64) {
                let is_range = parsed_range.is_some();
                let status_line = if is_range {
                    "HTTP/1.1 206 Partial Content"
                } else {
                    "HTTP/1.1 200 OK"
                };
                let mut header = format!(
                    "{status_line}\r\nContent-Type: {}\r\nAccept-Ranges: bytes\r\nCache-Control: no-store, no-cache, must-revalidate\r\nPragma: no-cache\r\nAccess-Control-Allow-Origin: *\r\nAccess-Control-Allow-Headers: Range\r\nAccess-Control-Expose-Headers: Content-Range, Content-Length, Accept-Ranges\r\nContent-Length: {total}\r\n",
                    hc.content_type
                );
                if is_range {
                    header.push_str(&format!(
                        "Content-Range: bytes 0-{}/{total}\r\n",
                        total.saturating_sub(1)
                    ));
                }
                header.push_str("Connection: close\r\n\r\n");
                if socket.write_all(header.as_bytes()).await.is_err()
                    || socket.write_all(&hc.prefix).await.is_err()
                {
                    return;
                }
                let _ = socket.flush().await;

                let mut offset = hc.prefix.len() as u64;
                let mut reconnect_attempts = 0u8;
                while offset < total {
                    let tail_range = format!("bytes={offset}-{}", total - 1);
                    let tail_req = apply_optional_referer(
                        stream_client()
                            .get(audio_url)
                            .header(USER_AGENT, ua)
                            .header(ACCEPT_ENCODING, "identity")
                            .header(RANGE, &tail_range),
                        referer,
                    )
                    .send();
                    let mut resp = tokio::select! {
                        biased;
                        _ = &mut client_closed => return,
                        res = tokio::time::timeout(Duration::from_secs(10), tail_req) => match res {
                            Ok(Ok(r)) => r,
                            _ => {
                                reconnect_attempts += 1;
                                if reconnect_attempts > 2 {
                                    eprintln!(
                                        "[PROXY][err] tail connect failed after retries at {offset}/{total}"
                                    );
                                    return;
                                }
                                tokio::time::sleep(Duration::from_millis(150)).await;
                                continue;
                            }
                        }
                    };
                    if resp.status().as_u16() == 403 {
                        let bounded =
                            format!("bytes={offset}-{}", (offset + 1_048_575).min(total - 1));
                        let b_res = tokio::select! {
                            biased;
                            _ = &mut client_closed => return,
                            res = tokio::time::timeout(
                                Duration::from_secs(10),
                                apply_optional_referer(
                                    stream_client()
                                        .get(audio_url)
                                        .header(USER_AGENT, ua)
                                        .header(ACCEPT_ENCODING, "identity")
                                        .header(RANGE, &bounded),
                                    referer,
                                )
                                .send(),
                            ) => res,
                        };
                        match b_res {
                            Ok(Ok(r2))
                                if r2.status().is_success() || r2.status().as_u16() == 206 =>
                            {
                                resp = r2;
                            }
                            _ => {
                                eprintln!(
                                    "[PROXY][err] tail bounded 403 retry failed at {offset}/{total}"
                                );
                                return;
                            }
                        }
                    }
                    let tail_status = resp.status().as_u16();
                    if tail_status >= 400 {
                        eprintln!("[PROXY][err] tail status={tail_status} at {offset}/{total}");
                        return;
                    }
                    let mut skip_left = if tail_status == 200 {
                        offset
                    } else if let Some(s) = resp
                        .headers()
                        .get("content-range")
                        .and_then(|v| v.to_str().ok())
                        .and_then(parse_content_range_start)
                    {
                        if s > offset {
                            eprintln!("[PROXY][err] tail range gap got={s} expected={offset}");
                            return;
                        }
                        offset - s
                    } else {
                        0
                    };
                    let mut stream = resp.bytes_stream();
                    let mut progressed = false;
                    let mut stream_err = false;
                    loop {
                        let next_item = tokio::select! {
                            biased;
                            _ = &mut client_closed => return,
                            res = tokio::time::timeout(Duration::from_secs(6), stream.next()) => match res {
                                Ok(Some(item)) => item,
                                Ok(None) => break,
                                Err(_) => {
                                    eprintln!("[PROXY][timeout] tail chunk stalled 6s at {offset}/{total}");
                                    stream_err = true;
                                    break;
                                }
                            }
                        };
                        let Ok(chunk) = next_item else {
                            stream_err = true;
                            break;
                        };
                        if chunk.is_empty() {
                            continue;
                        }
                        let slice = if skip_left > 0 {
                            if (chunk.len() as u64) <= skip_left {
                                skip_left -= chunk.len() as u64;
                                continue;
                            }
                            let cut = skip_left as usize;
                            skip_left = 0;
                            &chunk[cut..]
                        } else {
                            &chunk[..]
                        };
                        if slice.is_empty() {
                            continue;
                        }
                        progressed = true;
                        reconnect_attempts = 0;
                        let rem = (total - offset) as usize;
                        let take = rem.min(slice.len());
                        if socket.write_all(&slice[..take]).await.is_err() {
                            return;
                        }
                        offset += take as u64;
                        if offset >= total {
                            break;
                        }
                    }
                    if offset >= total {
                        break;
                    }
                    if stream_err || !progressed {
                        reconnect_attempts += 1;
                        if reconnect_attempts > 2 {
                            eprintln!(
                                "[PROXY][err] tail stream dropped at {offset}/{total} after retries"
                            );
                            break;
                        }
                        eprintln!(
                            "[PROXY][reconnect] tail retry={reconnect_attempts}/2 bytes={offset}-{}",
                            total - 1
                        );
                        tokio::time::sleep(Duration::from_millis(150)).await;
                    }
                }
                let _ = socket.flush().await;
                return;
            }
        }
    }

    let send_once = |range_opt: Option<String>| async move {
        let mut req = if head_only {
            stream_client()
                .head(audio_url)
                .header(USER_AGENT, ua)
                .header(ACCEPT_ENCODING, "identity")
        } else {
            stream_client()
                .get(audio_url)
                .header(USER_AGENT, ua)
                .header(ACCEPT_ENCODING, "identity")
        };
        req = apply_optional_referer(req, referer);
        if let Some(ref r) = range_opt {
            req = req.header(RANGE, r);
        }
        tokio::time::timeout(Duration::from_secs(12), req.send()).await
    };

    let mut resp = match send_once(range_hdr.clone()).await {
        Ok(Ok(r)) => r,
        _ => {
            tokio::time::sleep(Duration::from_millis(120)).await;
            match send_once(range_hdr.clone()).await {
                Ok(Ok(r2)) => r2,
                _ => {
                    eprintln!("[PROXY][err] upstream connect failed");
                    let _ = socket
                        .write_all(b"HTTP/1.1 502 Bad Gateway\r\nAccess-Control-Allow-Origin: *\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                        .await;
                    return;
                }
            }
        }
    };

    if resp.status().is_server_error() {
        tokio::time::sleep(Duration::from_millis(120)).await;
        if let Ok(Ok(r2)) = send_once(range_hdr.clone()).await {
            resp = r2;
        }
    }

    if resp.status().as_u16() == 403 && !head_only {
        let start_byte: u64 = parsed_range.map(|(s, _)| s).unwrap_or(0);
        let bounded = format!("bytes={start_byte}-{}", start_byte + 1_048_575);
        if let Ok(Ok(r2)) = send_once(Some(bounded)).await {
            if r2.status().is_success() || r2.status().as_u16() == 206 {
                resp = r2;
            } else if start_byte == 0 {
                if let Ok(Ok(r3)) = send_once(None).await {
                    resp = r3;
                }
            }
        }
    }

    if resp.status().as_u16() == 416 {
        let is_zero = parsed_range.map(|(s, _)| s == 0).unwrap_or(false);
        if is_zero {
            if let Ok(Ok(r2)) = send_once(None).await {
                resp = r2;
            }
        } else {
            let cr = resp
                .headers()
                .get("content-range")
                .and_then(|v| v.to_str().ok())
                .unwrap_or("bytes */*");
            let resp_416 = format!(
                "HTTP/1.1 416 Range Not Satisfiable\r\nContent-Range: {cr}\r\nAccess-Control-Allow-Origin: *\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            );
            let _ = socket.write_all(resp_416.as_bytes()).await;
            return;
        }
    }

    let status_code = resp.status().as_u16();
    let raw_ct = resp
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .map(ToString::to_string);
    if status_code >= 400
        || is_invalid_upstream_content_type(raw_ct.as_deref())
        || (cfg!(target_os = "ios")
            && is_ios_incompatible_audio(raw_ct.as_deref().unwrap_or(""), audio_url))
    {
        eprintln!(
            "[PROXY][err] status={status_code} ct={}",
            raw_ct.as_deref().unwrap_or("none")
        );
        let _ = socket
            .write_all(b"HTTP/1.1 502 Bad Gateway\r\nAccess-Control-Allow-Origin: *\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
            .await;
        return;
    }

    let content_type = normalize_audio_content_type(raw_ct.as_deref(), audio_url);
    let upstream_cl: Option<u64> = resp
        .headers()
        .get("content-length")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.trim().parse::<u64>().ok());
    let upstream_cr: Option<String> = resp
        .headers()
        .get("content-range")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.trim().to_string());

    // Строгая обработка Range-запросов (iOS probe `bytes=0-1` И перемотка `bytes=S-E` / `bytes=S-`),
    // даже если апстрим CDN проигнорировал Range и вернул 200 OK со всем файлом!
    if status_code == 200 {
        if let Some((req_start, req_end_opt)) = parsed_range {
            let max_skip: u64 = 64 * 1024 * 1024;
            if req_start > 0 && req_start <= max_skip {
                if head_only {
                    let Some(total) = upstream_cl else {
                        let _ = socket
                            .write_all(b"HTTP/1.1 200 OK\r\nAccept-Ranges: bytes\r\nAccess-Control-Allow-Origin: *\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                            .await;
                        return;
                    };
                    if req_start >= total {
                        let resp_416 = format!(
                            "HTTP/1.1 416 Range Not Satisfiable\r\nContent-Range: bytes */{total}\r\nAccess-Control-Allow-Origin: *\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                        );
                        let _ = socket.write_all(resp_416.as_bytes()).await;
                        return;
                    }
                    let eff_end = req_end_opt.unwrap_or(total - 1).min(total - 1);
                    let eff_len = eff_end - req_start + 1;
                    let header = format!(
                        "HTTP/1.1 206 Partial Content\r\nContent-Type: {content_type}\r\nAccept-Ranges: bytes\r\nCache-Control: no-store, no-cache, must-revalidate\r\nPragma: no-cache\r\nAccess-Control-Allow-Origin: *\r\nAccess-Control-Allow-Headers: Range\r\nAccess-Control-Expose-Headers: Content-Range, Content-Length, Accept-Ranges\r\nContent-Range: bytes {req_start}-{eff_end}/{total}\r\nContent-Length: {eff_len}\r\nConnection: close\r\n\r\n"
                    );
                    let _ = socket.write_all(header.as_bytes()).await;
                    return;
                }

                // Пропускаем первые `req_start` байт потока от 200 OK апстрима,
                // чтобы перемотка на iOS/Desktop не сбрасывалась на 0:00!
                let mut skipped: u64 = 0;
                let mut leftover: Vec<u8> = Vec::new();
                while skipped < req_start {
                    let c_res = tokio::select! {
                        biased;
                        _ = &mut client_closed => return,
                        res = tokio::time::timeout(Duration::from_secs(6), resp.chunk()) => res,
                    };
                    match c_res {
                        Ok(Ok(Some(chunk))) => {
                            let need_skip = (req_start - skipped) as usize;
                            if chunk.len() <= need_skip {
                                skipped += chunk.len() as u64;
                            } else {
                                leftover.extend_from_slice(&chunk[need_skip..]);
                                skipped = req_start;
                            }
                        }
                        _ => break,
                    }
                }
                if skipped < req_start {
                    let resp_416 = format!(
                        "HTTP/1.1 416 Range Not Satisfiable\r\nContent-Range: bytes */{skipped}\r\nAccess-Control-Allow-Origin: *\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                    );
                    let _ = socket.write_all(resp_416.as_bytes()).await;
                    return;
                }

                let total_opt = upstream_cl.filter(|&t| t > req_start);
                let eff_end_opt = match (req_end_opt, total_opt) {
                    (Some(re), Some(t)) => Some(re.min(t - 1)),
                    (Some(re), None) => Some(re),
                    (None, Some(t)) => Some(t - 1),
                    (None, None) => None,
                };
                let max_bytes_opt = eff_end_opt.map(|e| e.saturating_sub(req_start).saturating_add(1));

                let mut header = format!(
                    "HTTP/1.1 206 Partial Content\r\nContent-Type: {content_type}\r\nAccept-Ranges: bytes\r\nCache-Control: no-store, no-cache, must-revalidate\r\nPragma: no-cache\r\nAccess-Control-Allow-Origin: *\r\nAccess-Control-Allow-Headers: Range\r\nAccess-Control-Expose-Headers: Content-Range, Content-Length, Accept-Ranges\r\n"
                );
                if let (Some(e), Some(total)) = (eff_end_opt, total_opt) {
                    header.push_str(&format!("Content-Range: bytes {req_start}-{e}/{total}\r\n"));
                    header.push_str(&format!("Content-Length: {}\r\n", e - req_start + 1));
                } else if let Some(e) = eff_end_opt {
                    header.push_str(&format!("Content-Range: bytes {req_start}-{e}/*\r\n"));
                    header.push_str(&format!("Content-Length: {}\r\n", e - req_start + 1));
                } else if let Some(total) = total_opt {
                    header.push_str(&format!(
                        "Content-Range: bytes {req_start}-{}/{total}\r\n",
                        total - 1
                    ));
                    header.push_str(&format!("Content-Length: {}\r\n", total - req_start));
                }
                header.push_str("Connection: close\r\n\r\n");

                if socket.write_all(header.as_bytes()).await.is_err() {
                    return;
                }

                let mut sent: u64 = 0;
                if !leftover.is_empty() {
                    let take = max_bytes_opt
                        .map(|m| (m as usize).min(leftover.len()))
                        .unwrap_or(leftover.len());
                    if socket.write_all(&leftover[..take]).await.is_err() {
                        return;
                    }
                    sent += take as u64;
                }
                while max_bytes_opt.map(|m| sent < m).unwrap_or(true) {
                    let c_res = tokio::select! {
                        biased;
                        _ = &mut client_closed => return,
                        res = tokio::time::timeout(Duration::from_secs(6), resp.chunk()) => res,
                    };
                    match c_res {
                        Ok(Ok(Some(chunk))) => {
                            let take = max_bytes_opt
                                .map(|m| ((m - sent) as usize).min(chunk.len()))
                                .unwrap_or(chunk.len());
                            if socket.write_all(&chunk[..take]).await.is_err() {
                                break;
                            }
                            sent += take as u64;
                        }
                        _ => break,
                    }
                }
                let _ = socket.flush().await;
                return;
            }
        }
        if let Some((req_start, Some(req_end))) = parsed_range {
            let need = req_end.saturating_sub(req_start).saturating_add(1);
            if req_start == 0 && need <= 2 * 1024 * 1024 {
                if head_only {
                    let total = upstream_cl.unwrap_or(req_end + 1).max(req_end + 1);
                    let eff_end = req_end.min(total - 1);
                    let eff_len = eff_end - req_start + 1;
                    let header = format!(
                        "HTTP/1.1 206 Partial Content\r\nContent-Type: {content_type}\r\nAccept-Ranges: bytes\r\nCache-Control: no-store, no-cache, must-revalidate\r\nPragma: no-cache\r\nAccess-Control-Allow-Origin: *\r\nAccess-Control-Allow-Headers: Range\r\nAccess-Control-Expose-Headers: Content-Range, Content-Length, Accept-Ranges\r\nContent-Range: bytes {req_start}-{eff_end}/{total}\r\nContent-Length: {eff_len}\r\nConnection: close\r\n\r\n"
                    );
                    let _ = socket.write_all(header.as_bytes()).await;
                    return;
                }
                let mut slice = Vec::with_capacity(need.min(65536) as usize);
                while (slice.len() as u64) < need {
                    let c_res = tokio::select! {
                        biased;
                        _ = &mut client_closed => return,
                        res = tokio::time::timeout(Duration::from_secs(6), resp.chunk()) => res,
                    };
                    match c_res {
                        Ok(Ok(Some(chunk))) => {
                            let rem = (need as usize).saturating_sub(slice.len());
                            let take = rem.min(chunk.len());
                            slice.extend_from_slice(&chunk[..take]);
                            if slice.len() as u64 >= need {
                                break;
                            }
                        }
                        _ => break,
                    }
                }
                if slice.is_empty() {
                    let _ = socket
                        .write_all(b"HTTP/1.1 416 Range Not Satisfiable\r\nContent-Range: bytes */0\r\nAccess-Control-Allow-Origin: *\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                        .await;
                    return;
                }
                let actual_len = slice.len() as u64;
                let actual_end = req_start + actual_len - 1;
                let total_str = upstream_cl
                    .map(|t| t.max(actual_end + 1).to_string())
                    .unwrap_or_else(|| "*".to_string());
                let header = format!(
                    "HTTP/1.1 206 Partial Content\r\nContent-Type: {content_type}\r\nAccept-Ranges: bytes\r\nCache-Control: no-store, no-cache, must-revalidate\r\nPragma: no-cache\r\nAccess-Control-Allow-Origin: *\r\nAccess-Control-Allow-Headers: Range\r\nAccess-Control-Expose-Headers: Content-Range, Content-Length, Accept-Ranges\r\nContent-Range: bytes {req_start}-{actual_end}/{total_str}\r\nContent-Length: {actual_len}\r\nConnection: close\r\n\r\n"
                );
                if socket.write_all(header.as_bytes()).await.is_ok() {
                    let _ = socket.write_all(&slice).await;
                    let _ = socket.flush().await;
                }
                return;
            }
        }
    }

    let total_known = upstream_cr
        .as_deref()
        .and_then(parse_content_range_total)
        .or_else(|| if status_code == 200 { upstream_cl } else { None });
    let start_offset: u64 = upstream_cr
        .as_deref()
        .and_then(parse_content_range_start)
        .or_else(|| parsed_range.map(|(s, _)| s))
        .unwrap_or(0);

    // Если клиент запросил ограниченный диапазон `bytes=start-end` и апстрим вернул 206,
    // гарантируем точные `(eff_end - start + 1)` байт, Content-Range и Content-Length.
    let (expected_total_bytes, range_end_limit, out_cr_override) =
        if status_code == 206 {
            if let Some((req_s, Some(req_e))) = parsed_range {
                if req_s == start_offset {
                    let eff_end = total_known
                        .map(|t| req_e.min(t.saturating_sub(1)))
                        .unwrap_or(req_e);
                    let exact_len = eff_end.saturating_sub(req_s).saturating_add(1);
                    let tot_str = total_known
                        .map(|t| t.to_string())
                        .unwrap_or_else(|| "*".to_string());
                    (
                        Some(exact_len),
                        Some(eff_end),
                        Some(format!("bytes {req_s}-{eff_end}/{tot_str}")),
                    )
                } else {
                    let end_lim = upstream_cl.map(|cl| start_offset.saturating_add(cl).saturating_sub(1));
                    (upstream_cl, end_lim, upstream_cr.clone())
                }
            } else {
                let end_lim = upstream_cl.map(|cl| start_offset.saturating_add(cl).saturating_sub(1));
                (upstream_cl, end_lim, upstream_cr.clone())
            }
        } else {
            let end_lim = upstream_cl.map(|cl| start_offset.saturating_add(cl).saturating_sub(1));
            (upstream_cl, end_lim, upstream_cr.clone())
        };

    // Если клиент запросил `Range: bytes=0-` и апстрим вернул 200 OK с известным Content-Length,
    // отдаём iOS-совместимый `206 Partial Content` с полным `Content-Range: bytes 0-(N-1)/N`.
    let synth_206_open = status_code == 200
        && matches!(parsed_range, Some((0, None)))
        && upstream_cl.map(|t| t > 0).unwrap_or(false);

    let status_line = if status_code == 206 || synth_206_open {
        "HTTP/1.1 206 Partial Content"
    } else {
        "HTTP/1.1 200 OK"
    };
    let mut header = format!(
        "{status_line}\r\nContent-Type: {content_type}\r\nAccept-Ranges: bytes\r\nCache-Control: no-store, no-cache, must-revalidate\r\nPragma: no-cache\r\nAccess-Control-Allow-Origin: *\r\nAccess-Control-Allow-Headers: Range\r\nAccess-Control-Expose-Headers: Content-Range, Content-Length, Accept-Ranges\r\n"
    );
    if let Some(cl) = expected_total_bytes {
        header.push_str(&format!("Content-Length: {cl}\r\n"));
    }
    if let Some(ref cr) = out_cr_override {
        header.push_str(&format!("Content-Range: {cr}\r\n"));
    } else if synth_206_open {
        if let Some(total) = upstream_cl {
            header.push_str(&format!(
                "Content-Range: bytes 0-{}/{}\r\n",
                total.saturating_sub(1),
                total
            ));
        }
    } else if status_code == 206 {
        if let Some((s, Some(e))) = parsed_range {
            header.push_str(&format!("Content-Range: bytes {s}-{e}/*\r\n"));
        }
    }
    header.push_str("Connection: close\r\n\r\n");

    if head_only {
        let _ = socket.write_all(header.as_bytes()).await;
        return;
    }

    // Потоковая отдача через `bytes_stream()` сразу без накопления буфера + попутное заполнение 64 KB head-кэша!
    // Проверяем первый чанк на HTML/JSON-ошибку до отправки HTTP-заголовков клиенту.
    let mut body_stream = resp.bytes_stream();
    let first_item = tokio::select! {
        biased;
        _ = &mut client_closed => return,
        res = tokio::time::timeout(Duration::from_secs(6), body_stream.next()) => res,
    };
    let Ok(Some(Ok(first_chunk))) = first_item else {
        eprintln!("[PROXY][err] empty/failed/timeout first chunk");
        let _ = socket
            .write_all(b"HTTP/1.1 502 Bad Gateway\r\nAccess-Control-Allow-Origin: *\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
            .await;
        return;
    };
    if looks_like_html_or_json(&first_chunk) {
        eprintln!("[PROXY][err] upstream body looks like HTML/JSON");
        let _ = socket
            .write_all(b"HTTP/1.1 502 Bad Gateway\r\nAccess-Control-Allow-Origin: *\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
            .await;
        return;
    }
    let first_take = expected_total_bytes
        .map(|tot| (tot as usize).min(first_chunk.len()))
        .unwrap_or(first_chunk.len());
    if socket.write_all(header.as_bytes()).await.is_err()
        || socket.write_all(&first_chunk[..first_take]).await.is_err()
    {
        return;
    }
    let _ = socket.flush().await;
    let mut sent_bytes: u64 = first_take as u64;

    let should_record_head =
        matches!(parsed_range, None | Some((0, _))) && head_cache.read().await.is_none();
    let mut recorded_prefix: Vec<u8> = if should_record_head {
        let mut v = Vec::with_capacity(PROXY_HEAD_CACHE_BYTES);
        let take = PROXY_HEAD_CACHE_BYTES.min(first_take);
        v.extend_from_slice(&first_chunk[..take]);
        v
    } else {
        Vec::new()
    };

    while expected_total_bytes.map(|tot| sent_bytes < tot).unwrap_or(true) {
        let next_res = tokio::select! {
            biased;
            _ = &mut client_closed => return,
            res = tokio::time::timeout(Duration::from_secs(6), body_stream.next()) => res,
        };
        let Ok(Some(item)) = next_res else {
            break;
        };
        let Ok(chunk) = item else {
            break;
        };
        if chunk.is_empty() {
            continue;
        }
        let take = expected_total_bytes
            .map(|tot| ((tot - sent_bytes) as usize).min(chunk.len()))
            .unwrap_or(chunk.len());
        if take == 0 {
            break;
        }
        let slice = &chunk[..take];
        if should_record_head && recorded_prefix.len() < PROXY_HEAD_CACHE_BYTES {
            let need = PROXY_HEAD_CACHE_BYTES - recorded_prefix.len();
            let rec_take = need.min(slice.len());
            recorded_prefix.extend_from_slice(&slice[..rec_take]);
            if recorded_prefix.len() >= PROXY_HEAD_CACHE_BYTES {
                *head_cache.write().await = Some(UpstreamHeadCache {
                    content_type: content_type.clone(),
                    total_len: total_known,
                    prefix: std::mem::take(&mut recorded_prefix),
                });
            }
        }
        if socket.write_all(slice).await.is_err() {
            return;
        }
        sent_bytes += take as u64;
    }

    // Если апстрим оборвал соединение раньше обещанного `Content-Length`, переподключаемся
    // с точного байтового смещения `Range: bytes={cur_offset}-{end}` (до 3 попыток) вместо молчаливого обрыва сокета!
    if let Some(tot) = expected_total_bytes {
        let mut reconnect_attempts = 0u8;
        while sent_bytes < tot && reconnect_attempts < 3 {
            reconnect_attempts += 1;
            let cur_offset = start_offset.saturating_add(sent_bytes);
            let reconnect_range = if let Some(end_lim) = range_end_limit {
                format!("bytes={cur_offset}-{end_lim}")
            } else {
                format!("bytes={cur_offset}-")
            };
            eprintln!(
                "[PROXY][reconnect] mid-stream retry={reconnect_attempts}/3 range={reconnect_range} ({sent_bytes}/{tot})"
            );
            tokio::time::sleep(Duration::from_millis(150)).await;
            let Ok(Ok(r2)) = tokio::time::timeout(
                Duration::from_secs(12),
                apply_optional_referer(
                    stream_client()
                        .get(audio_url)
                        .header(USER_AGENT, ua)
                        .header(ACCEPT_ENCODING, "identity")
                        .header(RANGE, &reconnect_range),
                    referer,
                )
                .send(),
            )
            .await
            else {
                continue;
            };
            let st2 = r2.status().as_u16();
            if st2 != 206 && st2 != 200 {
                eprintln!("[PROXY][reconnect] upstream returned HTTP {st2}");
                continue;
            }
            let mut skip_left = if st2 == 200 {
                cur_offset
            } else if let Some(s) = r2
                .headers()
                .get("content-range")
                .and_then(|v| v.to_str().ok())
                .and_then(parse_content_range_start)
            {
                if s > cur_offset {
                    eprintln!("[PROXY][reconnect] range gap got={s} expected={cur_offset}");
                    break;
                }
                cur_offset - s
            } else {
                0
            };
            let mut s2 = r2.bytes_stream();
            while sent_bytes < tot {
                let next_res = tokio::select! {
                    biased;
                    _ = &mut client_closed => return,
                    res = tokio::time::timeout(Duration::from_secs(6), s2.next()) => res,
                };
                let Ok(Some(item)) = next_res else {
                    break;
                };
                let Ok(chunk) = item else {
                    break;
                };
                if chunk.is_empty() {
                    continue;
                }
                let avail = if skip_left > 0 {
                    if (chunk.len() as u64) <= skip_left {
                        skip_left -= chunk.len() as u64;
                        continue;
                    }
                    let cut = skip_left as usize;
                    skip_left = 0;
                    &chunk[cut..]
                } else {
                    &chunk[..]
                };
                if avail.is_empty() {
                    continue;
                }
                let take = ((tot - sent_bytes) as usize).min(avail.len());
                if take == 0 {
                    break;
                }
                let slice = &avail[..take];
                if should_record_head && recorded_prefix.len() < PROXY_HEAD_CACHE_BYTES {
                    let need = PROXY_HEAD_CACHE_BYTES - recorded_prefix.len();
                    let rec_take = need.min(slice.len());
                    recorded_prefix.extend_from_slice(&slice[..rec_take]);
                }
                if socket.write_all(slice).await.is_err() {
                    return;
                }
                sent_bytes += take as u64;
                reconnect_attempts = 0;
            }
        }
    }

    if should_record_head && !recorded_prefix.is_empty() && head_cache.read().await.is_none() {
        *head_cache.write().await = Some(UpstreamHeadCache {
            content_type,
            total_len: total_known.or(Some(recorded_prefix.len() as u64)),
            prefix: recorded_prefix,
        });
    }
    let _ = socket.flush().await;
}

/// Pre-flight проверка медиа-URL перед отдачей в `<audio>` (таймаут 2.5с, `Accept-Encoding: identity`):
/// - Проверяет HTTP `200` или `206` и реальный `Content-Type` (`audio/mp4`, `audio/mpeg`, `audio/aac`,
///   `application/vnd.apple.mpegurl` для HLS).
/// - Отбрасывает `403`/`404`/`5xx`, `text/html`, `application/json`, `audio/webm`, `audio/ogg`, `audio/opus`
///   и возвращает короткую диагностику причины (например `"403"`, `"200 text/html"`, `"200 audio/webm"`).
async fn preflight_media_url(url: &str, ua: &str, allow_video: bool) -> Result<String, String> {
    let lower_u = url.to_ascii_lowercase();
    if !allow_video && is_ios_incompatible_audio("", &lower_u) {
        return Err("webm/opus".to_string());
    }
    let is_hls_url = lower_u.contains(".m3u8");
    let mut req = stream_client()
        .get(url)
        .header(USER_AGENT, ua)
        .header(ACCEPT_ENCODING, "identity");
    if !is_hls_url {
        req = req.header(RANGE, "bytes=0-1");
    }

    let resp = match tokio::time::timeout(Duration::from_millis(2500), req.send()).await {
        Ok(Ok(r)) => r,
        Ok(Err(_)) => return Err("net".to_string()),
        Err(_) => return Err("timeout".to_string()),
    };

    let status = resp.status().as_u16();
    let raw_ct = resp
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .map(ToString::to_string);
    let base_ct = raw_ct
        .as_deref()
        .and_then(|s| s.split(';').next())
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();

    if status != 200 && status != 206 {
        return Err(status.to_string());
    }

    if is_invalid_upstream_content_type(raw_ct.as_deref()) {
        return Err(format!("{status} {}", if base_ct.is_empty() { "invalid" } else { &base_ct }));
    }

    if !allow_video && is_ios_incompatible_audio(&base_ct, &lower_u) {
        return Err(format!(
            "{status} {}",
            if base_ct.is_empty() { "webm" } else { &base_ct }
        ));
    }

    let is_hls = is_hls_url
        || base_ct == "application/vnd.apple.mpegurl"
        || base_ct == "application/x-mpegurl"
        || base_ct == "audio/mpegurl"
        || base_ct == "audio/x-mpegurl";

    if is_hls {
        let bytes = match tokio::time::timeout(Duration::from_secs(2), resp.bytes()).await {
            Ok(Ok(b)) => b,
            _ => return Err("hls_read".to_string()),
        };
        let txt = String::from_utf8_lossy(&bytes);
        if txt.contains("#EXT-X-KEY") {
            return Err("drm".to_string());
        }
        if !txt.contains("#EXTM3U") {
            return Err(format!("{status} text/html"));
        }
        return Ok("application/vnd.apple.mpegurl".to_string());
    }

    let is_known_audio_ct = matches!(
        base_ct.as_str(),
        "audio/mp4"
            | "audio/m4a"
            | "audio/x-m4a"
            | "audio/aac"
            | "audio/mpeg"
            | "audio/mp3"
            | "audio/mp4a-latm"
    );
    let is_known_video_ct = allow_video && base_ct.starts_with("video/");
    let is_octet_audio = (base_ct.is_empty()
        || base_ct == "application/octet-stream"
        || base_ct == "binary/octet-stream")
        && (lower_u.contains(".mp3")
            || lower_u.contains(".m4a")
            || lower_u.contains(".mp4")
            || lower_u.contains("saavncdn.com")
            || lower_u.contains("sndcdn.com")
            || lower_u.contains("yandex.net")
            || lower_u.contains("googlevideo.com"));

    if !is_known_audio_ct && !is_known_video_ct && !is_octet_audio {
        return Err(format!(
            "{status} {}",
            if base_ct.is_empty() { "unknown" } else { &base_ct }
        ));
    }

    let mut body_stream = resp.bytes_stream();
    let first_chunk = match tokio::time::timeout(Duration::from_millis(1500), body_stream.next()).await
    {
        Ok(Some(Ok(c))) if !c.is_empty() => c,
        Ok(Some(Ok(_))) | Ok(None) => return Err(format!("{status} empty")),
        Ok(Some(Err(_))) => return Err("read_err".to_string()),
        Err(_) => return Err("timeout".to_string()),
    };
    if looks_like_html_or_json(&first_chunk) {
        return Err(format!("{status} text/html"));
    }

    Ok(normalize_audio_content_type(raw_ct.as_deref(), url))
}

/// Строгая pre-flight проверка аудио-URL перед отдачей в `<audio>` (2.5с, `Range: bytes=0-1`, `Accept-Encoding: identity`).
pub(crate) async fn preflight_audio_url(url: &str, ua: &str) -> Result<String, String> {
    preflight_media_url(url, ua, false).await
}

/// Быстрая валидация прямой ссылки: обёртка над `preflight_audio_url`.
pub(crate) async fn validate_stream_url(url: &str, ua: &str) -> bool {
    preflight_audio_url(url, ua).await.is_ok()
}

/// Полная валидация аудиопотока с возвратом причины ошибки: для `googlevideo.com` дополнительно
/// проверяет смещение 1.5 МБ (и резервно 512 КБ) с `Accept-Encoding: identity`.
async fn validate_full_stream_url_diag(url: &str, ua: &str) -> Result<String, String> {
    let ct = preflight_audio_url(url, ua).await?;
    if url.contains("googlevideo.com") {
        let req2 = stream_client()
            .get(url)
            .header(USER_AGENT, ua)
            .header(ACCEPT_ENCODING, "identity")
            .header(RANGE, "bytes=1500000-1500001")
            .send();
        let (ok_mid, st2) = match tokio::time::timeout(Duration::from_secs(2), req2).await {
            Ok(Ok(resp)) => {
                let code = resp.status().as_u16();
                (code == 200 || code == 206 || code == 416, code.to_string())
            }
            Ok(Err(_)) => (false, "net".to_string()),
            Err(_) => (false, "timeout".to_string()),
        };
        if ok_mid {
            return Ok(ct);
        }
        let req3 = stream_client()
            .get(url)
            .header(USER_AGENT, ua)
            .header(ACCEPT_ENCODING, "identity")
            .header(RANGE, "bytes=524288-524289")
            .send();
        return match tokio::time::timeout(Duration::from_secs(2), req3).await {
            Ok(Ok(resp)) => {
                let code = resp.status().as_u16();
                if code == 200 || code == 206 || code == 416 {
                    Ok(ct)
                } else {
                    Err(code.to_string())
                }
            }
            Ok(Err(_)) => Err(st2),
            Err(_) => Err("timeout".to_string()),
        };
    }
    Ok(ct)
}

#[allow(dead_code)]
async fn validate_full_stream_url(url: &str, ua: &str) -> bool {
    validate_full_stream_url_diag(url, ua).await.is_ok()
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

/// Агрессивная очистка названия для fallback-поиска (второй проход):
/// убирает ВСЕ скобки `(...)`, `[...]`, `{...}` и хвосты `feat.` / `ft.` / `featuring` / `prod.`
/// Например: `"Ирландец (Freestyle)"` -> `"Ирландец"`.
pub(crate) fn strip_query_noise(raw: &str) -> String {
    let mut no_brackets = String::with_capacity(raw.len());
    let mut p = 0i32;
    let mut b = 0i32;
    let mut c = 0i32;
    for ch in raw.chars() {
        match ch {
            '(' => {
                p += 1;
                no_brackets.push(' ');
            }
            ')' => {
                if p > 0 {
                    p -= 1;
                }
                no_brackets.push(' ');
            }
            '[' => {
                b += 1;
                no_brackets.push(' ');
            }
            ']' => {
                if b > 0 {
                    b -= 1;
                }
                no_brackets.push(' ');
            }
            '{' => {
                c += 1;
                no_brackets.push(' ');
            }
            '}' => {
                if c > 0 {
                    c -= 1;
                }
                no_brackets.push(' ');
            }
            _ if p == 0 && b == 0 && c == 0 => no_brackets.push(ch),
            _ => {}
        }
    }

    static RE_CREDITS: OnceLock<Regex> = OnceLock::new();
    let re_credits = RE_CREDITS.get_or_init(|| {
        Regex::new(r"(?i)(?:^|\s)(?:feat\.?|ft\.?|featuring|prod\.?(?:\s+by)?)\b.*$").unwrap()
    });
    let stripped = re_credits.replace_all(&no_brackets, " ");
    let cleaned = stripped
        .trim()
        .trim_end_matches(|ch: char| matches!(ch, '-' | '—' | '–' | '/' | ',' | ':'))
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if cleaned.is_empty() {
        crate::lyrics::clean_track_title(raw)
    } else {
        cleaned
    }
}

/// Строит `(primary_query, fallback_query)` для поиска трека:
/// - `primary_query`: `"{artist} {clean_title}"` (или `"{first_artist} {clean_title}"` если артист один)
/// - `fallback_query`: `Some("{first_artist} {stripped_title}")` — строго первый артист (если через `,`/`&`/`×`)
///   и очищенное название без скобок `(...)`, `[...]`, `feat.`, `ft.`, `prod.`.
fn build_search_queries(artist: &str, title: &str) -> (String, Option<String>) {
    let first_artist = crate::artist::primary_artist_name(artist);
    let clean_title = crate::lyrics::clean_track_title(title);
    let stripped_title = strip_query_noise(title);
    let has_multi_artist = artist.contains(',') || artist.contains('&') || artist.contains('×');
    let primary_artist_part = if has_multi_artist {
        artist.replace(',', " ")
    } else {
        first_artist.clone()
    };
    let primary_q = format!("{primary_artist_part} {clean_title}")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let fallback_q = format!("{first_artist} {stripped_title}")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if !fallback_q.is_empty() && normalize_text(&fallback_q) != normalize_text(&primary_q) {
        (primary_q, Some(fallback_q))
    } else {
        (primary_q, None)
    }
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

pub(crate) fn translit_ru_to_lat_pub(s: &str) -> String {
    translit_ru_to_lat(s)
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
    let stripped_target_title = strip_query_noise(track_title);
    let title_tokens = extract_tokens(&clean_target_title);
    let core_title_tokens = extract_tokens(&stripped_target_title);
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

    // 1. Проверка ключевых слов названия (полное + очищенное ядро без скобок/feat./prod.)
    let mut title_matched = 0usize;
    for tok in &title_tokens {
        if contains_token_or_translit(&cand_title_norm, &cand_title_lat, tok) {
            title_matched += 1;
        }
    }
    let core_matched = if !core_title_tokens.is_empty() && core_title_tokens.len() < title_tokens.len() {
        core_title_tokens
            .iter()
            .filter(|tok| contains_token_or_translit(&cand_title_norm, &cand_title_lat, tok))
            .count()
    } else {
        0
    };
    let core_full_match =
        !core_title_tokens.is_empty() && core_title_tokens.len() < title_tokens.len() && core_matched == core_title_tokens.len();

    if !title_tokens.is_empty() {
        if title_matched == 0 && !core_full_match {
            return Err("no_title_match");
        }
        if title_matched == title_tokens.len() {
            score += 140;
            if normalize_text(&cand.title) == normalize_text(&clean_target_title) {
                score += 40;
            }
        } else if core_full_match {
            score += 125;
            if normalize_text(&cand.title) == normalize_text(&stripped_target_title) {
                score += 20;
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

async fn fetch_jiosaavn_endpoint_status(
    endpoint: &str,
    query: &str,
) -> Result<Vec<MatchCandidate>, String> {
    let url = format!("{endpoint}?query={}&limit=8", urlencoding::encode(query));
    let resp = match tokio::time::timeout(Duration::from_secs(3), http_client().get(&url).send()).await
    {
        Ok(Ok(r)) => r,
        Ok(Err(_)) => return Err("net".to_string()),
        Err(_) => return Err("timeout".to_string()),
    };
    if !resp.status().is_success() {
        return Err(resp.status().as_u16().to_string());
    }
    let Ok(json) = resp.json::<serde_json::Value>().await else {
        return Err("json".to_string());
    };
    Ok(parse_jiosaavn_results(&json))
}

async fn fetch_jiosaavn_endpoint(endpoint: &str, query: &str) -> Vec<MatchCandidate> {
    fetch_jiosaavn_endpoint_status(endpoint, query)
        .await
        .unwrap_or_default()
}

async fn query_jiosaavn_once(
    query: &str,
    artist: &str,
    title: &str,
    expected_duration_sec: u64,
) -> Result<Vec<(MatchCandidate, i32)>, String> {
    let mut set = JoinSet::new();
    for &ep in JIOSAAVN_ENDPOINTS {
        let qs = query.to_string();
        set.spawn(async move { fetch_jiosaavn_endpoint_status(ep, &qs).await });
    }

    let mut had_ok_response = false;
    let mut last_err = "0".to_string();
    let deadline = tokio::time::Instant::now() + Duration::from_millis(2400);
    while tokio::time::Instant::now() < deadline {
        let rem = deadline.saturating_duration_since(tokio::time::Instant::now());
        match tokio::time::timeout(rem, set.join_next()).await {
            Ok(Some(Ok(Ok(cands)))) => {
                had_ok_response = true;
                if !cands.is_empty() {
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
                        return Ok(accepted);
                    }
                    return Err("0".to_string());
                }
            }
            Ok(Some(Ok(Err(e)))) => {
                last_err = e;
            }
            Ok(Some(Err(_))) => {}
            Ok(None) => break,
            Err(_) => {
                set.abort_all();
                if !had_ok_response {
                    last_err = "timeout".to_string();
                }
                break;
            }
        }
    }
    if had_ok_response {
        Err("0".to_string())
    } else {
        Err(last_err)
    }
}

async fn resolve_from_jiosaavn_diag(
    artist: &str,
    title: &str,
    expected_duration_sec: u64,
) -> Result<Vec<(MatchCandidate, i32)>, String> {
    let (primary_q, fallback_q) = build_search_queries(artist, title);
    match query_jiosaavn_once(&primary_q, artist, title, expected_duration_sec).await {
        Ok(accepted) => Ok(accepted),
        Err(err1) => {
            if let Some(fb_q) = fallback_q {
                match query_jiosaavn_once(&fb_q, artist, title, expected_duration_sec).await {
                    Ok(accepted) => Ok(accepted),
                    Err(err2) => Err(if err2 != "0" { err2 } else { err1 }),
                }
            } else {
                Err(err1)
            }
        }
    }
}

async fn resolve_from_jiosaavn(
    artist: &str,
    title: &str,
    expected_duration_sec: u64,
) -> Option<Vec<(MatchCandidate, i32)>> {
    resolve_from_jiosaavn_diag(artist, title, expected_duration_sec)
        .await
        .ok()
}

// ============================================================================
// ИСТОЧНИК 2: SOUNDCLOUD API (160kbps НЕЗАШИФРОВАННЫЙ AAC fMP4 / PROGRESSIVE)
// ============================================================================

#[derive(Clone, Debug)]
struct ScResolved {
    proxy_url: String,
    fallback_urls: Vec<String>,
    id: String,
    title: String,
    artist: String,
    duration_sec: u64,
    score: i32,
}

async fn resolve_soundcloud_pass(
    query: &str,
    artist: &str,
    title: &str,
    expected_duration_sec: u64,
) -> Result<ScResolved, String> {
    let (items, search_status) = crate::soundcloud::search_tracks_with_status(query, 15).await;
    if items.is_empty() {
        return Err(search_status);
    }

    let mut by_id: HashMap<String, crate::soundcloud::ScTrack> = HashMap::new();
    let mut playable_cands = Vec::new();
    let mut drm_only_count = 0usize;

    for item in items {
        let dur_sec = item.duration_ms / 1000;
        if dur_sec > 0 && dur_sec < 45 {
            continue;
        }
        if expected_duration_sec > 0 && dur_sec > 0 && dur_sec.abs_diff(expected_duration_sec) > 35 {
            continue;
        }
        // На мобильных/без yt-dlp пропускаем DRM-треки (`cbc-encrypted-hls` / `ctr-encrypted-hls`),
        // чтобы они не вытесняли рабочие незашифрованные загрузки!
        if item.transcode_url.is_none() && item.preset != "yt-dlp" {
            drm_only_count += 1;
            continue;
        }
        let id = item.id.clone();
        playable_cands.push(MatchCandidate {
            id: id.clone(),
            title: item.title.clone(),
            artist_or_channel: item.artist.clone(),
            duration_sec: (dur_sec > 0).then_some(dur_sec),
            is_ytm_song: false,
            direct_url: None,
            user_agent: WEB_UA.to_string(),
            quality_tag: item.preset.clone(),
        });
        by_id.insert(id, item);
    }

    if playable_cands.is_empty() {
        return Err(if drm_only_count > 0 {
            "drm".to_string()
        } else {
            "0".to_string()
        });
    }

    let (accepted, _) = evaluate_and_rank(playable_cands, expected_duration_sec, artist, title, 125);
    if accepted.is_empty() {
        return Err("0".to_string());
    }

    let mut last_err = "0".to_string();
    for (cand, sc) in accepted.into_iter().take(4) {
        let Some(sc_track) = by_id.get(&cand.id) else {
            continue;
        };
        match crate::soundcloud::resolve_track_stream_urls_with_status(sc_track).await {
            Ok((primary_url, fallback_urls)) => {
                return Ok(ScResolved {
                    proxy_url: primary_url,
                    fallback_urls,
                    id: cand.id,
                    title: cand.title,
                    artist: cand.artist_or_channel,
                    duration_sec: cand.duration_sec.unwrap_or(expected_duration_sec),
                    score: sc,
                });
            }
            Err(e) => {
                last_err = e;
            }
        }
    }
    Err(last_err)
}

async fn resolve_from_soundcloud_diag(
    artist: &str,
    title: &str,
    expected_duration_sec: u64,
) -> Result<ScResolved, String> {
    let primary_artist = crate::artist::primary_artist_name(artist);
    let stripped_title = strip_query_noise(title);
    let (primary_q, fallback_q) = build_search_queries(artist, title);

    let err1 = match resolve_soundcloud_pass(&primary_q, artist, title, expected_duration_sec).await {
        Ok(res) => return Ok(res),
        Err(e) => e,
    };

    let mut last_err = err1;
    if let Some(fb_q) = fallback_q {
        eprintln!("[AUDIO][SC] pass 1 miss ({last_err}), trying cleaned query \"{fb_q}\"");
        match resolve_soundcloud_pass(&fb_q, artist, title, expected_duration_sec).await {
            Ok(res) => return Ok(res),
            Err(e2) => {
                if e2 != "0" {
                    last_err = e2;
                }
            }
        }
    }

    // Последний резерв на Windows: yt-dlp scsearch1
    if let Some(proxy_url) =
        crate::soundcloud::resolve_via_ytdlp_scsearch(&primary_artist, &stripped_title).await
    {
        return Ok(ScResolved {
            proxy_url,
            fallback_urls: Vec::new(),
            id: format!("scsearch:{primary_artist}:{stripped_title}"),
            title: stripped_title,
            artist: primary_artist,
            duration_sec: expected_duration_sec,
            score: 160,
        });
    }
    Err(last_err)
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
            .timeout(Duration::from_millis(3500))
            .json(&body)
            .send();

        let Ok(Ok(resp)) = tokio::time::timeout(Duration::from_millis(3500), req).await else {
            return None;
        };
        if !resp.status().is_success() {
            return None;
        }
        let Ok(json) = resp.json::<serde_json::Value>().await else {
            return None;
        };
        if let Some(formats) = json["streamingData"]["adaptiveFormats"].as_array() {
            let best = pick_best_yt_audio_format(formats, "mimeType");
            if let Some(audio_url) = best.and_then(|f| f["url"].as_str()) {
                match preflight_audio_url(audio_url, VISIONOS_UA).await {
                    Ok(_ct) => {
                        return Some((
                            audio_url.to_string(),
                            VISIONOS_UA.to_string(),
                            AudioProvider::InnerTube,
                        ));
                    }
                    Err(e) => {
                        eprintln!("[AUDIO][YT][VISIONOS] preflight rejected vid={vid}: {e}");
                    }
                }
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

async fn resolve_stream_from_innertube_diag(
    vid: &str,
    client_name: &str,
    client_ver: &str,
    ua: &str,
) -> Result<(String, String, AudioProvider), String> {
    let visitor_opt = get_yt_visitor_data(false).await;
    let (client_obj, client_id_hdr, needs_third_party, endpoint) = match client_name {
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
            false,
            "https://youtubei.googleapis.com/youtubei/v1/player?prettyPrint=false",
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
            false,
            "https://youtubei.googleapis.com/youtubei/v1/player?prettyPrint=false",
        ),
        "TVHTML5" => (
            serde_json::json!({
                "clientName": "TVHTML5",
                "clientVersion": client_ver,
                "hl": "en",
                "gl": "US"
            }),
            "7",
            false,
            "https://www.youtube.com/youtubei/v1/player?prettyPrint=false",
        ),
        "WEB_EMBEDDED_PLAYER" => (
            serde_json::json!({
                "clientName": "WEB_EMBEDDED_PLAYER",
                "clientVersion": client_ver,
                "hl": "en",
                "gl": "US"
            }),
            "56",
            true,
            "https://www.youtube.com/youtubei/v1/player?prettyPrint=false",
        ),
        "TVHTML5_SIMPLY_EMBEDDED_PLAYER" => (
            serde_json::json!({
                "clientName": "TVHTML5_SIMPLY_EMBEDDED_PLAYER",
                "clientVersion": client_ver,
                "hl": "en",
                "gl": "US"
            }),
            "85",
            true,
            "https://www.youtube.com/youtubei/v1/player?prettyPrint=false",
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
            false,
            "https://youtubei.googleapis.com/youtubei/v1/player?prettyPrint=false",
        ),
    };

    let mut ctx = serde_json::json!({ "client": client_obj });
    if let Some(ref vis) = visitor_opt {
        ctx["client"]["visitorData"] = serde_json::Value::String(vis.clone());
    }
    if needs_third_party {
        ctx["thirdParty"] = serde_json::json!({ "embedUrl": "https://www.youtube.com/" });
    }

    let body = serde_json::json!({
        "context": ctx,
        "videoId": vid,
        "contentCheckOk": true,
        "racyCheckOk": true
    });
    let mut req_builder = http_client()
        .post(endpoint)
        .header(USER_AGENT, ua)
        .header(CONTENT_TYPE, "application/json")
        .header("X-YouTube-Client-Name", client_id_hdr)
        .header("X-YouTube-Client-Version", client_ver);
    if let Some(ref vis) = visitor_opt {
        req_builder = req_builder.header("X-Goog-Visitor-Id", vis);
    }
    let resp = match tokio::time::timeout(Duration::from_secs(4), req_builder.json(&body).send()).await
    {
        Ok(Ok(r)) => r,
        Ok(Err(_)) => return Err("net".to_string()),
        Err(_) => return Err("timeout".to_string()),
    };
    if !resp.status().is_success() {
        return Err(resp.status().as_u16().to_string());
    }
    let Ok(json) = resp.json::<serde_json::Value>().await else {
        return Err("json".to_string());
    };
    let Some(formats) = json["streamingData"]["adaptiveFormats"].as_array() else {
        let status = json["playabilityStatus"]["status"]
            .as_str()
            .unwrap_or("no_fmt");
        return Err(match status {
            "LOGIN_REQUIRED" => "403".to_string(),
            "UNPLAYABLE" | "ERROR" => "unavail".to_string(),
            other => other.to_lowercase(),
        });
    };
    let best = pick_best_yt_audio_format(formats, "mimeType");
    let Some(audio_url) = best.and_then(|f| f["url"].as_str()).map(ToString::to_string) else {
        return Err("no_url".to_string());
    };
    match validate_full_stream_url_diag(&audio_url, ua).await {
        Ok(_ct) => Ok((audio_url, ua.to_string(), AudioProvider::InnerTube)),
        Err(e) => Err(e),
    }
}

async fn resolve_stream_from_innertube(
    vid: &str,
    client_name: &str,
    client_ver: &str,
    ua: &str,
) -> Option<(String, String, AudioProvider)> {
    resolve_stream_from_innertube_diag(vid, client_name, client_ver, ua)
        .await
        .ok()
}

/// Кроссплатформенное извлечение прямого потока YouTube InnerTube БЕЗ `yt-dlp`:
/// `VISIONOS` -> параллельная гонка `IOS` + `ANDROID_VR` + `TVHTML5` + `WEB_EMBEDDED_PLAYER` + `TVHTML5_SIMPLY_EMBEDDED_PLAYER`.
async fn extract_yt_innertube_direct(vid: &str) -> Result<(String, String, AudioProvider), String> {
    if let Some(hit) = resolve_stream_from_visionos(vid).await {
        return Ok(hit);
    }
    let mut set = JoinSet::new();
    {
        let v = vid.to_string();
        set.spawn(async move {
            resolve_stream_from_innertube_diag(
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
            resolve_stream_from_innertube_diag(
                &v,
                "ANDROID_VR",
                "1.71.26",
                "com.google.android.apps.youtube.vr.oculus/1.71.26 (Linux; U; Android 12L; eureka-user Build/SQ3A.220605.009.A1) gzip",
            )
            .await
        });
    }
    {
        let v = vid.to_string();
        set.spawn(async move {
            resolve_stream_from_innertube_diag(
                &v,
                "TVHTML5",
                "7.20250219.12.00",
                "Mozilla/5.0 (ChromiumStylePlatform) Cobalt/Version",
            )
            .await
        });
    }
    {
        let v = vid.to_string();
        set.spawn(async move {
            resolve_stream_from_innertube_diag(
                &v,
                "WEB_EMBEDDED_PLAYER",
                "1.20250219.01.00",
                WEB_UA,
            )
            .await
        });
    }
    {
        let v = vid.to_string();
        set.spawn(async move {
            resolve_stream_from_innertube_diag(
                &v,
                "TVHTML5_SIMPLY_EMBEDDED_PLAYER",
                "2.0",
                "Mozilla/5.0 (ChromiumStylePlatform) Cobalt/Version",
            )
            .await
        });
    }

    let mut last_err = "403".to_string();
    let deadline = tokio::time::Instant::now() + Duration::from_secs(4);
    while tokio::time::Instant::now() < deadline {
        let rem = deadline.saturating_duration_since(tokio::time::Instant::now());
        match tokio::time::timeout(rem, set.join_next()).await {
            Ok(Some(Ok(Ok(hit)))) => {
                set.abort_all();
                return Ok(hit);
            }
            Ok(Some(Ok(Err(e)))) => {
                last_err = e;
            }
            Ok(Some(Err(_))) => {}
            Ok(None) => break,
            Err(_) => {
                set.abort_all();
                last_err = "timeout".to_string();
                break;
            }
        }
    }
    Err(last_err)
}

/// Строгий отбор лучшего аудиопотока YouTube/Invidious/Piped:
/// - На iOS жёстко отбрасывает любые `webm`/`opus`/`ogg` и берёт ТОЛЬКО `audio/mp4` (`mp4a` / itag 140, 139) или `audio/mpeg`.
/// - На всех платформах отдаёт приоритет `audio/mp4` (`mp4a.40.2` / itag 140 -> 139 -> max bitrate) и `audio/mpeg`.
fn pick_best_yt_audio_format<'a>(
    formats: &'a [serde_json::Value],
    mime_key: &str,
) -> Option<&'a serde_json::Value> {
    let mp4_or_mpeg = formats
        .iter()
        .filter(|f| {
            let Some(u) = f["url"].as_str() else {
                return false;
            };
            if u.is_empty() || is_ios_incompatible_audio(f[mime_key].as_str().unwrap_or(""), u) {
                return false;
            }
            let mt = f[mime_key].as_str().unwrap_or_default().to_ascii_lowercase();
            let itag = f["itag"].as_u64().unwrap_or(0);
            if matches!(itag, 251 | 250 | 249) {
                return false;
            }
            mt.starts_with("audio/mp4")
                || mt.starts_with("audio/mpeg")
                || mt.starts_with("audio/aac")
                || matches!(itag, 140 | 139 | 141 | 256 | 258)
        })
        .max_by_key(|f| {
            let mt = f[mime_key].as_str().unwrap_or_default().to_ascii_lowercase();
            let itag = f["itag"].as_u64().unwrap_or(0);
            let br = f["bitrate"].as_u64().unwrap_or(0);
            let aac_bonus = if itag == 140 || mt.contains("mp4a.40.2") {
                10_000_000
            } else if itag == 139 || mt.starts_with("audio/mp4") {
                5_000_000
            } else {
                1_000_000
            };
            aac_bonus + br
        });
    if mp4_or_mpeg.is_some() {
        return mp4_or_mpeg;
    }

    #[cfg(target_os = "ios")]
    {
        None
    }
    #[cfg(not(target_os = "ios"))]
    {
        formats
            .iter()
            .filter(|f| {
                let Some(u) = f["url"].as_str() else {
                    return false;
                };
                let mt = f[mime_key].as_str().unwrap_or_default().to_ascii_lowercase();
                !u.is_empty() && is_allowed_audio_mime_for_platform(&mt, u)
            })
            .max_by_key(|f| f["bitrate"].as_u64().unwrap_or(0))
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
    let audio_url = pick_best_yt_audio_format(streams, "mimeType")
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
    let audio_url = pick_best_yt_audio_format(formats, "type")
        .and_then(|f| f["url"].as_str())?
        .to_string();
    if validate_stream_url(&audio_url, WEB_UA).await {
        *fastest_mirror().write().await = Some(base.to_string());
        Some((audio_url, WEB_UA.to_string(), AudioProvider::Invidious))
    } else {
        None
    }
}

/// Резервное извлечение потока для YouTube `video_id`:
/// сначала параллельно InnerTube (`IOS`/`ANDROID_VR`/`TVHTML5_SIMPLY_EMBEDDED_PLAYER`) + Piped + Invidious,
/// и только в самом крайнем случае `yt-dlp.exe` (Windows).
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
                "1.71.26",
                "com.google.android.apps.youtube.vr.oculus/1.71.26 (Linux; U; Android 12L; eureka-user Build/SQ3A.220605.009.A1) gzip",
            )
            .await
        });
    }
    {
        let v = vid.to_string();
        set.spawn(async move {
            resolve_stream_from_innertube(
                &v,
                "TVHTML5_SIMPLY_EMBEDDED_PLAYER",
                "2.0",
                "Mozilla/5.0 (ChromiumStylePlatform) Cobalt/Version",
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
    {
        let v = vid.to_string();
        set.spawn(async move {
            resolve_stream_from_innertube(
                &v,
                "TVHTML5",
                "7.20250219.12.00",
                "Mozilla/5.0 (ChromiumStylePlatform) Cobalt/Version",
            )
            .await
        });
    }
    {
        let v = vid.to_string();
        set.spawn(async move {
            resolve_stream_from_innertube(
                &v,
                "WEB_EMBEDDED_PLAYER",
                "1.20250219.01.00",
                WEB_UA,
            )
            .await
        });
    }
    for &p in PIPED_INSTANCES.iter().take(4) {
        let v = vid.to_string();
        set.spawn(async move { resolve_stream_from_piped(p, &v).await });
    }
    for &inv in INVIDIOUS_INSTANCES.iter().take(4) {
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
    YtCandidatesOnly(Vec<(MatchCandidate, i32)>, String),
    Miss(&'static str, String),
}

async fn race_soundcloud_fast(
    artist: String,
    title: String,
    expected_duration_sec: u64,
) -> ParallelRaceOutcome {
    let t0 = Instant::now();
    let sc = match resolve_from_soundcloud_diag(&artist, &title, expected_duration_sec).await {
        Ok(sc) => sc,
        Err(status) => {
            eprintln!(
                "[AUDIO][stage] soundcloud={}ms (miss: {status})",
                t0.elapsed().as_millis()
            );
            return ParallelRaceOutcome::Miss("SC", status);
        }
    };
    eprintln!(
        "[AUDIO][stage] soundcloud={}ms (HIT score={})",
        t0.elapsed().as_millis(),
        sc.score
    );
    ParallelRaceOutcome::Ready(FastResolved {
        sourced: SourcedTrack {
            track_id: String::new(),
            stream_url: sc.proxy_url,
            fallback_urls: sc.fallback_urls,
            provider: AudioProvider::SoundCloud.as_str().to_string(),
            matched_id: sc.id,
            matched_title: sc.title,
            matched_artist: sc.artist,
            duration_sec: sc.duration_sec,
            score: sc.score,
        },
        raw_url: String::new(),
        ua: WEB_UA.to_string(),
        provider_enum: AudioProvider::SoundCloud,
    })
}

async fn race_jiosaavn_fast(
    artist: String,
    title: String,
    expected_duration_sec: u64,
) -> ParallelRaceOutcome {
    let t0 = Instant::now();
    let jio_ranked = match resolve_from_jiosaavn_diag(&artist, &title, expected_duration_sec).await {
        Ok(r) => r,
        Err(status) => {
            eprintln!(
                "[AUDIO][stage] jiosaavn={}ms (miss: {status})",
                t0.elapsed().as_millis()
            );
            return ParallelRaceOutcome::Miss("JS", status);
        }
    };

    // Pre-flight проверка кандидатов JioSaavn перед отдачей в `<audio>`:
    // отбрасываем битые/403/HTML ссылки, чтобы не ловить HTML5 код 2/4.
    let mut registered: Vec<(MatchCandidate, i32, String, Vec<String>)> = Vec::new();
    let mut last_js_err = "0".to_string();
    for (cand, sc) in jio_ranked.into_iter().take(3) {
        if let Some(ref raw_url) = cand.direct_url {
            match preflight_audio_url(raw_url, &cand.user_agent).await {
                Ok(_ct) => {
                    let proxy_opt =
                        register_proxy_stream(raw_url.clone(), cand.user_agent.clone()).await;
                    let (primary, fbs) = select_direct_or_proxy(raw_url.clone(), proxy_opt);
                    registered.push((cand, sc, primary, fbs));
                    if registered.len() >= 2 {
                        break;
                    }
                }
                Err(e) => {
                    eprintln!("[AUDIO][JS] preflight rejected id={}: {e}", cand.id);
                    last_js_err = e;
                }
            }
        }
    }
    if registered.is_empty() {
        return ParallelRaceOutcome::Miss("JS", last_js_err);
    }

    let (win, win_score, main_url, mut fallbacks) = registered.remove(0);
    for (_, _, sib_primary, sib_fbs) in registered {
        fallbacks.push(sib_primary);
        fallbacks.extend(sib_fbs);
    }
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
            track_id: String::new(),
            stream_url: main_url,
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
    let stripped_title = strip_query_noise(&title);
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

    // Второй проход поиска: очищенное название без скобок (...), [...], feat., ft., prod.
    if ranked.is_empty() {
        let clean_q = format!(
            "{} {}",
            normalize_text(&primary_artist),
            normalize_text(&stripped_title)
        );
        eprintln!("[AUDIO][YT] pass 1 miss, trying cleaned query \"{clean_q}\"");
        if let Ok((fb_ytm, fb_yt)) = tokio::time::timeout(Duration::from_secs(3), async {
            tokio::join!(
                search_ytm_songs(&clean_q),
                search_youtube_candidates(&clean_q),
            )
        })
        .await
        {
            let mut fb_all = fb_ytm;
            fb_all.extend(fb_yt);
            let (fb_ranked, _) =
                evaluate_and_rank(fb_all, expected_duration_sec, &artist, &title, -150);
            ranked = fb_ranked;
        }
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
        return ParallelRaceOutcome::Miss("YT", "0".to_string());
    }

    // Берём первый рабочий поток через кроссплатформенный InnerTube (`VISIONOS` -> `IOS` / `ANDROID_VR` / `TVHTML5_SIMPLY_EMBEDDED_PLAYER`)
    let t_player = Instant::now();
    let last_err: String;
    let player_res = tokio::time::timeout(PER_SOURCE_RESOLVE_TIMEOUT, async {
        let mut inner_err = "403".to_string();
        for (cand, sc) in ranked.iter().take(2) {
            match extract_yt_innertube_direct(&cand.id).await {
                Ok((raw_url, ua, prov)) => {
                    if let Some(proxy_url) = register_proxy_stream(raw_url.clone(), ua.clone()).await
                    {
                        return Ok((cand.clone(), *sc, raw_url, ua, prov, proxy_url));
                    }
                    inner_err = "proxy".to_string();
                }
                Err(e) => {
                    inner_err = e;
                }
            }
        }
        Err(inner_err)
    })
    .await;
    match player_res {
        Ok(Ok((cand, sc, raw_url, ua, prov, proxy_url))) => {
            let player_ms = t_player.elapsed().as_millis();
            let dur = cand.duration_sec.unwrap_or(expected_duration_sec);
            eprintln!(
                "[AUDIO][stage] yt_search={search_ms}ms, innertube={player_ms}ms (HIT id={}, score={sc})",
                cand.id
            );
            return ParallelRaceOutcome::Ready(FastResolved {
                sourced: SourcedTrack {
                    track_id: String::new(),
                    stream_url: proxy_url,
                    fallback_urls: Vec::new(),
                    provider: prov.as_str().to_string(),
                    matched_id: cand.id.clone(),
                    matched_title: cand.title.clone(),
                    matched_artist: cand.artist_or_channel.clone(),
                    duration_sec: dur,
                    score: sc,
                },
                raw_url,
                ua,
                provider_enum: prov,
            });
        }
        Ok(Err(e)) => {
            last_err = e;
        }
        Err(_) => {
            last_err = "timeout".to_string();
        }
    }

    eprintln!(
        "[AUDIO][stage] yt_search={search_ms}ms, innertube={}ms (miss: {last_err} -> fallback)",
        t_player.elapsed().as_millis()
    );
    ParallelRaceOutcome::YtCandidatesOnly(ranked, last_err)
}

// ============================================================================
// ОФЛАЙН-КЭШ АУДИО НА ДИСКЕ (`cache/audio/{safe_id}.m4a`, LRU, 1-CLICK DOWNLOAD)
// ============================================================================

#[derive(Clone, Debug, Default, PartialEq)]
pub struct AudioCacheStats {
    pub file_count: usize,
    pub total_bytes: u64,
    pub limit_bytes: u64,
}

fn audio_cache_dir() -> PathBuf {
    crate::auth::app_data_dir().join("cache").join("audio")
}

fn sanitize_cache_id(track_id: &str) -> String {
    let clean: String = track_id
        .trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
        .collect();
    if !clean.is_empty() {
        return clean;
    }
    let mut hasher = Sha256::new();
    hasher.update(track_id.as_bytes());
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(24);
    for b in digest.iter().take(12) {
        let _ = write!(&mut hex, "{b:02x}");
    }
    format!("h_{hex}")
}

/// Нормализованный ключ трека с префиксом провайдера (`sp:{id}` / `ym:{id}`) для
/// `track_overrides.json` и дискового кэша совпадений.
pub fn provider_track_key(track_id: &str) -> String {
    let t = track_id.trim();
    if t.is_empty() {
        return String::new();
    }
    if let Some(rest) = t.strip_prefix("ym:") {
        format!("ym:{}", rest.trim())
    } else if let Some(rest) = t.strip_prefix("sp:") {
        format!("sp:{}", rest.trim())
    } else if t.starts_with("sc:") || t.starts_with("yt:") || t.starts_with("dz:") {
        t.to_string()
    } else {
        format!("sp:{t}")
    }
}

/// Имя файла аудиокэша с префиксом провайдера (`sp_{id}` / `ym_{id}`), чтобы
/// треки Spotify и Яндекс Музыки никогда не перезаписывали друг друга в `cache/audio/`.
pub fn cached_audio_stem(track_id: &str) -> String {
    let t = track_id.trim();
    if let Some(rest) = t.strip_prefix("ym:") {
        format!("ym_{}", sanitize_cache_id(rest))
    } else if let Some(rest) = t.strip_prefix("sp:") {
        format!("sp_{}", sanitize_cache_id(rest))
    } else if let Some(rest) = t.strip_prefix("sc:") {
        format!("sc_{}", sanitize_cache_id(rest))
    } else if let Some(rest) = t.strip_prefix("yt:") {
        format!("yt_{}", sanitize_cache_id(rest))
    } else if let Some(rest) = t.strip_prefix("dz:") {
        format!("dz_{}", sanitize_cache_id(rest))
    } else {
        format!("sp_{}", sanitize_cache_id(t))
    }
}

pub fn cached_audio_path(track_id: &str) -> PathBuf {
    let stem = cached_audio_stem(track_id);
    audio_cache_dir().join(format!("{stem}.m4a"))
}

fn legacy_cached_audio_path(track_id: &str) -> Option<PathBuf> {
    let t = track_id.trim();
    if t.is_empty() || t.starts_with("ym:") || t.starts_with("sp:") {
        return None;
    }
    let safe = sanitize_cache_id(t);
    Some(audio_cache_dir().join(format!("{safe}.m4a")))
}

fn touch_file_mtime(path: &Path) {
    if let Ok(f) = std::fs::OpenOptions::new().write(true).open(path) {
        let _ = f.set_modified(SystemTime::now());
    }
}

fn existing_cached_audio_path(track_id: &str) -> Option<PathBuf> {
    let path = cached_audio_path(track_id);
    if std::fs::metadata(&path)
        .map(|m| m.is_file() && m.len() > MIN_CACHED_AUDIO_BYTES)
        .unwrap_or(false)
    {
        return Some(path);
    }
    if let Some(leg) = legacy_cached_audio_path(track_id) {
        if std::fs::metadata(&leg)
            .map(|m| m.is_file() && m.len() > MIN_CACHED_AUDIO_BYTES)
            .unwrap_or(false)
        {
            return Some(leg);
        }
    }
    None
}

pub fn is_track_cached(track_id: &str) -> bool {
    if track_id.trim().is_empty() {
        return false;
    }
    existing_cached_audio_path(track_id).is_some()
}

pub fn list_cached_track_ids() -> HashSet<String> {
    let mut ids = HashSet::new();
    let dir = audio_cache_dir();
    let Ok(rd) = std::fs::read_dir(&dir) else {
        return ids;
    };
    for entry in rd.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("m4a") {
            continue;
        }
        let ok_size = entry
            .metadata()
            .map(|m| m.is_file() && m.len() > MIN_CACHED_AUDIO_BYTES)
            .unwrap_or(false);
        if !ok_size {
            continue;
        }
        if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
            if !stem.is_empty() {
                if let Some(raw) = stem.strip_prefix("ym_") {
                    ids.insert(format!("ym:{raw}"));
                } else if let Some(raw) = stem.strip_prefix("sp_") {
                    ids.insert(raw.to_string());
                    ids.insert(format!("sp:{raw}"));
                } else if let Some(raw) = stem.strip_prefix("sc_") {
                    ids.insert(format!("sc:{raw}"));
                } else if let Some(raw) = stem.strip_prefix("yt_") {
                    ids.insert(format!("yt:{raw}"));
                } else if let Some(raw) = stem.strip_prefix("dz_") {
                    ids.insert(format!("dz:{raw}"));
                } else {
                    ids.insert(stem.to_string());
                }
            }
        }
    }
    ids
}

pub fn get_cache_stats(limit_mb: u64) -> AudioCacheStats {
    let limit_bytes = limit_mb.saturating_mul(1024 * 1024);
    let dir = audio_cache_dir();
    let Ok(rd) = std::fs::read_dir(&dir) else {
        return AudioCacheStats {
            file_count: 0,
            total_bytes: 0,
            limit_bytes,
        };
    };
    let mut file_count = 0usize;
    let mut total_bytes = 0u64;
    for entry in rd.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("m4a") {
            continue;
        }
        if let Ok(meta) = entry.metadata() {
            if meta.is_file() && meta.len() > MIN_CACHED_AUDIO_BYTES {
                file_count += 1;
                total_bytes = total_bytes.saturating_add(meta.len());
            }
        }
    }
    AudioCacheStats {
        file_count,
        total_bytes,
        limit_bytes,
    }
}

fn pinned_tracks_path() -> PathBuf {
    audio_cache_dir().join("pinned_tracks.json")
}

fn pinned_stems_mem() -> &'static std::sync::RwLock<Option<HashSet<String>>> {
    static PINNED: OnceLock<std::sync::RwLock<Option<HashSet<String>>>> = OnceLock::new();
    PINNED.get_or_init(|| std::sync::RwLock::new(None))
}

fn load_pinned_stems() -> HashSet<String> {
    if let Ok(guard) = pinned_stems_mem().read() {
        if let Some(ref set) = *guard {
            return set.clone();
        }
    }
    let set = std::fs::read_to_string(pinned_tracks_path())
        .ok()
        .and_then(|raw| serde_json::from_str::<HashSet<String>>(&raw).ok())
        .unwrap_or_default();
    if let Ok(mut guard) = pinned_stems_mem().write() {
        *guard = Some(set.clone());
    }
    set
}

fn save_pinned_stems(set: &HashSet<String>) {
    if let Ok(mut guard) = pinned_stems_mem().write() {
        *guard = Some(set.clone());
    }
    let dir = audio_cache_dir();
    let _ = std::fs::create_dir_all(&dir);
    if let Ok(json) = serde_json::to_string_pretty(set) {
        let _ = std::fs::write(pinned_tracks_path(), json);
    }
}

/// Помечает скачанный вручную трек как защищённый от автоматической LRU-очистки.
pub fn mark_track_pinned(track_id: &str) {
    let clean = track_id.trim();
    if clean.is_empty() {
        return;
    }
    let stem = cached_audio_stem(clean);
    let mut set = load_pinned_stems();
    if set.insert(stem) {
        save_pinned_stems(&set);
    }
}

#[allow(dead_code)]
pub fn is_track_pinned(track_id: &str) -> bool {
    let clean = track_id.trim();
    if clean.is_empty() {
        return false;
    }
    let stem = cached_audio_stem(clean);
    load_pinned_stems().contains(&stem)
}

pub fn pinned_track_count() -> usize {
    load_pinned_stems().len()
}

pub fn clear_audio_cache() -> Result<(), String> {
    let dir = audio_cache_dir();
    if !dir.exists() {
        return Ok(());
    }
    let rd = std::fs::read_dir(&dir)
        .map_err(|e| format!("Не удалось открыть папку аудиокэша: {e}"))?;
    let mut first_err: Option<String> = None;
    for entry in rd.flatten() {
        let path = entry.path();
        if path.is_file() {
            let ext = path.extension().and_then(|e| e.to_str()).unwrap_or_default();
            if ext == "m4a" || ext == "tmp" {
                if let Err(e) = std::fs::remove_file(&path) {
                    if first_err.is_none() {
                        first_err = Some(format!("Не удалось удалить {}: {e}", path.display()));
                    }
                }
            }
        }
    }
    save_pinned_stems(&HashSet::new());
    if let Ok(mut map) = proxy_stream_map().try_write() {
        map.retain(|_, v| !matches!(v, ProxyStreamTarget::LocalFile { .. }));
    }
    match first_err {
        Some(err) => Err(err),
        None => Ok(()),
    }
}

pub fn enforce_cache_lru(limit_mb: u64) {
    let limit_bytes = limit_mb.saturating_mul(1024 * 1024);
    let dir = audio_cache_dir();
    let Ok(rd) = std::fs::read_dir(&dir) else {
        return;
    };
    let pinned = load_pinned_stems();
    let mut evictable: Vec<(PathBuf, u64, SystemTime)> = Vec::new();
    let mut total_evictable_bytes = 0u64;
    for entry in rd.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("m4a") {
            continue;
        }
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or_default();
        // Скачанные вручную треки (pinned) защищены от автоматической LRU-очистки кэша!
        if pinned.contains(stem) {
            continue;
        }
        if let Ok(meta) = entry.metadata() {
            if meta.is_file() {
                let len = meta.len();
                let mtime = meta.modified().unwrap_or(UNIX_EPOCH);
                total_evictable_bytes = total_evictable_bytes.saturating_add(len);
                evictable.push((path, len, mtime));
            }
        }
    }
    if total_evictable_bytes <= limit_bytes {
        return;
    }
    evictable.sort_by_key(|(_, _, mtime)| *mtime);
    for (path, len, _) in evictable {
        if total_evictable_bytes <= limit_bytes {
            break;
        }
        if std::fs::remove_file(&path).is_ok() {
            total_evictable_bytes = total_evictable_bytes.saturating_sub(len);
        }
    }
}

fn local_proxy_client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .no_proxy()
            .tcp_nodelay(true)
            .connect_timeout(Duration::from_secs(5))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new())
    })
}

fn cache_inflight() -> &'static std::sync::Mutex<HashSet<String>> {
    static INFLIGHT: OnceLock<std::sync::Mutex<HashSet<String>>> = OnceLock::new();
    INFLIGHT.get_or_init(|| std::sync::Mutex::new(HashSet::new()))
}

struct CacheInflightGuard(String);

impl Drop for CacheInflightGuard {
    fn drop(&mut self) {
        if let Ok(mut set) = cache_inflight().lock() {
            set.remove(&self.0);
        }
    }
}

fn parse_content_range_total(header_val: &str) -> Option<u64> {
    let (_, total_str) = header_val.trim().rsplit_once('/')?;
    if total_str.trim() == "*" {
        return None;
    }
    total_str.trim().parse::<u64>().ok()
}

fn extract_proxy_key_from_url(stream_url: &str) -> Option<String> {
    let (_, query) = stream_url.split_once('?')?;
    query
        .split('&')
        .find_map(|kv| kv.strip_prefix("key="))
        .and_then(|v| urlencoding::decode(v).ok())
        .map(|s| s.into_owned())
        .filter(|s| !s.is_empty())
}

async fn download_url_to_cache_file(safe_id: &str, stream_url: &str) -> Result<PathBuf, String> {
    let dir = audio_cache_dir();
    tokio::fs::create_dir_all(&dir)
        .await
        .map_err(|e| format!("Не удалось создать папку кэша: {e}"))?;
    let target = dir.join(format!("{safe_id}.m4a"));
    let tmp = dir.join(format!("{safe_id}.m4a.tmp"));

    // Если URL указывает на наш локальный прокси 127.0.0.1 — извлекаем исходную цель из proxy_stream_map()
    // и качаем/копируем НАПРЯМУЮ в Rust без HTTP-запроса на собственный локальный сокет!
    let mut effective_url = stream_url.to_string();
    let mut custom_ua: Option<String> = None;
    let mut custom_referer: Option<String> = None;
    let mut use_local_client = false;

    if is_local_proxy_url(stream_url) {
        let target_opt = if let Some(key) = extract_proxy_key_from_url(stream_url) {
            proxy_stream_map().read().await.get(&key).cloned()
        } else {
            None
        };
        match target_opt {
            Some(ProxyStreamTarget::Buffered { data, .. }) => {
                if data.len() as u64 <= MIN_CACHED_AUDIO_BYTES {
                    return Err(format!(
                        "Слишком маленький аудиофайл ({} байт), кэширование отменено",
                        data.len()
                    ));
                }
                tokio::fs::write(&tmp, data.as_ref())
                    .await
                    .map_err(|e| format!("Ошибка записи в кэш: {e}"))?;
                if target.exists() {
                    let _ = tokio::fs::remove_file(&target).await;
                }
                tokio::fs::rename(&tmp, &target)
                    .await
                    .map_err(|e| format!("Не удалось переместить файл кэша: {e}"))?;
                return Ok(target);
            }
            Some(ProxyStreamTarget::LocalFile { path, .. }) => {
                tokio::fs::copy(&path, &tmp)
                    .await
                    .map_err(|e| format!("Ошибка копирования локального файла в кэш: {e}"))?;
                if target.exists() {
                    let _ = tokio::fs::remove_file(&target).await;
                }
                tokio::fs::rename(&tmp, &target)
                    .await
                    .map_err(|e| format!("Не удалось переместить файл кэша: {e}"))?;
                return Ok(target);
            }
            Some(ProxyStreamTarget::Upstream {
                url, ua, referer, ..
            }) => {
                effective_url = url;
                custom_ua = Some(ua);
                custom_referer = referer;
                use_local_client = false;
            }
            _ => {
                // Локальный прокси всё же нужен (например HlsManifest) — проверяем/переподнимаем listener
                // и используем local_proxy_client() с .no_proxy().
                if let Ok(port) = ensure_proxy_server_alive().await {
                    effective_url = rewrite_local_proxy_port(stream_url, port);
                }
                use_local_client = true;
            }
        }
    }

    let client = if use_local_client {
        local_proxy_client()
    } else {
        stream_client()
    };

    let result: Result<u64, String> = async {
        let mut file = tokio::fs::File::create(&tmp)
            .await
            .map_err(|e| format!("Не удалось создать временный файл кэша: {e}"))?;

        let mut req_builder = client
            .get(&effective_url)
            .header(ACCEPT_ENCODING, "identity");
        if let Some(ref ua) = custom_ua {
            req_builder = req_builder.header(USER_AGENT, ua);
        } else if !use_local_client {
            req_builder = req_builder.header(USER_AGENT, WEB_UA);
        }
        req_builder = apply_optional_referer(req_builder, custom_referer.as_deref());

        let mut resp = tokio::time::timeout(Duration::from_secs(15), req_builder.send())
            .await
            .map_err(|_| "Таймаут загрузки аудиопотока".to_string())?
            .map_err(|e| format!("Ошибка загрузки аудиопотока: {e}"))?;

        let status = resp.status().as_u16();
        if status != 200 && status != 206 {
            return Err(format!("Сервер вернул HTTP {status} при кэшировании аудио"));
        }

        let expected_total = if status == 206 {
            resp.headers()
                .get("content-range")
                .and_then(|v| v.to_str().ok())
                .and_then(parse_content_range_total)
        } else {
            resp.content_length()
        };

        if let Some(exp) = expected_total {
            if exp > MAX_CACHE_DOWNLOAD_BYTES {
                return Err("Аудиофайл слишком большой для кэширования".to_string());
            }
        }

        let mut written: u64 = 0;
        loop {
            match tokio::time::timeout(Duration::from_secs(20), resp.chunk()).await {
                Ok(Ok(Some(chunk))) => {
                    written = written.saturating_add(chunk.len() as u64);
                    if written > MAX_CACHE_DOWNLOAD_BYTES {
                        return Err("Превышен максимальный размер файла кэша".to_string());
                    }
                    file.write_all(&chunk)
                        .await
                        .map_err(|e| format!("Ошибка записи в кэш: {e}"))?;
                }
                Ok(Ok(None)) => break,
                Ok(Err(e)) => {
                    // При обрыве апстрима на середине (LTE / googlevideo) пробуем докачать через Range ниже
                    if expected_total.map(|t| written > 0 && written < t).unwrap_or(false) {
                        break;
                    }
                    return Err(format!("Ошибка чтения аудиопотока: {e}"));
                }
                Err(_) => return Err("Таймаут чтения чанка аудиопотока".to_string()),
            }
        }

        if let Some(total) = expected_total {
            if written < total {
                let mut iterations = 0usize;
                while written < total {
                    iterations += 1;
                    if iterations > 600 {
                        return Err("Слишком много Range-запросов при кэшировании".to_string());
                    }
                    let range_end = written.saturating_add(499_999).min(total - 1);
                    let range_val = format!("bytes={written}-{range_end}");
                    let mut r2_builder = client
                        .get(&effective_url)
                        .header(ACCEPT_ENCODING, "identity")
                        .header(RANGE, &range_val);
                    if let Some(ref ua) = custom_ua {
                        r2_builder = r2_builder.header(USER_AGENT, ua);
                    } else if !use_local_client {
                        r2_builder = r2_builder.header(USER_AGENT, WEB_UA);
                    }
                    r2_builder = apply_optional_referer(r2_builder, custom_referer.as_deref());

                    let mut r2 = tokio::time::timeout(Duration::from_secs(15), r2_builder.send())
                        .await
                        .map_err(|_| "Таймаут Range-запроса при кэшировании".to_string())?
                        .map_err(|e| format!("Ошибка Range-запроса при кэшировании: {e}"))?;

                    let sc2 = r2.status().as_u16();
                    if sc2 != 206 {
                        return Err(format!("HTTP {sc2} на Range {range_val}"));
                    }
                    let mut seg_written: u64 = 0;
                    loop {
                        match tokio::time::timeout(Duration::from_secs(20), r2.chunk()).await {
                            Ok(Ok(Some(chunk))) => {
                                seg_written = seg_written.saturating_add(chunk.len() as u64);
                                written = written.saturating_add(chunk.len() as u64);
                                if written > MAX_CACHE_DOWNLOAD_BYTES {
                                    return Err("Превышен максимальный размер файла кэша".to_string());
                                }
                                file.write_all(&chunk)
                                    .await
                                    .map_err(|e| format!("Ошибка записи в кэш: {e}"))?;
                            }
                            Ok(Ok(None)) => break,
                            Ok(Err(e)) => return Err(format!("Ошибка чтения Range-чанка: {e}")),
                            Err(_) => return Err("Таймаут чтения Range-чанка".to_string()),
                        }
                    }
                    if seg_written == 0 {
                        return Err("Пустой Range-ответ при докачке кэша".to_string());
                    }
                }
            }
        }

        file.flush()
            .await
            .map_err(|e| format!("Ошибка сохранения файла кэша: {e}"))?;
        drop(file);

        if written <= MIN_CACHED_AUDIO_BYTES {
            return Err(format!(
                "Слишком маленький аудиофайл ({written} байт), кэширование отменено"
            ));
        }

        Ok(written)
    }
    .await;

    if let Err(e) = result {
        let _ = tokio::fs::remove_file(&tmp).await;
        return Err(e);
    }

    if target.exists() {
        let _ = tokio::fs::remove_file(&target).await;
    }
    if let Err(e) = tokio::fs::rename(&tmp, &target).await {
        let _ = tokio::fs::remove_file(&tmp).await;
        return Err(format!("Не удалось переместить файл кэша: {e}"));
    }

    Ok(target)
}

pub async fn download_track_to_cache(
    track_id: &str,
    artist: &str,
    title: &str,
    duration_ms: u64,
    limit_mb: u64,
) -> Result<PathBuf, String> {
    let clean_id = track_id.trim();
    if clean_id.is_empty() {
        return Err("Пустой идентификатор трека для кэширования".to_string());
    }
    let stem = cached_audio_stem(clean_id);
    if let Some(existing) = existing_cached_audio_path(clean_id) {
        touch_file_mtime(&existing);
        mark_track_pinned(clean_id);
        return Ok(existing);
    }

    let mut acquired = false;
    for _ in 0..100 {
        let inserted = cache_inflight()
            .lock()
            .map(|mut set| set.insert(stem.clone()))
            .unwrap_or(false);
        if inserted {
            acquired = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(150)).await;
        if let Some(existing) = existing_cached_audio_path(clean_id) {
            touch_file_mtime(&existing);
            mark_track_pinned(clean_id);
            return Ok(existing);
        }
    }
    if !acquired {
        return Err("Трек уже скачивается, попробуй через пару секунд".to_string());
    }
    let _guard = CacheInflightGuard(stem.clone());

    if let Some(existing) = existing_cached_audio_path(clean_id) {
        touch_file_mtime(&existing);
        mark_track_pinned(clean_id);
        return Ok(existing);
    }

    let sourced = resolve_audio_url(clean_id, artist, title, duration_ms).await?;
    if let Some(existing) = existing_cached_audio_path(clean_id) {
        touch_file_mtime(&existing);
        mark_track_pinned(clean_id);
        return Ok(existing);
    }

    let saved = download_url_to_cache_file(&stem, &sourced.stream_url).await?;
    mark_track_pinned(clean_id);
    if limit_mb > 0 {
        enforce_cache_lru(limit_mb);
    }
    Ok(saved)
}

pub fn spawn_background_cache(track_id: String, stream_url: String, limit_mb: u64) {
    let clean_id = track_id.trim();
    if clean_id.is_empty() || limit_mb == 0 || stream_url.trim().is_empty() {
        return;
    }
    if is_track_cached(clean_id) {
        return;
    }
    let stem = cached_audio_stem(clean_id);
    {
        let Ok(mut set) = cache_inflight().lock() else {
            return;
        };
        if !set.insert(stem.clone()) {
            return;
        }
    }
    let guard = CacheInflightGuard(stem.clone());
    let Ok(handle) = tokio::runtime::Handle::try_current() else {
        drop(guard);
        return;
    };
    handle.spawn(async move {
        let _guard = guard;
        if is_track_cached(&track_id) {
            return;
        }
        match download_url_to_cache_file(&stem, &stream_url).await {
            Ok(path) => {
                let kb = std::fs::metadata(&path).map(|m| m.len() / 1024).unwrap_or(0);
                eprintln!("[AUDIO][cache] cached {stem} ({kb} KB)");
                enforce_cache_lru(limit_mb);
            }
            Err(e) => {
                eprintln!("[AUDIO][cache] background cache failed for {stem}: {e}");
            }
        }
    });
}

// ============================================================================
// РУЧНОЙ ВЫБОР ИСТОЧНИКА И `track_overrides.json`
// ============================================================================

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct TrackSourceOverride {
    pub track_id: String,
    pub provider: AudioProvider,
    pub matched_id: String,
    pub matched_title: String,
    pub matched_artist: String,
    pub direct_url: Option<String>,
    pub duration_sec: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct AudioCandidate {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub channel: String,
    pub provider: AudioProvider,
    pub duration_sec: u64,
    pub bitrate_kbps: u32,
    pub score: i32,
    pub stream_url_hint: Option<String>,
}

fn track_overrides_path() -> PathBuf {
    crate::auth::app_data_dir().join("track_overrides.json")
}

fn track_overrides_mem() -> &'static std::sync::RwLock<Option<HashMap<String, TrackSourceOverride>>>
{
    static CACHE: OnceLock<std::sync::RwLock<Option<HashMap<String, TrackSourceOverride>>>> =
        OnceLock::new();
    CACHE.get_or_init(|| std::sync::RwLock::new(None))
}

fn load_track_overrides_map() -> HashMap<String, TrackSourceOverride> {
    if let Ok(guard) = track_overrides_mem().read() {
        if let Some(ref map) = *guard {
            return map.clone();
        }
    }
    let loaded = std::fs::read_to_string(track_overrides_path())
        .ok()
        .and_then(|s| serde_json::from_str::<HashMap<String, TrackSourceOverride>>(&s).ok())
        .unwrap_or_default();
    if let Ok(mut guard) = track_overrides_mem().write() {
        *guard = Some(loaded.clone());
    }
    loaded
}

fn persist_track_overrides_map(map: &HashMap<String, TrackSourceOverride>) -> Result<(), String> {
    let path = track_overrides_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Не удалось создать папку данных: {e}"))?;
    }
    let json = serde_json::to_string_pretty(map)
        .map_err(|e| format!("Ошибка сериализации track_overrides.json: {e}"))?;
    std::fs::write(&path, json)
        .map_err(|e| format!("Ошибка записи track_overrides.json: {e}"))?;
    if let Ok(mut guard) = track_overrides_mem().write() {
        *guard = Some(map.clone());
    }
    Ok(())
}

pub async fn search_unreleased_youtube(query: &str, limit: usize) -> Vec<crate::spotify::Track> {
    let cands = search_youtube_candidates(query).await;
    let mut out = Vec::new();
    for c in cands {
        if out.len() >= limit {
            break;
        }
        if c.id.len() != 11 {
            continue;
        }
        let Some(dur_s) = c.duration_sec else {
            continue;
        };
        if dur_s < 40 || dur_s > 720 {
            continue;
        }
        let title_lc = c.title.to_lowercase();
        if title_lc.contains("reaction")
            || title_lc.contains("реакция")
            || title_lc.contains("interview")
            || title_lc.contains("интервью")
            || title_lc.contains("type beat")
            || title_lc.contains("karaoke")
        {
            continue;
        }
        out.push(crate::spotify::Track {
            id: format!("yt_unrel:{}", c.id),
            title: c.title,
            artist: if c.artist_or_channel.is_empty() {
                "YouTube".to_string()
            } else {
                c.artist_or_channel
            },
            artist_id: String::new(),
            album_id: String::new(),
            album_name: "YouTube • Анрелиз".to_string(),
            cover_url: format!("https://i.ytimg.com/vi/{}/hqdefault.jpg", c.id),
            duration_ms: dur_s * 1000,
        });
    }
    out
}

fn evict_track_caches_sync(track_id: &str) {
    let clean_id = track_id.trim();
    if clean_id.is_empty() {
        return;
    }
    let mem_key = format!("track_id:{clean_id}");

    // 1. Удаляем из memory_cache()
    let mut evicted_mem = false;
    for _ in 0..8 {
        if let Ok(mut guard) = memory_cache().try_write() {
            guard.remove(&mem_key);
            evicted_mem = true;
            break;
        }
        std::thread::yield_now();
    }
    if !evicted_mem {
        if let Ok(handle) = tokio::runtime::Handle::try_current() {
            let k = mem_key;
            handle.spawn(async move {
                memory_cache().write().await.remove(&k);
            });
        }
    }

    // 2. Удаляем из disk_cache_mem() и match_cache.json
    let mut evicted_disk_mem = false;
    for _ in 0..8 {
        if let Ok(mut guard) = disk_cache_mem().try_write() {
            if let Some(map) = guard.as_mut() {
                map.remove(clean_id);
            }
            evicted_disk_mem = true;
            break;
        }
        std::thread::yield_now();
    }
    if !evicted_disk_mem {
        if let Ok(handle) = tokio::runtime::Handle::try_current() {
            let cid = clean_id.to_string();
            handle.spawn(async move {
                if let Some(map) = disk_cache_mem().write().await.as_mut() {
                    map.remove(&cid);
                }
            });
        }
    }
    if let Some(path) = disk_cache_path() {
        if let Ok(raw) = std::fs::read_to_string(&path) {
            if let Ok(mut map) = serde_json::from_str::<HashMap<String, DiskMatchEntry>>(&raw) {
                if map.remove(clean_id).is_some() {
                    if let Ok(json) = serde_json::to_string(&map) {
                        let _ = std::fs::write(&path, json);
                    }
                }
            }
        }
    }

    // 3. Удаляем офлайн-файл cache/audio/{safe_id}.m4a (и временный .tmp)
    let audio_path = cached_audio_path(clean_id);
    if audio_path.exists() {
        let _ = std::fs::remove_file(&audio_path);
    }
    let tmp_path = audio_cache_dir().join(format!("{}.m4a.tmp", sanitize_cache_id(clean_id)));
    if tmp_path.exists() {
        let _ = std::fs::remove_file(&tmp_path);
    }
    if let Ok(mut pmap) = proxy_stream_map().try_write() {
        pmap.retain(|_, v| match v {
            ProxyStreamTarget::LocalFile { path, .. } => path != &audio_path,
            _ => true,
        });
    }
}

pub fn invalidate_track_cache(track_id: &str) {
    evict_track_caches_sync(track_id);
}

pub fn get_track_override(track_id: &str) -> Option<TrackSourceOverride> {
    let clean_id = track_id.trim();
    if clean_id.is_empty() {
        return None;
    }
    let key = provider_track_key(clean_id);
    let map = load_track_overrides_map();
    map.get(&key)
        .or_else(|| map.get(clean_id))
        .cloned()
}

pub fn set_track_override(mut ovr: TrackSourceOverride) -> Result<(), String> {
    let clean_id = ovr.track_id.trim().to_string();
    if clean_id.is_empty() {
        return Err("Пустой track_id для переопределения источника".to_string());
    }
    let key = provider_track_key(&clean_id);
    ovr.track_id = key.clone();
    let mut map = load_track_overrides_map();
    map.remove(&clean_id);
    map.insert(key, ovr);
    persist_track_overrides_map(&map)?;
    evict_track_caches_sync(&clean_id);
    Ok(())
}

pub fn clear_track_override(track_id: &str) -> Result<(), String> {
    let clean_id = track_id.trim();
    if clean_id.is_empty() {
        return Ok(());
    }
    let key = provider_track_key(clean_id);
    let mut map = load_track_overrides_map();
    let removed = map.remove(&key).is_some() | map.remove(clean_id).is_some();
    if removed {
        persist_track_overrides_map(&map)?;
    }
    evict_track_caches_sync(clean_id);
    Ok(())
}

async fn fetch_jiosaavn_raw_candidates(artist: &str, title: &str) -> Vec<MatchCandidate> {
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
                return cands;
            }
            Ok(Some(_)) => {}
            Ok(None) | Err(_) => {
                set.abort_all();
                break;
            }
        }
    }
    Vec::new()
}

async fn resolve_pinned_override(
    ovr: &TrackSourceOverride,
    artist: &str,
    title: &str,
    expected_duration_sec: u64,
) -> Option<SourcedTrack> {
    let dur = if ovr.duration_sec > 0 {
        ovr.duration_sec
    } else {
        expected_duration_sec
    };
    match ovr.provider {
        AudioProvider::JioSaavn => {
            if let Some(ref raw_url) = ovr.direct_url {
                if !raw_url.is_empty() && validate_stream_url(raw_url, WEB_UA).await {
                    if let Some(proxy_url) =
                        register_proxy_stream(raw_url.clone(), WEB_UA.to_string()).await
                    {
                        return Some(SourcedTrack {
                            track_id: ovr.track_id.clone(),
                            stream_url: proxy_url,
                            fallback_urls: Vec::new(),
                            provider: AudioProvider::JioSaavn.as_str().to_string(),
                            matched_id: ovr.matched_id.clone(),
                            matched_title: ovr.matched_title.clone(),
                            matched_artist: ovr.matched_artist.clone(),
                            duration_sec: dur,
                            score: 999,
                        });
                    }
                }
            }
            let q_artist = if ovr.matched_artist.trim().is_empty() {
                artist
            } else {
                &ovr.matched_artist
            };
            let q_title = if ovr.matched_title.trim().is_empty() {
                title
            } else {
                &ovr.matched_title
            };
            let jio_cands = fetch_jiosaavn_raw_candidates(q_artist, q_title).await;
            let chosen = jio_cands
                .iter()
                .find(|c| c.id == ovr.matched_id && c.direct_url.is_some())
                .cloned()
                .or_else(|| {
                    let (accepted, _) =
                        evaluate_and_rank(jio_cands, dur, q_artist, q_title, 100);
                    accepted.into_iter().next().map(|(c, _)| c)
                });
            if let Some(cand) = chosen {
                if let Some(raw_url) = cand.direct_url {
                    if let Some(proxy_url) =
                        register_proxy_stream(raw_url, cand.user_agent).await
                    {
                        return Some(SourcedTrack {
                            track_id: ovr.track_id.clone(),
                            stream_url: proxy_url,
                            fallback_urls: Vec::new(),
                            provider: AudioProvider::JioSaavn.as_str().to_string(),
                            matched_id: cand.id,
                            matched_title: cand.title,
                            matched_artist: cand.artist_or_channel,
                            duration_sec: cand.duration_sec.unwrap_or(dur),
                            score: 999,
                        });
                    }
                }
            }
            None
        }
        AudioProvider::YtDlp
        | AudioProvider::InnerTube
        | AudioProvider::Piped
        | AudioProvider::Invidious => {
            if ovr.matched_id.trim().is_empty() {
                return None;
            }
            let resolved = match resolve_stream_from_visionos(&ovr.matched_id).await {
                Some(v) => Some(v),
                None => extract_yt_audio_stream_fallback(&ovr.matched_id).await,
            };
            let (raw_url, ua, prov) = resolved?;
            let proxy_url = register_proxy_stream(raw_url, ua).await?;
            Some(SourcedTrack {
                track_id: ovr.track_id.clone(),
                stream_url: proxy_url,
                fallback_urls: Vec::new(),
                provider: prov.as_str().to_string(),
                matched_id: ovr.matched_id.clone(),
                matched_title: ovr.matched_title.clone(),
                matched_artist: ovr.matched_artist.clone(),
                duration_sec: dur,
                score: 999,
            })
        }
        AudioProvider::SoundCloud => {
            if let Some((proxy_url, mt, ma, mdur)) =
                crate::soundcloud::resolve_by_id(&ovr.matched_id, artist, title).await
            {
                return Some(SourcedTrack {
                    track_id: ovr.track_id.clone(),
                    stream_url: proxy_url,
                    fallback_urls: Vec::new(),
                    provider: AudioProvider::SoundCloud.as_str().to_string(),
                    matched_id: ovr.matched_id.clone(),
                    matched_title: mt,
                    matched_artist: ma,
                    duration_sec: if mdur > 0 { mdur } else { dur },
                    score: 999,
                });
            }
            None
        }
        AudioProvider::Yandex => {
            if let Some((ym_direct, _)) = crate::yandex::resolve_direct_audio_url(&ovr.matched_id).await {
                if validate_stream_url(&ym_direct, WEB_UA).await {
                    let proxy_opt = register_proxy_stream(ym_direct.clone(), WEB_UA.to_string()).await;
                    let (primary, fallbacks) = select_direct_or_proxy(ym_direct, proxy_opt);
                    return Some(SourcedTrack {
                        track_id: ovr.track_id.clone(),
                        stream_url: primary,
                        fallback_urls: fallbacks,
                        provider: AudioProvider::Yandex.as_str().to_string(),
                        matched_id: ovr.matched_id.clone(),
                        matched_title: title.to_string(),
                        matched_artist: artist.to_string(),
                        duration_sec: dur,
                        score: 999,
                    });
                }
            }
            None
        }
        AudioProvider::Cached => None,
    }
}

fn parse_jiosaavn_bitrate(quality_tag: &str) -> u32 {
    if quality_tag.contains("320") {
        320
    } else if quality_tag.contains("160") {
        160
    } else if quality_tag.contains("96") {
        96
    } else {
        320
    }
}

pub async fn search_audio_candidates(
    artist: &str,
    title: &str,
    duration_ms: u64,
) -> Vec<AudioCandidate> {
    let expected_duration_sec = duration_ms / 1000;
    let primary_artist = crate::artist::primary_artist_name(artist);
    let clean_title = crate::lyrics::clean_track_title(title);
    let ytm_q = format!("{primary_artist} {clean_title}");
    let yt_q = format!("{primary_artist} - {clean_title}");

    enum SearchBatch {
        JioSaavn(Vec<(MatchCandidate, i32)>),
        Ytm(Vec<MatchCandidate>),
        Yt(Vec<MatchCandidate>),
        SoundCloud(Vec<crate::soundcloud::ScTrack>),
    }

    let mut set = JoinSet::new();
    {
        let a = artist.to_string();
        let t = title.to_string();
        set.spawn(async move {
            let res = resolve_from_jiosaavn(&a, &t, expected_duration_sec)
                .await
                .unwrap_or_default();
            SearchBatch::JioSaavn(res)
        });
    }
    {
        let q = ytm_q.clone();
        set.spawn(async move { SearchBatch::Ytm(search_ytm_songs(&q).await) });
    }
    {
        let q = yt_q;
        set.spawn(async move { SearchBatch::Yt(search_youtube_candidates(&q).await) });
    }
    {
        let q = ytm_q;
        set.spawn(async move {
            SearchBatch::SoundCloud(crate::soundcloud::search_tracks(&q, 5).await)
        });
    }

    let mut jio_raw: Vec<(MatchCandidate, i32)> = Vec::new();
    let mut yt_raw: Vec<MatchCandidate> = Vec::new();
    let mut sc_raw: Vec<crate::soundcloud::ScTrack> = Vec::new();

    let deadline = tokio::time::Instant::now() + Duration::from_secs(4);
    while tokio::time::Instant::now() < deadline {
        let rem = deadline.saturating_duration_since(tokio::time::Instant::now());
        match tokio::time::timeout(rem, set.join_next()).await {
            Ok(Some(Ok(SearchBatch::JioSaavn(v)))) => jio_raw.extend(v),
            Ok(Some(Ok(SearchBatch::Ytm(v)))) => yt_raw.extend(v),
            Ok(Some(Ok(SearchBatch::Yt(v)))) => yt_raw.extend(v),
            Ok(Some(Ok(SearchBatch::SoundCloud(v)))) => sc_raw.extend(v),
            Ok(Some(Err(_))) => {}
            Ok(None) | Err(_) => {
                set.abort_all();
                break;
            }
        }
    }

    let mut dedup: HashMap<(AudioProvider, String), AudioCandidate> = HashMap::new();

    for (cand, sc) in jio_raw {
        if cand.id.trim().is_empty() || cand.direct_url.is_none() {
            continue;
        }
        let item = AudioCandidate {
            id: cand.id.clone(),
            title: cand.title,
            artist: cand.artist_or_channel.clone(),
            channel: cand.artist_or_channel,
            provider: AudioProvider::JioSaavn,
            duration_sec: cand.duration_sec.unwrap_or(expected_duration_sec),
            bitrate_kbps: parse_jiosaavn_bitrate(&cand.quality_tag),
            score: sc,
            stream_url_hint: cand.direct_url,
        };
        let key = (AudioProvider::JioSaavn, cand.id);
        dedup
            .entry(key)
            .and_modify(|existing| {
                if item.score > existing.score {
                    *existing = item.clone();
                }
            })
            .or_insert(item);
    }

    for cand in yt_raw {
        if cand.id.trim().is_empty() {
            continue;
        }
        let Some(dur) = cand.duration_sec else {
            continue;
        };
        let sc = match score_candidate(&cand, expected_duration_sec, artist, title) {
            Ok(s) => s,
            Err("no_duration_or_live" | "short_teaser" | "karaoke_or_tribute" | "no_title_match") => {
                continue;
            }
            Err(_) => {
                if cand.is_ytm_song {
                    -200
                } else {
                    -240
                }
            }
        };
        let clean_artist = cand
            .artist_or_channel
            .strip_suffix(" - Topic")
            .or_else(|| cand.artist_or_channel.strip_suffix("- Topic"))
            .unwrap_or(&cand.artist_or_channel)
            .trim()
            .to_string();
        let item = AudioCandidate {
            id: cand.id.clone(),
            title: cand.title,
            artist: if clean_artist.is_empty() {
                cand.artist_or_channel.clone()
            } else {
                clean_artist
            },
            channel: cand.artist_or_channel,
            provider: AudioProvider::InnerTube,
            duration_sec: dur,
            bitrate_kbps: 128,
            score: sc,
            stream_url_hint: None,
        };
        let key = (AudioProvider::InnerTube, cand.id);
        dedup
            .entry(key)
            .and_modify(|existing| {
                if item.score > existing.score {
                    *existing = item.clone();
                }
            })
            .or_insert(item);
    }

    for sc_tr in sc_raw {
        if sc_tr.id.trim().is_empty() {
            continue;
        }
        let dur = sc_tr.duration_ms / 1000;
        let item = AudioCandidate {
            id: sc_tr.id.clone(),
            title: sc_tr.title,
            artist: sc_tr.artist.clone(),
            channel: sc_tr.artist,
            provider: AudioProvider::SoundCloud,
            duration_sec: dur,
            bitrate_kbps: if sc_tr.is_progressive { 128 } else { 160 },
            score: 120,
            stream_url_hint: Some(sc_tr.permalink_url),
        };
        dedup.entry((AudioProvider::SoundCloud, sc_tr.id)).or_insert(item);
    }

    fn cmp_cand(a: &AudioCandidate, b: &AudioCandidate) -> std::cmp::Ordering {
        b.score
            .cmp(&a.score)
            .then_with(|| b.bitrate_kbps.cmp(&a.bitrate_kbps))
            .then_with(|| a.id.cmp(&b.id))
    }

    let mut jio_list: Vec<AudioCandidate> = Vec::new();
    let mut yt_list: Vec<AudioCandidate> = Vec::new();
    for c in dedup.into_values() {
        if c.provider == AudioProvider::JioSaavn {
            jio_list.push(c);
        } else {
            yt_list.push(c);
        }
    }
    jio_list.sort_by(cmp_cand);
    yt_list.sort_by(cmp_cand);

    let mut selected: Vec<AudioCandidate> = Vec::with_capacity(8);
    let jio_take = jio_list.len().min(3);
    let yt_take = yt_list.len().min(5);
    selected.extend(jio_list.drain(..jio_take));
    selected.extend(yt_list.drain(..yt_take));

    if selected.len() < 8 {
        let mut leftovers = Vec::with_capacity(jio_list.len() + yt_list.len());
        leftovers.extend(jio_list);
        leftovers.extend(yt_list);
        leftovers.sort_by(cmp_cand);
        let need = 8 - selected.len();
        selected.extend(leftovers.into_iter().take(need));
    }

    selected.sort_by(cmp_cand);
    selected.truncate(8);
    selected
}

pub async fn resolve_override_candidate(
    track_id: &str,
    cand: &AudioCandidate,
) -> Result<SourcedTrack, String> {
    let clean_id = track_id.trim();
    if cand.id.trim().is_empty() {
        return Err("Пустой идентификатор кандидата".to_string());
    }

    let (proxy_url, resolved_prov, override_direct_url) = match cand.provider {
        AudioProvider::JioSaavn => {
            let mut direct = cand
                .stream_url_hint
                .as_deref()
                .map(str::trim)
                .filter(|u| u.starts_with("http"))
                .map(ToString::to_string);
            if direct.is_none() {
                let raw_cands = fetch_jiosaavn_raw_candidates(&cand.artist, &cand.title).await;
                direct = raw_cands
                    .into_iter()
                    .find(|c| c.id == cand.id)
                    .and_then(|c| c.direct_url);
            }
            let raw_url = direct
                .ok_or_else(|| "Не удалось получить прямую ссылку JioSaavn".to_string())?;
            let proxy = register_proxy_stream(raw_url.clone(), WEB_UA.to_string())
                .await
                .ok_or_else(|| "Не удалось зарегистрировать аудиопоток в прокси".to_string())?;
            (proxy, AudioProvider::JioSaavn, Some(raw_url))
        }
        AudioProvider::YtDlp
        | AudioProvider::InnerTube
        | AudioProvider::Piped
        | AudioProvider::Invidious => {
            let resolved = match resolve_stream_from_visionos(&cand.id).await {
                Some(v) => Some(v),
                None => extract_yt_audio_stream_fallback(&cand.id).await,
            };
            let (raw_url, ua, prov) = resolved.ok_or_else(|| {
                format!("Не удалось извлечь YouTube аудиопоток для {}", cand.id)
            })?;
            let proxy = register_proxy_stream(raw_url, ua)
                .await
                .ok_or_else(|| "Не удалось зарегистрировать аудиопоток в прокси".to_string())?;
            (proxy, prov, None)
        }
        AudioProvider::SoundCloud => {
            let (proxy, _, _, _) =
                crate::soundcloud::resolve_by_id(&cand.id, &cand.artist, &cand.title)
                    .await
                    .ok_or_else(|| "Не удалось получить аудиопоток SoundCloud".to_string())?;
            (proxy, AudioProvider::SoundCloud, cand.stream_url_hint.clone())
        }
        AudioProvider::Yandex => {
            let (ym_direct, _) = crate::yandex::resolve_direct_audio_url(&cand.id)
                .await
                .ok_or_else(|| "Не удалось получить прямой аудиопоток Яндекс Музыки".to_string())?;
            let proxy_opt = register_proxy_stream(ym_direct.clone(), WEB_UA.to_string()).await;
            let (primary, _) = select_direct_or_proxy(ym_direct.clone(), proxy_opt);
            (primary, AudioProvider::Yandex, Some(ym_direct))
        }
        AudioProvider::Cached => {
            let path = cached_audio_path(if clean_id.is_empty() {
                &cand.id
            } else {
                clean_id
            });
            if !path.exists() {
                return Err("Локальный кэш-файл не найден".to_string());
            }
            let proxy = register_file_stream(path, "audio/mp4").await?;
            (proxy, AudioProvider::Cached, None)
        }
    };

    let matched_artist = if !cand.artist.trim().is_empty() {
        cand.artist.clone()
    } else {
        cand.channel.clone()
    };

    let sourced = attach_track_id_to_sourced(
        SourcedTrack {
            track_id: clean_id.to_string(),
            stream_url: proxy_url,
            fallback_urls: Vec::new(),
            provider: resolved_prov.as_str().to_string(),
            matched_id: cand.id.clone(),
            matched_title: cand.title.clone(),
            matched_artist: matched_artist.clone(),
            duration_sec: cand.duration_sec,
            score: cand.score,
        },
        clean_id,
    );

    if !clean_id.is_empty() && cand.provider != AudioProvider::Cached {
        let ovr = TrackSourceOverride {
            track_id: clean_id.to_string(),
            provider: resolved_prov,
            matched_id: cand.id.clone(),
            matched_title: cand.title.clone(),
            matched_artist,
            direct_url: override_direct_url,
            duration_sec: cand.duration_sec,
        };
        set_track_override(ovr)?;
        let cache_key = format!("track_id:{}", provider_track_key(clean_id));
        memory_cache()
            .write()
            .await
            .insert(cache_key, (sourced.clone(), Instant::now()));
    }

    Ok(sourced)
}

// ============================================================================
// ГЛАВНЫЙ РЕЗОЛВЕР `SourcedTrack::resolve` (ПАРАЛЛЕЛЬНАЯ ГОНКА < 1–1.5 СЕК)
// ============================================================================

const PER_SOURCE_RESOLVE_TIMEOUT: Duration = Duration::from_secs(4);

pub async fn resolve_audio_url(
    track_id: &str,
    artist: &str,
    title: &str,
    duration_ms: u64,
) -> Result<SourcedTrack, String> {
    let sourced = resolve_audio_url_inner(track_id, artist, title, duration_ms).await?;
    let sourced = refresh_sourced_proxy_urls(sourced).await;
    Ok(attach_track_id_to_sourced(sourced, track_id))
}

async fn resolve_audio_url_inner(
    track_id: &str,
    artist: &str,
    title: &str,
    duration_ms: u64,
) -> Result<SourcedTrack, String> {
    let t_total = Instant::now();
    let expected_duration_sec = duration_ms / 1000;

    // Кэш строго по spotify_track_id!
    let clean_id = track_id.trim();

    // 0.0. Локальные аудиофайлы пользователя (MP3 / FLAC / WAV / M4A / OGG) — 0 мс, ноль сети!
    if crate::local_files::is_local_track_id(clean_id) {
        let Some((path, mime)) = crate::local_files::resolve_local_file_path(clean_id) else {
            return Err("Локальный файл не найден на диске. Пересканируй папку в Настройках.".into());
        };
        let stream_url = register_file_stream(path, mime).await?;
        return Ok(SourcedTrack {
            track_id: clean_id.to_string(),
            stream_url,
            fallback_urls: Vec::new(),
            provider: "Local File".to_string(),
            matched_id: clean_id.to_string(),
            matched_title: title.to_string(),
            matched_artist: artist.to_string(),
            duration_sec: expected_duration_sec,
            score: 1000,
        });
    }

    let cache_key = if !clean_id.is_empty() {
        Some(format!("track_id:{}", provider_track_key(clean_id)))
    } else {
        None
    };

    // 0. Офлайн дисковый кэш (cache/audio/sp_{id}.m4a или ym_{id}.m4a) — 0 мс, ноль сети!
    if !clean_id.is_empty() {
        if let Some(local_path) = existing_cached_audio_path(clean_id) {
            touch_file_mtime(&local_path);
            if let Ok(stream_url) = register_file_stream(local_path, "audio/mp4").await {
                let sourced = SourcedTrack {
                    track_id: clean_id.to_string(),
                    stream_url,
                    fallback_urls: Vec::new(),
                    provider: AudioProvider::Cached.as_str().to_string(),
                    matched_id: clean_id.to_string(),
                    matched_title: title.to_string(),
                    matched_artist: artist.to_string(),
                    duration_sec: expected_duration_sec,
                    score: 1000,
                };
                eprintln!(
                    "[AUDIO] resolved in {} ms via {} (offline_disk) | \"{artist} - {title}\" -> id={}",
                    t_total.elapsed().as_millis(),
                    sourced.provider,
                    sourced.matched_id
                );
                return Ok(sourced);
            }
        }
    }

    // 0.2. Прямые анрелиз-треки SoundCloud (`sc:{id}`) и YouTube (`yt_unrel:{vid}`)
    if let Some(sc_id) = clean_id.strip_prefix("sc:") {
        if let Some((proxy_url, mt, ma, mdur)) =
            crate::soundcloud::resolve_by_id(sc_id, artist, title).await
        {
            let sourced = SourcedTrack {
                track_id: clean_id.to_string(),
                stream_url: proxy_url,
                fallback_urls: Vec::new(),
                provider: AudioProvider::SoundCloud.as_str().to_string(),
                matched_id: sc_id.to_string(),
                matched_title: mt,
                matched_artist: ma,
                duration_sec: if mdur > 0 { mdur } else { expected_duration_sec },
                score: 950,
            };
            if let Some(ref key) = cache_key {
                memory_cache()
                    .write()
                    .await
                    .insert(key.clone(), (sourced.clone(), Instant::now()));
            }
            return Ok(sourced);
        }
    }
    if let Some(vid) = clean_id.strip_prefix("yt_unrel:") {
        let resolved = match resolve_stream_from_visionos(vid).await {
            Some(v) => Some(v),
            None => extract_yt_audio_stream_fallback(vid).await,
        };
        if let Some((raw_url, ua, prov)) = resolved {
            if let Some(proxy_url) = register_proxy_stream(raw_url, ua).await {
                let sourced = SourcedTrack {
                    track_id: clean_id.to_string(),
                    stream_url: proxy_url,
                    fallback_urls: Vec::new(),
                    provider: prov.as_str().to_string(),
                    matched_id: vid.to_string(),
                    matched_title: title.to_string(),
                    matched_artist: artist.to_string(),
                    duration_sec: expected_duration_sec,
                    score: 950,
                };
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

    // 0.5. Пользовательское переопределение источника (`track_overrides.json`)
    if !clean_id.is_empty() {
        if let Some(ovr) = get_track_override(clean_id) {
            if let Some(ref key) = cache_key {
                if let Some((cached, ts)) = memory_cache().read().await.get(key).cloned() {
                    let ttl = if cached.provider == AudioProvider::Yandex.as_str() {
                        YANDEX_CACHE_TTL
                    } else {
                        MEMORY_CACHE_TTL
                    };
                    if ts.elapsed() < ttl && cached.matched_id == ovr.matched_id {
                        eprintln!(
                            "[AUDIO] resolved in {} ms via {} (override_mem_cache) | \"{artist} - {title}\" -> id={}",
                            t_total.elapsed().as_millis(),
                            cached.provider,
                            cached.matched_id
                        );
                        return Ok(cached);
                    }
                }
            }
            if let Some(sourced) = tokio::time::timeout(
                PER_SOURCE_RESOLVE_TIMEOUT,
                resolve_pinned_override(&ovr, artist, title, expected_duration_sec),
            )
            .await
            .ok()
            .flatten()
            {
                eprintln!(
                    "[AUDIO] resolved in {} ms via {} (pinned_override) | \"{artist} - {title}\" -> id={}",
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
            eprintln!(
                "[AUDIO][override] pinned override {:?}:{} unavailable, falling back to auto-resolve",
                ovr.provider, ovr.matched_id
            );
        }
    }

    let mut ym_diag: Option<String> = None;

    // 1. Мгновенный кэш в памяти (0 мс; для Яндекса TTL ограничен 6 минутами из-за протухания подписи)
    if let Some(ref key) = cache_key {
        if let Some((cached, ts)) = memory_cache().read().await.get(key).cloned() {
            let is_ym = cached.provider == AudioProvider::Yandex.as_str();
            let ttl = if is_ym {
                YANDEX_CACHE_TTL
            } else {
                MEMORY_CACHE_TTL
            };
            if ts.elapsed() < ttl {
                eprintln!(
                    "[AUDIO] resolved in {} ms via {} (mem_cache) | \"{artist} - {title}\" -> id={}",
                    t_total.elapsed().as_millis(),
                    cached.provider,
                    cached.matched_id
                );
                return Ok(cached);
            } else if is_ym {
                eprintln!("[AUDIO][YM] cached Yandex URL expired (>6m), refreshing track_id=\"{clean_id}\"");
                ym_diag = Some("expired".to_string());
                memory_cache().write().await.remove(key);
            }
        }
    }

    // 2. Дисковый кэш сопоставлений (с обязательной pre-flight проверкой; Яндекс в disk_cache не берём)
    if !clean_id.is_empty() {
        let disk = load_disk_cache().await;
        if let Some(entry) = disk.get(clean_id).cloned() {
            let age = now_unix_secs().saturating_sub(entry.cached_at_unix);
            if entry.provider != AudioProvider::Yandex
                && entry.schema_ver == DISK_CACHE_SCHEMA_VER
                && age < DISK_URL_TTL_SECS
            {
                if let Ok(_ct) = preflight_audio_url(&entry.audio_url, &entry.user_agent).await {
                    let proxy_opt =
                        register_proxy_stream(entry.audio_url.clone(), entry.user_agent.clone())
                            .await;
                    let (primary_url, fallbacks) =
                        select_direct_or_proxy(entry.audio_url.clone(), proxy_opt);
                    let sourced = SourcedTrack {
                        track_id: clean_id.to_string(),
                        stream_url: primary_url,
                        fallback_urls: fallbacks,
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
                } else {
                    eprintln!(
                        "[AUDIO][disk_cache] stale URL failed preflight for track_id=\"{clean_id}\", refreshing..."
                    );
                }
            }
            if entry.schema_ver >= 2
                && matches!(
                    entry.provider,
                    AudioProvider::YtDlp
                        | AudioProvider::InnerTube
                        | AudioProvider::Piped
                        | AudioProvider::Invidious
                )
                && entry.matched_id.len() == 11
            {
                // URL истёк, но video_id известен -> быстрое обновление через VISIONOS (<=3.5с);
                // при таймауте/сбое на LTE сразу идём в параллельную гонку SoundCloud + JioSaavn + YT.
                let t_ref = Instant::now();
                let refreshed = tokio::time::timeout(
                    Duration::from_millis(3500),
                    resolve_stream_from_visionos(&entry.matched_id),
                )
                .await
                .ok()
                .flatten();
                if let Some((fresh_url, ua, prov)) = refreshed {
                    if let Some(proxy_url) = register_proxy_stream(fresh_url.clone(), ua.clone()).await {
                        let sourced = SourcedTrack {
                            track_id: clean_id.to_string(),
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

    // 2.5. В режиме ActiveProvider::Yandex для треков `ym:` сначала быстро пробуем прямой аудиопоток Яндекса
    // (жёсткий таймаут 3.5с + обязательный pre-flight `audio/mpeg` / `audio/mp4`, кэш не дольше 6 мин).
    if clean_id.starts_with("ym:") {
        let ym_try = tokio::time::timeout(Duration::from_millis(3500), async {
            let Some((ym_direct_url, _mime)) =
                crate::yandex::resolve_direct_audio_url(clean_id).await
            else {
                return Err("unavail".to_string());
            };
            match preflight_audio_url(&ym_direct_url, WEB_UA).await {
                Ok(_ct) => {
                    let proxy_opt =
                        register_proxy_stream(ym_direct_url.clone(), WEB_UA.to_string()).await;
                    let (primary_url, fallbacks) = select_direct_or_proxy(ym_direct_url, proxy_opt);
                    Ok((primary_url, fallbacks))
                }
                Err(e) => {
                    if e == "403" || e == "410" {
                        Err("expired".to_string())
                    } else {
                        Err(e)
                    }
                }
            }
        })
        .await;
        match ym_try {
            Ok(Ok((primary_url, fallbacks))) => {
                let sourced = SourcedTrack {
                    track_id: clean_id.to_string(),
                    stream_url: primary_url,
                    fallback_urls: fallbacks,
                    provider: AudioProvider::Yandex.as_str().to_string(),
                    matched_id: clean_id.to_string(),
                    matched_title: title.to_string(),
                    matched_artist: artist.to_string(),
                    duration_sec: expected_duration_sec,
                    score: 1000,
                };
                eprintln!(
                    "[AUDIO] resolved in {} ms via Yandex Direct | \"{artist} - {title}\" -> id={clean_id}",
                    t_total.elapsed().as_millis()
                );
                if let Some(ref key) = cache_key {
                    memory_cache()
                        .write()
                        .await
                        .insert(key.clone(), (sourced.clone(), Instant::now()));
                }
                return Ok(sourced);
            }
            Ok(Err(e)) => {
                eprintln!("[AUDIO][YM] direct stream skipped ({e}) for track_id=\"{clean_id}\"");
                ym_diag = Some(e);
            }
            Err(_) => {
                eprintln!("[AUDIO][YM] direct stream timeout for track_id=\"{clean_id}\"");
                ym_diag = Some("timeout".to_string());
            }
        }
    }

    // ------------------------------------------------------------------------
    // 3-СТОРОННЯЯ ПАРАЛЛЕЛЬНАЯ ГОНКА: JioSaavn vs SoundCloud vs YouTube InnerTube
    // Per-source таймауты 3.5–4с (YT: поиск до 3.2с + плеер до 4с -> внешний потолок 8с)
    // и общий дедлайн гонки 8.2с, чтобы недоступный источник на LTE не сжигал весь 15с бюджет.
    // ------------------------------------------------------------------------
    let mut race = JoinSet::new();
    {
        let a = artist.to_string();
        let t = title.to_string();
        race.spawn(async move {
            tokio::time::timeout(
                PER_SOURCE_RESOLVE_TIMEOUT,
                race_jiosaavn_fast(a, t, expected_duration_sec),
            )
            .await
            .unwrap_or_else(|_| ParallelRaceOutcome::Miss("JS", "timeout".to_string()))
        });
    }
    {
        let a = artist.to_string();
        let t = title.to_string();
        race.spawn(async move {
            tokio::time::timeout(
                PER_SOURCE_RESOLVE_TIMEOUT,
                race_soundcloud_fast(a, t, expected_duration_sec),
            )
            .await
            .unwrap_or_else(|_| ParallelRaceOutcome::Miss("SC", "timeout".to_string()))
        });
    }
    {
        let a = artist.to_string();
        let t = title.to_string();
        race.spawn(async move {
            tokio::time::timeout(
                Duration::from_secs(8),
                race_youtube_visionos_fast(a, t, expected_duration_sec),
            )
            .await
            .unwrap_or_else(|_| ParallelRaceOutcome::Miss("YT", "timeout".to_string()))
        });
    }

    let mut fallback_yt_cands: Vec<(MatchCandidate, i32)> = Vec::new();
    let mut sc_diag = "0".to_string();
    let mut yt_diag = "0".to_string();
    let mut js_diag = "0".to_string();

    let race_deadline = tokio::time::Instant::now() + Duration::from_millis(8200);
    while tokio::time::Instant::now() < race_deadline {
        let rem = race_deadline.saturating_duration_since(tokio::time::Instant::now());
        let joined = match tokio::time::timeout(rem, race.join_next()).await {
            Ok(Some(res)) => res,
            Ok(None) => break,
            Err(_) => {
                race.abort_all();
                break;
            }
        };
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
                if !clean_id.is_empty() && !win.raw_url.is_empty() {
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
            Ok(ParallelRaceOutcome::YtCandidatesOnly(cands, reason)) => {
                fallback_yt_cands = cands;
                yt_diag = reason;
            }
            Ok(ParallelRaceOutcome::Miss(tag, reason)) => match tag {
                "SC" => sc_diag = reason,
                "YT" => yt_diag = reason,
                "JS" => js_diag = reason,
                _ => {}
            },
            Err(_) => {}
        }
    }
    race.abort_all();

    // ------------------------------------------------------------------------
    // КРАЙНИЙ РЕЗЕРВ (ТОЛЬКО если все 3 быстрых API не справились):
    // Fallback YouTube (Piped / Invidious / yt-dlp) — строго в рамках 4с!
    // ------------------------------------------------------------------------
    let t_fb = Instant::now();
    let mut fb_race = JoinSet::new();
    if !fallback_yt_cands.is_empty() {
        let clean_id_fb = clean_id.to_string();
        fb_race.spawn(async move {
            tokio::time::timeout(Duration::from_secs(4), async move {
                for (cand, sc) in fallback_yt_cands.into_iter().take(2) {
                    if let Some((raw_url, ua, prov)) = extract_yt_audio_stream_fallback(&cand.id).await {
                        if let Some(proxy_url) = register_proxy_stream(raw_url.clone(), ua.clone()).await {
                            let dur = cand.duration_sec.unwrap_or(expected_duration_sec);
                            let sourced = SourcedTrack {
                                track_id: clean_id_fb.clone(),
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
            })
            .await
            .ok()
            .flatten()
        });
    }

    let fb_deadline = tokio::time::Instant::now() + Duration::from_secs(4);
    while tokio::time::Instant::now() < fb_deadline {
        let rem = fb_deadline.saturating_duration_since(tokio::time::Instant::now());
        match tokio::time::timeout(rem, fb_race.join_next()).await {
            Ok(Some(Ok(Some((sourced, disk_opt))))) => {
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
            Ok(Some(_)) => {}
            Ok(None) | Err(_) => {
                fb_race.abort_all();
                break;
            }
        }
    }
    fb_race.abort_all();

    let mut diag_parts: Vec<String> = Vec::new();
    if let Some(ym_err) = ym_diag {
        diag_parts.push(format!("YM {ym_err}"));
    }
    diag_parts.push(format!("YT {yt_diag}"));
    diag_parts.push(format!("SC {sc_diag}"));
    diag_parts.push(format!("JS {js_diag}"));
    let diag = diag_parts.join(" | ");
    set_last_track_diag(clean_id, diag.clone());
    eprintln!(
        "[AUDIO] FAILED in {} ms ({diag}) | track_id=\"{clean_id}\" (\"{artist} - {title}\")",
        t_total.elapsed().as_millis()
    );
    Err(format!(
        "Не удалось найти доступный аудиопоток для «{artist} — {title}» ({diag})."
    ))
}

/// Тихий фоновый предпоиск и кэширование трека (TTL 45 минут) + прогрев первых `256 KB`
/// в локальном прокси `127.0.0.1` (или мгновенное подтверждение дискового файла из кэша),
/// чтобы автопереход (gapless) и скип стартовали за 0 мс без паузы.
pub async fn pre_resolve_track(
    track_id: &str,
    artist: &str,
    title: &str,
    duration_ms: u64,
) -> Option<SourcedTrack> {
    #[cfg_attr(not(target_os = "ios"), allow(unused_mut))]
    let mut sourced = resolve_audio_url(track_id, artist, title, duration_ms)
        .await
        .ok()?;
    if sourced.stream_url.contains("127.0.0.1") {
        let u = sourced.stream_url.clone();
        let _ = tokio::time::timeout(Duration::from_secs(6), warm_proxy_head(&u)).await;
    } else if let Some(proxy_idx) = sourced
        .fallback_urls
        .iter()
        .position(|u| u.contains("127.0.0.1"))
    {
        // На iOS заранее прогреваем 256 KB в локальном прокси даже для прямых HTTPS-потоков (JioSaavn)
        // и поднимаем прогретый локальный URL первым, чтобы автопереход шёл без TLS-хендшейка (0 мс)!
        let proxy_url = sourced.fallback_urls[proxy_idx].clone();
        let warmed = tokio::time::timeout(Duration::from_secs(6), warm_proxy_head(&proxy_url))
            .await
            .unwrap_or(false);
        #[cfg(target_os = "ios")]
        if warmed {
            let prev_direct = std::mem::replace(&mut sourced.stream_url, proxy_url);
            sourced.fallback_urls[proxy_idx] = prev_direct;
        }
        #[cfg(not(target_os = "ios"))]
        let _ = warmed;
    }
    Some(sourced)
}

/// Автоматический ретрай и переключение на следующий источник/кандидат после ошибки HTML5 код 2 / 4:
/// 1. Инвалидирует все кэши (память, match_cache.json, повреждённый локальный .m4a) для `track_id`.
/// 2. Проходит цепочку `JioSaavn` -> `YouTube InnerTube` -> `SoundCloud` -> `yt-dlp / Piped / Invidious`,
///    пропуская уже не сработавшие `(provider, matched_id)`.
pub async fn resolve_audio_url_retry(
    track_id: &str,
    artist: &str,
    title: &str,
    duration_ms: u64,
    exclude_providers: &[String],
    exclude_matched_ids: &[String],
) -> Result<SourcedTrack, String> {
    let sourced = resolve_audio_url_retry_inner(
        track_id,
        artist,
        title,
        duration_ms,
        exclude_providers,
        exclude_matched_ids,
    )
    .await?;
    let sourced = refresh_sourced_proxy_urls(sourced).await;
    Ok(attach_track_id_to_sourced(sourced, track_id))
}

async fn resolve_audio_url_retry_inner(
    track_id: &str,
    artist: &str,
    title: &str,
    duration_ms: u64,
    exclude_providers: &[String],
    exclude_matched_ids: &[String],
) -> Result<SourcedTrack, String> {
    let clean_id = track_id.trim();
    let expected_duration_sec = duration_ms / 1000;
    invalidate_track_cache(clean_id);

    eprintln!(
        "[AUDIO][retry] track_id=\"{clean_id}\" exclude_prov={exclude_providers:?} exclude_ids={exclude_matched_ids:?}"
    );

    let is_excluded_prov = |p: &str| {
        exclude_providers
            .iter()
            .any(|x| x.eq_ignore_ascii_case(p))
    };

    // Для прямых анрелиз-треков пробуем альтернативный способ извлечения (per-source 4с)
    if let Some(sc_id) = clean_id.strip_prefix("sc:") {
        if !is_excluded_prov("SoundCloud") {
            if let Some((proxy_url, mt, ma, mdur)) = tokio::time::timeout(
                PER_SOURCE_RESOLVE_TIMEOUT,
                crate::soundcloud::resolve_by_id(sc_id, artist, title),
            )
            .await
            .ok()
            .flatten()
            {
                return Ok(SourcedTrack {
                    track_id: clean_id.to_string(),
                    stream_url: proxy_url,
                    fallback_urls: Vec::new(),
                    provider: AudioProvider::SoundCloud.as_str().to_string(),
                    matched_id: format!("{sc_id}:retry"),
                    matched_title: mt,
                    matched_artist: ma,
                    duration_sec: if mdur > 0 { mdur } else { expected_duration_sec },
                    score: 900,
                });
            }
        }
        if let Some(proxy_url) = tokio::time::timeout(
            PER_SOURCE_RESOLVE_TIMEOUT,
            crate::soundcloud::resolve_via_ytdlp_scsearch(artist, title),
        )
        .await
        .ok()
        .flatten()
        {
            return Ok(SourcedTrack {
                track_id: clean_id.to_string(),
                stream_url: proxy_url,
                fallback_urls: Vec::new(),
                provider: AudioProvider::YtDlp.as_str().to_string(),
                matched_id: format!("sc_ytdlp:{sc_id}"),
                matched_title: title.to_string(),
                matched_artist: artist.to_string(),
                duration_sec: expected_duration_sec,
                score: 800,
            });
        }
    }
    if let Some(vid) = clean_id.strip_prefix("yt_unrel:") {
        if let Some((raw_url, ua, prov)) = tokio::time::timeout(
            PER_SOURCE_RESOLVE_TIMEOUT,
            extract_yt_audio_stream_fallback(vid),
        )
        .await
        .ok()
        .flatten()
        {
            if let Some(proxy_url) = register_proxy_stream(raw_url, ua).await {
                return Ok(SourcedTrack {
                    track_id: clean_id.to_string(),
                    stream_url: proxy_url,
                    fallback_urls: Vec::new(),
                    provider: prov.as_str().to_string(),
                    matched_id: format!("{vid}:fb"),
                    matched_title: title.to_string(),
                    matched_artist: artist.to_string(),
                    duration_sec: expected_duration_sec,
                    score: 850,
                });
            }
        }
    }

    enum RetryRaceOutcome {
        Ready(SourcedTrack),
        YtCandidatesOnly(Vec<(MatchCandidate, i32)>, String),
        Miss(&'static str, String),
    }

    let mut race = JoinSet::new();
    let excl_ids_owned: Vec<String> = exclude_matched_ids.to_vec();

    // Параллельно опрашиваем все неисключённые источники с per-source таймаутами 3.5–4с,
    // чтобы один мёртвый источник на LTE не сжигал весь бюджет ретрая!
    if clean_id.starts_with("ym:") && !is_excluded_prov("Yandex") {
        let cid = clean_id.to_string();
        let tart = artist.to_string();
        let ttitle = title.to_string();
        race.spawn(async move {
            let res = tokio::time::timeout(Duration::from_millis(3500), async {
                let Some((ym_direct_url, _mime)) =
                    crate::yandex::resolve_direct_audio_url(&cid).await
                else {
                    return Err("unavail".to_string());
                };
                match preflight_audio_url(&ym_direct_url, WEB_UA).await {
                    Ok(_ct) => {
                        let proxy_opt =
                            register_proxy_stream(ym_direct_url.clone(), WEB_UA.to_string()).await;
                        let (primary_url, fallbacks) =
                            select_direct_or_proxy(ym_direct_url, proxy_opt);
                        Ok(SourcedTrack {
                            track_id: cid.clone(),
                            stream_url: primary_url,
                            fallback_urls: fallbacks,
                            provider: AudioProvider::Yandex.as_str().to_string(),
                            matched_id: cid,
                            matched_title: ttitle,
                            matched_artist: tart,
                            duration_sec: expected_duration_sec,
                            score: 1000,
                        })
                    }
                    Err(e) => Err(if e == "403" || e == "410" {
                        "expired".to_string()
                    } else {
                        e
                    }),
                }
            })
            .await;
            match res {
                Ok(Ok(s)) => RetryRaceOutcome::Ready(s),
                Ok(Err(e)) => RetryRaceOutcome::Miss("YM", e),
                Err(_) => RetryRaceOutcome::Miss("YM", "timeout".to_string()),
            }
        });
    }

    if !is_excluded_prov("JioSaavn") {
        let cid = clean_id.to_string();
        let tart = artist.to_string();
        let ttitle = title.to_string();
        let excl = excl_ids_owned.clone();
        race.spawn(async move {
            let res = tokio::time::timeout(PER_SOURCE_RESOLVE_TIMEOUT, async {
                let mut js_err = "0".to_string();
                if let Some(jio_ranked) =
                    resolve_from_jiosaavn(&tart, &ttitle, expected_duration_sec).await
                {
                    for (cand, sc) in jio_ranked.into_iter().take(4) {
                        if !cand.id.is_empty() && excl.iter().any(|x| x == &cand.id) {
                            continue;
                        }
                        if let Some(raw_url) = cand.direct_url {
                            match preflight_audio_url(&raw_url, &cand.user_agent).await {
                                Ok(_ct) => {
                                    let proxy_opt =
                                        register_proxy_stream(raw_url.clone(), cand.user_agent)
                                            .await;
                                    let (primary_url, fallbacks) =
                                        select_direct_or_proxy(raw_url, proxy_opt);
                                    return Ok(SourcedTrack {
                                        track_id: cid,
                                        stream_url: primary_url,
                                        fallback_urls: fallbacks,
                                        provider: AudioProvider::JioSaavn.as_str().to_string(),
                                        matched_id: cand.id,
                                        matched_title: cand.title,
                                        matched_artist: cand.artist_or_channel,
                                        duration_sec: cand
                                            .duration_sec
                                            .unwrap_or(expected_duration_sec),
                                        score: sc,
                                    });
                                }
                                Err(e) => {
                                    js_err = e;
                                }
                            }
                        }
                    }
                }
                Err(js_err)
            })
            .await;
            match res {
                Ok(Ok(s)) => RetryRaceOutcome::Ready(s),
                Ok(Err(e)) => RetryRaceOutcome::Miss("JS", e),
                Err(_) => RetryRaceOutcome::Miss("JS", "timeout".to_string()),
            }
        });
    }

    if !is_excluded_prov("SoundCloud") {
        let cid = clean_id.to_string();
        let tart = artist.to_string();
        let ttitle = title.to_string();
        let excl = excl_ids_owned.clone();
        race.spawn(async move {
            let res = tokio::time::timeout(
                PER_SOURCE_RESOLVE_TIMEOUT,
                resolve_from_soundcloud_diag(&tart, &ttitle, expected_duration_sec),
            )
            .await;
            match res {
                Ok(Ok(sc)) if !(!sc.id.is_empty() && excl.iter().any(|x| x == &sc.id)) => {
                    RetryRaceOutcome::Ready(SourcedTrack {
                        track_id: cid,
                        stream_url: sc.proxy_url,
                        fallback_urls: sc.fallback_urls,
                        provider: AudioProvider::SoundCloud.as_str().to_string(),
                        matched_id: sc.id,
                        matched_title: sc.title,
                        matched_artist: sc.artist,
                        duration_sec: sc.duration_sec,
                        score: sc.score,
                    })
                }
                Ok(Ok(_)) => RetryRaceOutcome::Miss("SC", "skip".to_string()),
                Ok(Err(e)) => RetryRaceOutcome::Miss("SC", e),
                Err(_) => RetryRaceOutcome::Miss("SC", "timeout".to_string()),
            }
        });
    }

    {
        let cid = clean_id.to_string();
        let tart = artist.to_string();
        let ttitle = title.to_string();
        let excl = excl_ids_owned.clone();
        let skip_innertube = is_excluded_prov("InnerTube");
        race.spawn(async move {
            let primary_artist = crate::artist::primary_artist_name(&tart);
            let clean_title = crate::lyrics::clean_track_title(&ttitle);
            let stripped_title = strip_query_noise(&ttitle);
            let q_ytm = format!("{primary_artist} {clean_title}");
            let q_yt = format!("{primary_artist} - {clean_title}");

            let mut yt_ranked = Vec::new();
            if let Ok((ytm_list, yt_list)) = tokio::time::timeout(Duration::from_millis(3500), async {
                tokio::join!(
                    search_ytm_songs(&q_ytm),
                    search_youtube_candidates(&q_yt),
                )
            })
            .await
            {
                let mut all_yt = ytm_list;
                all_yt.extend(yt_list);
                let (r, _) = evaluate_and_rank(all_yt, expected_duration_sec, &tart, &ttitle, -180);
                yt_ranked = r;
            }
            if yt_ranked.is_empty() && normalize_text(&stripped_title) != normalize_text(&clean_title)
            {
                let clean_q = format!("{primary_artist} {stripped_title}");
                if let Ok((fb_ytm, fb_yt)) = tokio::time::timeout(Duration::from_secs(3), async {
                    tokio::join!(
                        search_ytm_songs(&clean_q),
                        search_youtube_candidates(&clean_q),
                    )
                })
                .await
                {
                    let mut fb_all = fb_ytm;
                    fb_all.extend(fb_yt);
                    let (fb_ranked, _) =
                        evaluate_and_rank(fb_all, expected_duration_sec, &tart, &ttitle, -180);
                    yt_ranked = fb_ranked;
                }
            }

            if skip_innertube || yt_ranked.is_empty() {
                let reason = if yt_ranked.is_empty() { "0" } else { "skip" };
                return RetryRaceOutcome::YtCandidatesOnly(yt_ranked, reason.to_string());
            }

            let player_res = tokio::time::timeout(PER_SOURCE_RESOLVE_TIMEOUT, async {
                let mut yt_err = "403".to_string();
                for (cand, sc) in yt_ranked.iter().take(4) {
                    if !cand.id.is_empty() && excl.iter().any(|x| x == &cand.id) {
                        continue;
                    }
                    match extract_yt_innertube_direct(&cand.id).await {
                        Ok((raw_url, ua, prov)) => match preflight_audio_url(&raw_url, &ua).await {
                            Ok(_ct) => {
                                if let Some(proxy_url) = register_proxy_stream(raw_url, ua).await {
                                    return Ok(SourcedTrack {
                                        track_id: cid.clone(),
                                        stream_url: proxy_url,
                                        fallback_urls: Vec::new(),
                                        provider: prov.as_str().to_string(),
                                        matched_id: cand.id.clone(),
                                        matched_title: cand.title.clone(),
                                        matched_artist: cand.artist_or_channel.clone(),
                                        duration_sec: cand
                                            .duration_sec
                                            .unwrap_or(expected_duration_sec),
                                        score: *sc,
                                    });
                                }
                            }
                            Err(e) => yt_err = e,
                        },
                        Err(e) => yt_err = e,
                    }
                }
                Err(yt_err)
            })
            .await;

            match player_res {
                Ok(Ok(s)) => RetryRaceOutcome::Ready(s),
                Ok(Err(e)) => RetryRaceOutcome::YtCandidatesOnly(yt_ranked, e),
                Err(_) => RetryRaceOutcome::YtCandidatesOnly(yt_ranked, "timeout".to_string()),
            }
        });
    }

    let mut diag_parts: Vec<String> = Vec::new();
    let mut yt_ranked_fb: Vec<(MatchCandidate, i32)> = Vec::new();
    let race_deadline = tokio::time::Instant::now() + Duration::from_secs(8);
    while tokio::time::Instant::now() < race_deadline {
        let rem = race_deadline.saturating_duration_since(tokio::time::Instant::now());
        match tokio::time::timeout(rem, race.join_next()).await {
            Ok(Some(Ok(RetryRaceOutcome::Ready(sourced)))) => {
                race.abort_all();
                if !clean_id.is_empty() {
                    memory_cache().write().await.insert(
                        format!("track_id:{}", provider_track_key(clean_id)),
                        (sourced.clone(), Instant::now()),
                    );
                }
                return Ok(sourced);
            }
            Ok(Some(Ok(RetryRaceOutcome::YtCandidatesOnly(cands, reason)))) => {
                yt_ranked_fb = cands;
                diag_parts.push(format!("YT {reason}"));
            }
            Ok(Some(Ok(RetryRaceOutcome::Miss(tag, reason)))) => {
                diag_parts.push(format!("{tag} {reason}"));
            }
            Ok(Some(Err(_))) => {}
            Ok(None) => break,
            Err(_) => {
                race.abort_all();
                break;
            }
        }
    }
    race.abort_all();

    // Крайний резерв: yt-dlp / Piped / Invidious по лучшим неисключённым YouTube-кандидатам (4с)
    if !yt_ranked_fb.is_empty() {
        let cid = clean_id.to_string();
        let excl = excl_ids_owned;
        if let Some(sourced) = tokio::time::timeout(PER_SOURCE_RESOLVE_TIMEOUT, async move {
            for (cand, sc) in yt_ranked_fb.into_iter().take(2) {
                if !cand.id.is_empty() && excl.iter().any(|x| x == &cand.id) {
                    continue;
                }
                if let Some((raw_url, ua, prov)) = extract_yt_audio_stream_fallback(&cand.id).await
                {
                    if preflight_audio_url(&raw_url, &ua).await.is_ok() {
                        if let Some(proxy_url) = register_proxy_stream(raw_url, ua).await {
                            return Some(SourcedTrack {
                                track_id: cid,
                                stream_url: proxy_url,
                                fallback_urls: Vec::new(),
                                provider: prov.as_str().to_string(),
                                matched_id: cand.id,
                                matched_title: cand.title,
                                matched_artist: cand.artist_or_channel,
                                duration_sec: cand.duration_sec.unwrap_or(expected_duration_sec),
                                score: sc,
                            });
                        }
                    }
                }
            }
            None
        })
        .await
        .ok()
        .flatten()
        {
            if !clean_id.is_empty() {
                memory_cache().write().await.insert(
                    format!("track_id:{}", provider_track_key(clean_id)),
                    (sourced.clone(), Instant::now()),
                );
            }
            return Ok(sourced);
        }
    }

    let diag = diag_parts.join(" | ");
    set_last_track_diag(clean_id, diag.clone());
    eprintln!(
        "[AUDIO][retry] FAILED ({diag}) | track_id=\"{clean_id}\" (\"{artist} - {title}\")"
    );
    Err(format!(
        "Не удалось воспроизвести «{artist} — {title}» ({diag})."
    ))
}

/// Информация об официальном клипе для режима «Клип» и фона экрана текста
#[derive(Clone, Debug, PartialEq)]
pub struct MusicVideoInfo {
    pub video_id: String,
    pub title: String,
    pub channel: String,
    pub stream_url: Option<String>,
    pub fallback_stream_url: Option<String>,
    pub embed_proxy_url: Option<String>,
    pub thumbnail_url: String,
}

fn clip_cache() -> &'static RwLock<HashMap<String, Option<MusicVideoInfo>>> {
    static CACHE: OnceLock<RwLock<HashMap<String, Option<MusicVideoInfo>>>> = OnceLock::new();
    CACHE.get_or_init(|| RwLock::new(HashMap::new()))
}

pub async fn invalidate_clip_cache(track_id: &str, artist: &str, title: &str) {
    let clean_id = track_id.trim();
    let cache_key = if !clean_id.is_empty() {
        clean_id.to_string()
    } else {
        format!("{}|{}", artist.to_lowercase(), title.to_lowercase())
    };
    clip_cache().write().await.remove(&cache_key);
}

pub async fn build_yt_embed_proxy_url(video_id: &str) -> Option<String> {
    let vid = video_id.trim();
    if vid.is_empty() {
        return None;
    }
    let port = ensure_proxy_server_port().await.ok()?;
    Some(format!(
        "http://127.0.0.1:{port}/yt-embed?v={}",
        urlencoding::encode(vid)
    ))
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

async fn search_youtube_clip_mweb(query: &str) -> Vec<MatchCandidate> {
    const MWEB_UA: &str = "Mozilla/5.0 (iPhone; CPU iPhone OS 18_3 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.3 Mobile/15E148 Safari/604.1";
    let body = serde_json::json!({
        "context": {
            "client": {
                "clientName": "MWEB",
                "clientVersion": "2.20250219.01.00",
                "hl": "ru",
                "gl": "RU"
            }
        },
        "query": query
    });
    let req = http_client()
        .post("https://m.youtube.com/youtubei/v1/search?prettyPrint=false")
        .header(USER_AGENT, MWEB_UA)
        .header(CONTENT_TYPE, "application/json")
        .header("X-YouTube-Client-Name", "2")
        .header("X-YouTube-Client-Version", "2.20250219.01.00")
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

async fn search_youtube_clip_web_ru(query: &str) -> Vec<MatchCandidate> {
    let body = serde_json::json!({
        "context": {
            "client": {
                "clientName": "WEB",
                "clientVersion": "2.20250219.01.00",
                "hl": "ru",
                "gl": "RU"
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

/// Извлекает кандидатов клипов из HTML-страницы `m.youtube.com/results?search_query=...`
/// (сначала через встроенный JSON `ytInitialData`, при неудаче — regex по `videoId`).
fn parse_mobile_youtube_html_candidates(html: &str, fallback_title: &str) -> Vec<MatchCandidate> {
    let mut cands = Vec::new();
    for marker in ["var ytInitialData = ", "ytInitialData = ", "ytInitialData = '"] {
        if let Some(pos) = html.find(marker) {
            let tail = &html[pos + marker.len()..];
            if marker.ends_with('\'') {
                if let Some(end) = tail.find("';") {
                    let raw = &tail[..end];
                    // Разэкранируем \x7b / \x22 и т.п.
                    let unescaped = raw
                        .replace("\\x7b", "{")
                        .replace("\\x7d", "}")
                        .replace("\\x22", "\"")
                        .replace("\\x5b", "[")
                        .replace("\\x5d", "]")
                        .replace("\\/", "/")
                        .replace("\\\\", "\\");
                    if let Ok(json) = serde_json::from_str::<serde_json::Value>(&unescaped) {
                        collect_yt_candidates(&json, &mut cands);
                        if !cands.is_empty() {
                            return cands;
                        }
                    }
                }
            } else if let Some(end) = tail.find(";</script>") {
                if let Ok(json) = serde_json::from_str::<serde_json::Value>(&tail[..end]) {
                    collect_yt_candidates(&json, &mut cands);
                    if !cands.is_empty() {
                        return cands;
                    }
                }
            }
        }
    }

    static RE_VID: OnceLock<Regex> = OnceLock::new();
    let re = RE_VID.get_or_init(|| Regex::new(r#""videoId"\s*:\s*"([A-Za-z0-9_-]{11})""#).unwrap());
    let mut seen = HashSet::new();
    for cap in re.captures_iter(html) {
        let vid = cap[1].to_string();
        if seen.insert(vid.clone()) {
            cands.push(MatchCandidate {
                id: vid,
                title: fallback_title.to_string(),
                artist_or_channel: "YouTube".to_string(),
                duration_sec: Some(180),
                is_ytm_song: false,
                direct_url: None,
                user_agent: String::new(),
                quality_tag: "mweb-html".to_string(),
            });
            if cands.len() >= 8 {
                break;
            }
        }
    }
    cands
}

async fn search_youtube_clip_mobile_html(query: &str, fallback_title: &str) -> Vec<MatchCandidate> {
    const MWEB_UA: &str = "Mozilla/5.0 (iPhone; CPU iPhone OS 18_3 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.3 Mobile/15E148 Safari/604.1";
    let url = format!(
        "https://m.youtube.com/results?search_query={}",
        urlencoding::encode(query)
    );
    let req = http_client()
        .get(&url)
        .header(USER_AGENT, MWEB_UA)
        .header("Accept-Language", "ru-RU,ru;q=0.9,en-US;q=0.8")
        .timeout(Duration::from_secs(4))
        .send();
    let Ok(Ok(resp)) = tokio::time::timeout(Duration::from_secs(4), req).await else {
        return Vec::new();
    };
    if !resp.status().is_success() {
        return Vec::new();
    }
    let Ok(html) = resp.text().await else {
        return Vec::new();
    };
    parse_mobile_youtube_html_candidates(&html, fallback_title)
}

async fn search_clip_piped_or_invidious(query: &str) -> (Vec<MatchCandidate>, &'static str) {
    let encoded = urlencoding::encode(query);
    let mut set = JoinSet::new();

    for &base in PIPED_INSTANCES.iter().take(3) {
        let u = format!("{base}/search?q={encoded}&filter=videos");
        set.spawn(async move {
            let resp = tokio::time::timeout(Duration::from_secs(3), http_client().get(&u).send())
                .await
                .ok()?
                .ok()?;
            if !resp.status().is_success() {
                return None;
            }
            let json: serde_json::Value = resp.json().await.ok()?;
            let items = json["items"].as_array()?;
            let mut out = Vec::new();
            for it in items.iter().take(10) {
                let raw_url = it["url"].as_str().unwrap_or_default();
                let vid = raw_url
                    .split("v=")
                    .nth(1)
                    .map(|s| s.split('&').next().unwrap_or(s))
                    .unwrap_or("")
                    .trim();
                if vid.len() != 11 {
                    continue;
                }
                let title = it["title"].as_str().unwrap_or_default().trim().to_string();
                let ch = it["uploaderName"].as_str().unwrap_or_default().trim().to_string();
                let dur = it["duration"].as_u64().filter(|&d| d > 0);
                if !title.is_empty() {
                    out.push(MatchCandidate {
                        id: vid.to_string(),
                        title,
                        artist_or_channel: ch,
                        duration_sec: dur,
                        is_ytm_song: false,
                        direct_url: None,
                        user_agent: String::new(),
                        quality_tag: "piped".to_string(),
                    });
                }
            }
            if out.is_empty() {
                None
            } else {
                Some((out, "piped"))
            }
        });
    }

    for &base in INVIDIOUS_INSTANCES.iter().take(3) {
        let u = format!("{base}/api/v1/search?q={encoded}&type=video");
        set.spawn(async move {
            let resp = tokio::time::timeout(Duration::from_secs(3), http_client().get(&u).send())
                .await
                .ok()?
                .ok()?;
            if !resp.status().is_success() {
                return None;
            }
            let items = resp.json::<serde_json::Value>().await.ok()?;
            let arr = items.as_array()?;
            let mut out = Vec::new();
            for it in arr.iter().take(10) {
                let vid = it["videoId"].as_str().unwrap_or_default().trim();
                if vid.len() != 11 {
                    continue;
                }
                let title = it["title"].as_str().unwrap_or_default().trim().to_string();
                let ch = it["author"].as_str().unwrap_or_default().trim().to_string();
                let dur = it["lengthSeconds"].as_u64().filter(|&d| d > 0);
                if !title.is_empty() {
                    out.push(MatchCandidate {
                        id: vid.to_string(),
                        title,
                        artist_or_channel: ch,
                        duration_sec: dur,
                        is_ytm_song: false,
                        direct_url: None,
                        user_agent: String::new(),
                        quality_tag: "invidious".to_string(),
                    });
                }
            }
            if out.is_empty() {
                None
            } else {
                Some((out, "invidious"))
            }
        });
    }

    let deadline = tokio::time::Instant::now() + Duration::from_secs(4);
    while tokio::time::Instant::now() < deadline {
        let rem = deadline.saturating_duration_since(tokio::time::Instant::now());
        match tokio::time::timeout(rem, set.join_next()).await {
            Ok(Some(Ok(Some(hit)))) => {
                set.abort_all();
                return hit;
            }
            Ok(Some(_)) => {}
            Ok(None) | Err(_) => {
                set.abort_all();
                break;
            }
        }
    }
    (Vec::new(), "none")
}

async fn resolve_video_from_innertube(
    vid: &str,
    client_name: &str,
    client_ver: &str,
    ua: &str,
) -> Option<(String, String)> {
    let visitor_opt = get_yt_visitor_data(false).await;
    let (client_obj, client_id_hdr, endpoint) = match client_name {
        "IOS" => (
            serde_json::json!({
                "clientName": "IOS",
                "clientVersion": client_ver,
                "deviceMake": "Apple",
                "deviceModel": "iPhone16,2",
                "osName": "iPhone",
                "osVersion": "18.3.2.22D82",
                "hl": "ru",
                "gl": "RU"
            }),
            "5",
            "https://youtubei.googleapis.com/youtubei/v1/player?prettyPrint=false",
        ),
        "ANDROID_VR" => (
            serde_json::json!({
                "clientName": "ANDROID_VR",
                "clientVersion": client_ver,
                "deviceMake": "Oculus",
                "deviceModel": "Quest 3",
                "osName": "Android",
                "osVersion": "12L",
                "androidSdkVersion": 32,
                "hl": "ru",
                "gl": "RU"
            }),
            "28",
            "https://youtubei.googleapis.com/youtubei/v1/player?prettyPrint=false",
        ),
        "TVHTML5" => (
            serde_json::json!({
                "clientName": "TVHTML5",
                "clientVersion": client_ver,
                "hl": "ru",
                "gl": "RU"
            }),
            "7",
            "https://www.youtube.com/youtubei/v1/player?prettyPrint=false",
        ),
        _ => (
            serde_json::json!({
                "clientName": "ANDROID",
                "clientVersion": client_ver,
                "androidSdkVersion": 30,
                "userAgent": ua,
                "hl": "ru",
                "gl": "RU"
            }),
            "3",
            "https://youtubei.googleapis.com/youtubei/v1/player?prettyPrint=false",
        ),
    };
    let mut ctx = serde_json::json!({ "client": client_obj });
    if let Some(ref vis) = visitor_opt {
        ctx["client"]["visitorData"] = serde_json::Value::String(vis.clone());
    }
    let body = serde_json::json!({
        "context": ctx,
        "videoId": vid,
        "contentCheckOk": true,
        "racyCheckOk": true
    });
    let mut req = http_client()
        .post(endpoint)
        .header(USER_AGENT, ua)
        .header(CONTENT_TYPE, "application/json")
        .header("X-YouTube-Client-Name", client_id_hdr)
        .header("X-YouTube-Client-Version", client_ver);
    if let Some(ref vis) = visitor_opt {
        req = req.header("X-Goog-Visitor-Id", vis);
    }
    let resp = tokio::time::timeout(Duration::from_secs(4), req.json(&body).send())
        .await
        .ok()?
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let json: serde_json::Value = resp.json().await.ok()?;

    // Извлекаем лучший H.264 MP4-поток:
    // На iOS приоритет у прогрессивных H.264 MP4 (`formats`: itag 22 720p -> itag 18 360p),
    // т.к. AVPlayer/WKWebView воспроизводит их без задержек и DASH-фрагментации,
    // с фолбэком на adaptiveFormats H.264 (`avc1`: 136/135/134).
    let pick_progressive_mp4 = |json: &serde_json::Value| -> Option<String> {
        let formats = json["streamingData"]["formats"].as_array()?;
        for pref_itag in [22u64, 18u64] {
            if let Some(u) = formats.iter().find_map(|f| {
                let itag = f["itag"].as_u64().unwrap_or(0);
                if itag == pref_itag {
                    f["url"].as_str().map(ToString::to_string)
                } else {
                    None
                }
            }) {
                return Some(u);
            }
        }
        formats.iter().find_map(|f| {
            let mime = f["mimeType"].as_str().unwrap_or_default().to_lowercase();
            if mime.starts_with("video/mp4") {
                f["url"].as_str().map(ToString::to_string)
            } else {
                None
            }
        })
    };
    let pick_adaptive_h264_mp4 = |json: &serde_json::Value| -> Option<String> {
        let adaptive = json["streamingData"]["adaptiveFormats"].as_array()?;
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
                return Some(u);
            }
        }
        adaptive.iter().find_map(|f| {
            let mime = f["mimeType"].as_str().unwrap_or_default().to_lowercase();
            if mime.starts_with("video/mp4") && mime.contains("avc1") {
                f["url"].as_str().map(ToString::to_string)
            } else {
                None
            }
        })
    };

    let best_url = if cfg!(target_os = "ios") {
        pick_progressive_mp4(&json).or_else(|| pick_adaptive_h264_mp4(&json))
    } else {
        pick_adaptive_h264_mp4(&json).or_else(|| pick_progressive_mp4(&json))
    };
    let video_url = best_url?;
    if preflight_media_url(&video_url, ua, true).await.is_ok() {
        Some((video_url, ua.to_string()))
    } else {
        None
    }
}

async fn resolve_video_from_piped(base: &str, vid: &str) -> Option<(String, String)> {
    let url = format!("{base}/streams/{vid}");
    let resp = tokio::time::timeout(Duration::from_secs(3), http_client().get(&url).send())
        .await
        .ok()?
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let json: serde_json::Value = resp.json().await.ok()?;
    let streams = json["videoStreams"].as_array()?;
    let is_h264_mp4 = |s: &serde_json::Value| -> bool {
        let mime = s["mimeType"].as_str().unwrap_or_default().to_ascii_lowercase();
        let codec = s["codec"].as_str().unwrap_or_default().to_ascii_lowercase();
        let h = s["height"].as_u64().unwrap_or(0);
        let u = s["url"].as_str().unwrap_or_default();
        if u.is_empty() || !mime.contains("video/mp4") || h == 0 || h > 720 {
            return false;
        }
        if cfg!(target_os = "ios") {
            !codec.contains("av01") && !codec.contains("vp9") && !codec.contains("vp09")
        } else {
            true
        }
    };
    let best = if cfg!(target_os = "ios") {
        // На iOS сначала ищем прогрессивный (videoOnly == false) MP4 H.264 (360p/720p)
        streams
            .iter()
            .filter(|s| is_h264_mp4(s) && !s["videoOnly"].as_bool().unwrap_or(true))
            .max_by_key(|s| s["height"].as_u64().unwrap_or(0))
            .or_else(|| {
                streams
                    .iter()
                    .filter(|s| is_h264_mp4(s))
                    .max_by_key(|s| s["height"].as_u64().unwrap_or(0))
            })?
    } else {
        streams
            .iter()
            .filter(|s| is_h264_mp4(s))
            .max_by_key(|s| s["height"].as_u64().unwrap_or(0))?
    };
    let video_url = best["url"].as_str()?.to_string();
    if preflight_media_url(&video_url, WEB_UA, true).await.is_ok() {
        Some((video_url, WEB_UA.to_string()))
    } else {
        None
    }
}

async fn resolve_video_from_invidious(base: &str, vid: &str) -> Option<(String, String)> {
    let url = format!("{base}/api/v1/videos/{vid}");
    let resp = tokio::time::timeout(Duration::from_secs(3), http_client().get(&url).send())
        .await
        .ok()?
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let json: serde_json::Value = resp.json().await.ok()?;
    let keys: [&str; 2] = if cfg!(target_os = "ios") {
        ["formatStreams", "adaptiveFormats"]
    } else {
        ["adaptiveFormats", "formatStreams"]
    };
    for key in keys {
        if let Some(arr) = json[key].as_array() {
            if let Some(u) = arr
                .iter()
                .filter(|f| {
                    let t = f["type"].as_str().unwrap_or_default().to_ascii_lowercase();
                    let u = f["url"].as_str().unwrap_or_default();
                    !u.is_empty() && t.contains("video/mp4") && (t.contains("avc1") || key == "formatStreams")
                })
                .filter_map(|f| f["url"].as_str().map(ToString::to_string))
                .next()
            {
                if preflight_media_url(&u, WEB_UA, true).await.is_ok() {
                    return Some((u, WEB_UA.to_string()));
                }
            }
        }
    }
    None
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
    let pick_prog = |json: &serde_json::Value| -> Option<String> {
        let formats = json["streamingData"]["formats"].as_array()?;
        for pref_itag in [22u64, 18u64] {
            if let Some(u) = formats.iter().find_map(|f| {
                if f["itag"].as_u64().unwrap_or(0) == pref_itag {
                    f["url"].as_str().map(ToString::to_string)
                } else {
                    None
                }
            }) {
                return Some(u);
            }
        }
        None
    };
    let pick_adap = |json: &serde_json::Value| -> Option<String> {
        let adaptive = json["streamingData"]["adaptiveFormats"].as_array()?;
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
                return Some(u);
            }
        }
        None
    };
    let candidate_url = if cfg!(target_os = "ios") {
        pick_prog(&json).or_else(|| pick_adap(&json))
    } else {
        pick_adap(&json).or_else(|| pick_prog(&json))
    };
    let u = candidate_url?;
    if preflight_media_url(&u, VISIONOS_UA, true).await.is_ok() {
        Some((u, VISIONOS_UA.to_string()))
    } else {
        None
    }
}

/// Запасной резолвер прямого MP4 для `video_id` через публичные Piped / Invidious API
/// + альтернативные клиенты InnerTube (ANDROID_VR / IOS / TVHTML5) — используется при авто-фолбэке на iOS.
pub async fn resolve_music_video_fallback_mp4(vid: &str) -> Option<String> {
    let clean = vid.trim();
    if clean.is_empty() {
        return None;
    }
    let mut set = JoinSet::new();
    for &p in PIPED_INSTANCES.iter().take(4) {
        let v = clean.to_string();
        set.spawn(async move { resolve_video_from_piped(p, &v).await });
    }
    for &inv in INVIDIOUS_INSTANCES.iter().take(4) {
        let v = clean.to_string();
        set.spawn(async move { resolve_video_from_invidious(inv, &v).await });
    }
    {
        let v = clean.to_string();
        set.spawn(async move {
            resolve_video_from_innertube(
                &v,
                "ANDROID_VR",
                "1.71.26",
                "com.google.android.apps.youtube.vr.oculus/1.71.26 (Linux; U; Android 12L; eureka-user Build/SQ3A.220605.009.A1) gzip",
            )
            .await
        });
    }
    {
        let v = clean.to_string();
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
        let v = clean.to_string();
        set.spawn(async move {
            resolve_video_from_innertube(
                &v,
                "TVHTML5",
                "7.20250219.12.00",
                "Mozilla/5.0 (ChromiumStylePlatform) Cobalt/Version",
            )
            .await
        });
    }

    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    while tokio::time::Instant::now() < deadline {
        let rem = deadline.saturating_duration_since(tokio::time::Instant::now());
        match tokio::time::timeout(rem, set.join_next()).await {
            Ok(Some(Ok(Some((raw_url, ua))))) => {
                set.abort_all();
                return register_proxy_stream(raw_url, ua).await;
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

async fn extract_yt_video_stream(vid: &str) -> Option<(String, String)> {
    // На iOS/Android никакого yt-dlp нет — используем чистый Rust HTTP:
    // на iOS сначала параллельно гоняем ANDROID_VR / IOS / TVHTML5 / VISIONOS + Piped + Invidious
    // за прямым прогрессивным H.264 MP4 (itag 22/18 -> adaptive H.264).
    #[cfg(not(target_os = "ios"))]
    if let Some(found) = resolve_video_from_visionos(vid).await {
        return Some(found);
    }

    #[cfg(target_os = "windows")]
    if let Some(found) = run_ytdlp_for_video(
        vid,
        "bestvideo[ext=mp4][height<=720][vcodec^=avc1]/best[ext=mp4][height<=720]",
    )
    .await
    {
        return Some(found);
    }

    let mut set = JoinSet::new();
    #[cfg(target_os = "ios")]
    {
        let v = vid.to_string();
        set.spawn(async move { resolve_video_from_visionos(&v).await });
    }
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
                "ANDROID_VR",
                "1.71.26",
                "com.google.android.apps.youtube.vr.oculus/1.71.26 (Linux; U; Android 12L; eureka-user Build/SQ3A.220605.009.A1) gzip",
            )
            .await
        });
    }
    {
        let v = vid.to_string();
        set.spawn(async move {
            resolve_video_from_innertube(
                &v,
                "TVHTML5",
                "7.20250219.12.00",
                "Mozilla/5.0 (ChromiumStylePlatform) Cobalt/Version",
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
    for &p in PIPED_INSTANCES.iter().take(3) {
        let v = vid.to_string();
        set.spawn(async move { resolve_video_from_piped(p, &v).await });
    }
    for &inv in INVIDIOUS_INSTANCES.iter().take(3) {
        let v = vid.to_string();
        set.spawn(async move { resolve_video_from_invidious(inv, &v).await });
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

/// Ищет официальный клип чистым Rust HTTP (без зависимости от `yt-dlp` на iOS/Android):
/// 1. YouTube InnerTube `/youtubei/v1/search` (`WEB` + `MWEB`, `hl: "ru"`).
/// 2. Фолбэк 1: парсинг HTML `https://m.youtube.com/results?search_query=...`.
/// 3. Фолбэк 2: публичные Piped / Invidious API (`/search?q=...&filter=videos`).
/// Всегда возвращает найденный `video_id` (с прямым mp4-потоком через локальный прокси, если доступен,
/// либо с `stream_url: None` для встроенного YouTube `<iframe>` плеера).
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
            "[Clip] query=\"{artist} {title}\" -> source=cache -> result={}",
            cached
                .as_ref()
                .map(|c| format!("vid={} direct={}", c.video_id, c.stream_url.is_some()))
                .unwrap_or_else(|| "none".into())
        );
        return cached;
    }

    let expected_duration_sec = duration_ms / 1000;
    let primary_artist = crate::artist::primary_artist_name(artist);
    let clean_title = crate::lyrics::clean_track_title(title);
    let q_official = format!("{primary_artist} {clean_title} official video");
    let q_ru = format!("{primary_artist} {clean_title} клип");
    let q_plain = format!("{primary_artist} {clean_title}");

    let mut source_used = "innertube";
    let (b1, b2, b3) = tokio::join!(
        search_youtube_clip_web_ru(&q_official),
        search_youtube_clip_mweb(&q_official),
        search_youtube_clip_web_ru(&q_ru),
    );
    let mut raw_cands: Vec<MatchCandidate> = b1.into_iter().chain(b2).chain(b3).collect();

    // Если по расширенному запросу пусто — пробуем короткий запрос `{artist} {title}` в InnerTube
    if raw_cands.is_empty() {
        let (p1, p2) = tokio::join!(
            search_youtube_clip_web_ru(&q_plain),
            search_youtube_clip_mweb(&q_plain),
        );
        raw_cands.extend(p1);
        raw_cands.extend(p2);
    }

    // Фолбэк 1: парсинг HTML `m.youtube.com/results?search_query=...`
    if raw_cands.is_empty() {
        source_used = "mweb-html";
        let fb_title = format!("{primary_artist} — {clean_title}");
        let html_cands = search_youtube_clip_mobile_html(&q_official, &fb_title).await;
        if !html_cands.is_empty() {
            raw_cands.extend(html_cands);
        } else {
            raw_cands.extend(search_youtube_clip_mobile_html(&q_plain, &fb_title).await);
        }
    }

    // Фолбэк 2: публичные Piped / Invidious API
    if raw_cands.is_empty() {
        let (pi_cands, pi_src) = search_clip_piped_or_invidious(&q_official).await;
        if !pi_cands.is_empty() {
            source_used = pi_src;
            raw_cands.extend(pi_cands);
        } else {
            let (pi2, pi2_src) = search_clip_piped_or_invidious(&q_plain).await;
            if !pi2.is_empty() {
                source_used = pi2_src;
                raw_cands.extend(pi2);
            }
        }
    }

    let mut seen = HashMap::<String, (MatchCandidate, i32)>::new();
    for c in raw_cands.iter() {
        if let Ok(sc) = score_clip_candidate(c, expected_duration_sec, artist, title) {
            seen.entry(c.id.clone())
                .and_modify(|e| {
                    if sc > e.1 {
                        *e = (c.clone(), sc);
                    }
                })
                .or_insert((c.clone(), sc));
        }
    }
    let mut ranked: Vec<(MatchCandidate, i32)> = seen.into_values().collect();
    ranked.sort_by(|a, b| b.1.cmp(&a.1));

    // Если строгий скорер отфильтровал все кандидаты (например, редкий/короткий клип или mweb-html без длительности),
    // берём лучший не-Shorts видео-кандидат с совпадением названия/артиста, чтобы на iOS клипы не пропадали на всех треках!
    if ranked.is_empty() {
        if let Some(best_raw) = raw_cands.into_iter().find(|c| {
            c.id.len() == 11 && c.duration_sec.map(|d| d >= 30).unwrap_or(true)
        }) {
            ranked.push((best_raw, 10));
        }
    }

    let mut result: Option<MusicVideoInfo> = None;
    let first_cand = ranked.first().map(|(c, _)| c.clone());

    for (cand, _sc) in ranked.into_iter().take(2) {
        if let Some((raw_url, ua)) = extract_yt_video_stream(&cand.id).await {
            if let Some(proxy_url) = register_proxy_stream(raw_url, ua).await {
                let embed_proxy_url = build_yt_embed_proxy_url(&cand.id).await;
                result = Some(MusicVideoInfo {
                    thumbnail_url: format!("https://i.ytimg.com/vi/{}/hqdefault.jpg", cand.id),
                    video_id: cand.id,
                    title: cand.title,
                    channel: cand.artist_or_channel,
                    stream_url: Some(proxy_url),
                    fallback_stream_url: None,
                    embed_proxy_url,
                });
                break;
            }
        }
    }

    // Авто-фолбэк: если первый проход не дал MP4, делаем 1 автоматический повтор через запасные
    // Piped/Invidious + InnerTube источники, и только при полном провале отдаём резервный embed_proxy_url!
    if result.is_none() {
        if let Some(cand) = first_cand {
            let backup_mp4 = resolve_music_video_fallback_mp4(&cand.id).await;
            let embed_proxy_url = build_yt_embed_proxy_url(&cand.id).await;
            result = Some(MusicVideoInfo {
                thumbnail_url: format!("https://i.ytimg.com/vi/{}/hqdefault.jpg", cand.id),
                video_id: cand.id,
                title: cand.title,
                channel: cand.artist_or_channel,
                stream_url: backup_mp4,
                fallback_stream_url: None,
                embed_proxy_url,
            });
        }
    }

    eprintln!(
        "[Clip] query=\"{q_official}\" -> source={source_used} -> result={}",
        result
            .as_ref()
            .map(|c| format!(
                "vid={} mode={} title=\"{}\"",
                c.video_id,
                if c.stream_url.is_some() { "direct-mp4" } else { "youtube-embed" },
                c.title
            ))
            .unwrap_or_else(|| "none".into())
    );

    // Кэшируем только успешные находки с прямым MP4-потоком, чтобы «Повторить mp4» всегда пробовал снова!
    if result.as_ref().and_then(|c| c.stream_url.as_ref()).is_some() {
        clip_cache().write().await.insert(cache_key, result.clone());
    }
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

    #[test]
    fn provider_badge_labels_and_cache_id_sanitization() {
        use super::{parse_content_range_total, sanitize_cache_id, AudioProvider};

        assert_eq!(AudioProvider::JioSaavn.badge_label(), "JioSaavn");
        assert_eq!(AudioProvider::SoundCloud.badge_label(), "SoundCloud");
        assert_eq!(AudioProvider::Cached.badge_label(), "Офлайн");
        assert_eq!(AudioProvider::Cached.as_str(), "Offline Cache");
        assert_eq!(AudioProvider::YtDlp.badge_label(), "YouTube");
        assert_eq!(AudioProvider::InnerTube.badge_label(), "YouTube");
        assert_eq!(AudioProvider::Piped.badge_label(), "YouTube");
        assert_eq!(AudioProvider::Invidious.badge_label(), "YouTube");

        assert_eq!(sanitize_cache_id("4cOdK2wGLETKBW3PvgPWqT"), "4cOdK2wGLETKBW3PvgPWqT");
        assert_eq!(sanitize_cache_id("sp:track_1-2"), "sptrack_1-2");
        let hashed = sanitize_cache_id("!!!");
        assert!(hashed.starts_with("h_") && hashed.len() == 26);

        assert_eq!(super::cached_audio_stem("4cOdK2wGLETKBW3PvgPWqT"), "sp_4cOdK2wGLETKBW3PvgPWqT");
        assert_eq!(super::cached_audio_stem("ym:123456"), "ym_123456");
        assert_eq!(super::provider_track_key("4cOdK2wGLETKBW3PvgPWqT"), "sp:4cOdK2wGLETKBW3PvgPWqT");
        assert_eq!(super::provider_track_key("ym:123456"), "ym:123456");

        assert_eq!(parse_content_range_total("bytes 0-499999/3842100"), Some(3_842_100));
        assert_eq!(parse_content_range_total("bytes 0-499999/*"), None);
    }

    #[test]
    fn normalizes_audio_content_types_for_proxy() {
        use super::normalize_audio_content_type;

        assert_eq!(
            normalize_audio_content_type(
                Some("audio/mp4; codecs=\"mp4a.40.2\""),
                "https://example.com/a"
            ),
            "audio/mp4"
        );
        assert_eq!(
            normalize_audio_content_type(
                Some("application/octet-stream"),
                "https://cf-media.sndcdn.com/track.mp3"
            ),
            "audio/mpeg"
        );
        assert_eq!(
            normalize_audio_content_type(None, "https://rr1.googlevideo.com/videoplayback"),
            "audio/mp4"
        );
        assert_eq!(
            normalize_audio_content_type(
                Some("video/mp4; codecs=\"avc1.42001E, mp4a.40.2\""),
                "https://rr1.googlevideo.com/videoplayback?itag=18"
            ),
            "video/mp4"
        );
        assert_eq!(
            normalize_audio_content_type(
                Some("application/octet-stream"),
                "https://rr1.googlevideo.com/videoplayback?itag=22"
            ),
            "video/mp4"
        );
    }

    #[tokio::test]
    async fn proxy_serves_yt_embed_html_with_strict_origin_referrer() {
        let embed_url = super::build_yt_embed_proxy_url("dQw4w9WgXcQ")
            .await
            .expect("yt embed proxy url");
        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        let resp = client.get(&embed_url).send().await.expect("yt embed ok");
        assert_eq!(resp.status().as_u16(), 200);
        assert_eq!(
            resp.headers()
                .get("referrer-policy")
                .and_then(|v| v.to_str().ok()),
            Some("strict-origin-when-cross-origin")
        );
        let body = resp.text().await.unwrap();
        assert!(body.contains("https://www.youtube.com/embed/dQw4w9WgXcQ"));
        assert!(body.contains("referrerpolicy=\"strict-origin-when-cross-origin\""));
        assert!(body.contains("origin=https://www.youtube.com"));

        // Invalid video_id with XSS attempt must return 400 Bad Request
        let bad_url = embed_url.replace("dQw4w9WgXcQ", "bad%3Cscript%3E");
        let bad_resp = client.get(&bad_url).send().await.expect("bad embed req");
        assert_eq!(bad_resp.status().as_u16(), 400);
    }

    #[test]
    fn parses_ios_probe_byte_ranges() {
        use super::parse_requested_byte_range;

        assert_eq!(parse_requested_byte_range("bytes=0-1"), Some((0, Some(1))));
        assert_eq!(parse_requested_byte_range("BYTES=0-"), Some((0, None)));
        assert_eq!(parse_requested_byte_range("bytes=1024-2047"), Some((1024, Some(2047))));
        assert_eq!(parse_requested_byte_range("bytes=50-10"), None);
    }

    #[tokio::test]
    async fn proxy_serves_strict_206_for_ios_bytes_0_1_probe() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpListener;

        // 1. Mock upstream that ignores Range and always returns 200 OK with full 64-byte payload
        let upstream = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let up_port = upstream.local_addr().unwrap().port();
        let payload: Vec<u8> = (0u8..64u8).collect();
        let up_payload = payload.clone();
        let up_task = tokio::spawn(async move {
            if let Ok((mut s, _)) = upstream.accept().await {
                let mut req_buf = [0u8; 1024];
                let _ = s.read(&mut req_buf).await;
                let hdr = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: audio/mp4\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    up_payload.len()
                );
                let _ = s.write_all(hdr.as_bytes()).await;
                let _ = s.write_all(&up_payload).await;
            }
        });

        let up_url = format!("http://127.0.0.1:{up_port}/track.m4a");
        let proxy_url = super::register_proxy_stream(up_url, "SpotiRustTest/1.0".into())
            .await
            .expect("proxy registered");

        let resp = reqwest::Client::builder()
            .no_proxy()
            .build()
            .unwrap()
            .get(&proxy_url)
            .header("Range", "bytes=0-1")
            .send()
            .await
            .expect("proxy probe ok");

        assert_eq!(resp.status().as_u16(), 206);
        assert_eq!(
            resp.headers().get("content-range").and_then(|v| v.to_str().ok()),
            Some("bytes 0-1/64")
        );
        assert_eq!(
            resp.headers().get("accept-ranges").and_then(|v| v.to_str().ok()),
            Some("bytes")
        );
        assert_eq!(
            resp.headers().get("content-type").and_then(|v| v.to_str().ok()),
            Some("audio/mp4")
        );
        let body = resp.bytes().await.unwrap();
        assert_eq!(body.as_ref(), &[0u8, 1u8]);
        let _ = up_task.await;
    }

    #[tokio::test]
    async fn proxy_serves_exact_206_seek_slice_when_upstream_ignores_range() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpListener;

        let upstream = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let up_port = upstream.local_addr().unwrap().port();
        let payload: Vec<u8> = (0u8..64u8).collect();
        let up_payload = payload.clone();
        let up_task = tokio::spawn(async move {
            if let Ok((mut s, _)) = upstream.accept().await {
                let mut req_buf = [0u8; 1024];
                let _ = s.read(&mut req_buf).await;
                let hdr = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: audio/mp4\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    up_payload.len()
                );
                let _ = s.write_all(hdr.as_bytes()).await;
                let _ = s.write_all(&up_payload).await;
            }
        });

        let up_url = format!("http://127.0.0.1:{up_port}/seek.m4a");
        let proxy_url = super::register_proxy_stream(up_url, "SpotiRustTest/1.0".into())
            .await
            .expect("proxy registered");

        let resp = reqwest::Client::builder()
            .no_proxy()
            .build()
            .unwrap()
            .get(&proxy_url)
            .header("Range", "bytes=32-47")
            .send()
            .await
            .expect("proxy seek ok");

        assert_eq!(resp.status().as_u16(), 206);
        assert_eq!(
            resp.headers().get("content-range").and_then(|v| v.to_str().ok()),
            Some("bytes 32-47/64")
        );
        let body = resp.bytes().await.unwrap();
        assert_eq!(body.as_ref(), &payload[32..48]);
        let _ = up_task.await;
    }

    #[test]
    fn strips_brackets_and_credits_for_fallback_search() {
        use super::{build_search_queries, strip_query_noise};

        assert_eq!(strip_query_noise("Ирландец (Freestyle)"), "Ирландец");
        assert_eq!(
            strip_query_noise("Track Name [Bonus] feat. Guest prod. Beatmaker"),
            "Track Name"
        );
        let (q1, q2) = build_search_queries("Брутто", "Ирландец (Freestyle)");
        assert_eq!(q1, "Брутто Ирландец (Freestyle)");
        assert_eq!(q2.as_deref(), Some("Брутто Ирландец"));

        let (m1, m2) = build_search_queries("50 Cent, Yo Gotti", "Get Rich (Bonus)");
        assert_eq!(m1, "50 Cent Yo Gotti Get Rich");
        assert_eq!(m2.as_deref(), Some("50 Cent Get Rich"));

        let cand_clean = make_cand(
            "sc123",
            "Брутто - Ирландец",
            "fan upload",
            Some(165),
            false,
        );
        let sc = score_candidate(&cand_clean, 165, "Брутто", "Ирландец (Freestyle)")
            .expect("core title without (Freestyle) must match");
        assert!(sc >= 150, "expected strong score >= 150, got {sc}");
    }

    #[tokio::test]
    async fn preflight_rejects_html_and_403_and_accepts_audio() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let srv = tokio::spawn(async move {
            for _ in 0..5 {
                if let Ok((mut s, _)) = listener.accept().await {
                    let mut buf = [0u8; 2048];
                    let n = s.read(&mut buf).await.unwrap_or(0);
                    let req = String::from_utf8_lossy(&buf[..n]);
                    let path = req
                        .lines()
                        .next()
                        .and_then(|l| l.split_whitespace().nth(1))
                        .unwrap_or("/");
                    let resp = match path {
                        "/forbidden" => {
                            "HTTP/1.1 403 Forbidden\r\nContent-Type: text/plain\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_string()
                        }
                        "/html" => {
                            "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: 19\r\nConnection: close\r\n\r\n<html>denied</html>".to_string()
                        }
                        "/webm" => {
                            "HTTP/1.1 206 Partial Content\r\nContent-Type: audio/webm; codecs=opus\r\nContent-Range: bytes 0-1/100\r\nContent-Length: 2\r\nConnection: close\r\n\r\n\x1a\x45".to_string()
                        }
                        "/hls.m3u8" => {
                            let body = "#EXTM3U\n#EXT-X-VERSION:3\n#EXTINF:5.0,\nhttps://cdn.example/seg0.aac\n#EXT-X-ENDLIST\n";
                            format!("HTTP/1.1 200 OK\r\nContent-Type: application/vnd.apple.mpegurl\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len())
                        }
                        _ => {
                            "HTTP/1.1 206 Partial Content\r\nContent-Type: audio/mp4\r\nContent-Range: bytes 0-1/1024\r\nContent-Length: 2\r\nConnection: close\r\n\r\n\x00\x00".to_string()
                        }
                    };
                    let _ = s.write_all(resp.as_bytes()).await;
                }
            }
        });

        let err_403 = super::preflight_audio_url(
            &format!("http://127.0.0.1:{port}/forbidden"),
            "SpotiRustTest/1.0",
        )
        .await;
        assert_eq!(err_403.unwrap_err(), "403");

        let err_html = super::preflight_audio_url(
            &format!("http://127.0.0.1:{port}/html"),
            "SpotiRustTest/1.0",
        )
        .await;
        assert!(err_html.unwrap_err().contains("text/html"));

        let err_webm = super::preflight_audio_url(
            &format!("http://127.0.0.1:{port}/webm"),
            "SpotiRustTest/1.0",
        )
        .await;
        assert!(err_webm.unwrap_err().contains("webm"));

        let ok_hls = super::preflight_audio_url(
            &format!("http://127.0.0.1:{port}/hls.m3u8"),
            "SpotiRustTest/1.0",
        )
        .await;
        assert_eq!(ok_hls.unwrap(), "application/vnd.apple.mpegurl");

        let ok_mp4 = super::preflight_audio_url(
            &format!("http://127.0.0.1:{port}/good.m4a"),
            "SpotiRustTest/1.0",
        )
        .await;
        assert_eq!(ok_mp4.unwrap(), "audio/mp4");

        let _ = srv.await;
    }

    #[tokio::test]
    async fn proxy_sends_identity_and_reconnects_on_midstream_drop() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::sync::Arc;
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpListener;

        let upstream = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let up_port = upstream.local_addr().unwrap().port();
        // Запрашиваем диапазон >= 64 KB (`bytes=70000-70127`), чтобы пойти напрямую через потоковую ветку
        // и проверить mid-stream reconnect при обрыве апстрима после первых 64 из 128 байт.
        let payload: Vec<u8> = (0u8..128u8).collect();
        let up_payload = payload.clone();
        let req_count = Arc::new(AtomicUsize::new(0));
        let req_count_srv = req_count.clone();
        let saw_identity = Arc::new(AtomicUsize::new(0));
        let saw_identity_srv = saw_identity.clone();

        let up_task = tokio::spawn(async move {
            for idx in 0..2 {
                if let Ok((mut s, _)) = upstream.accept().await {
                    let mut req_bytes = Vec::with_capacity(512);
                    let mut tmp = [0u8; 512];
                    while !req_bytes.windows(4).any(|w| w == b"\r\n\r\n") && req_bytes.len() < 4096
                    {
                        match s.read(&mut tmp).await {
                            Ok(0) | Err(_) => break,
                            Ok(n) => req_bytes.extend_from_slice(&tmp[..n]),
                        }
                    }
                    let req = String::from_utf8_lossy(&req_bytes).to_ascii_lowercase();
                    req_count_srv.fetch_add(1, Ordering::SeqCst);
                    if req.contains("accept-encoding: identity") {
                        saw_identity_srv.fetch_add(1, Ordering::SeqCst);
                    }
                    if idx == 0 {
                        // Обещаем 128 байт (70000-70127), но рвём соединение после 64 байт
                        let hdr = "HTTP/1.1 206 Partial Content\r\nContent-Type: audio/mp4\r\nContent-Range: bytes 70000-70127/100000\r\nContent-Length: 128\r\nConnection: close\r\n\r\n";
                        let _ = s.write_all(hdr.as_bytes()).await;
                        let _ = s.write_all(&up_payload[..64]).await;
                        let _ = s.flush().await;
                        let _ = s.shutdown().await;
                    } else {
                        // Второй запрос должен прийти строго с `range: bytes=70064-70127`
                        assert!(
                            req.contains("range: bytes=70064-70127"),
                            "expected reconnect range bytes=70064-70127, got: {req}"
                        );
                        let hdr = "HTTP/1.1 206 Partial Content\r\nContent-Type: audio/mp4\r\nContent-Range: bytes 70064-70127/100000\r\nContent-Length: 64\r\nConnection: close\r\n\r\n";
                        let _ = s.write_all(hdr.as_bytes()).await;
                        let _ = s.write_all(&up_payload[64..128]).await;
                        let _ = s.flush().await;
                        let _ = s.shutdown().await;
                    }
                }
            }
        });

        let up_url = format!("http://127.0.0.1:{up_port}/reconnect.m4a");
        let proxy_url = super::register_proxy_stream(up_url, "SpotiRustTest/1.0".into())
            .await
            .expect("proxy registered");

        let resp = reqwest::Client::builder()
            .no_proxy()
            .build()
            .unwrap()
            .get(&proxy_url)
            .header("Range", "bytes=70000-70127")
            .send()
            .await
            .expect("proxy reconnect response ok");

        assert_eq!(resp.status().as_u16(), 206);
        assert_eq!(
            resp.headers()
                .get("content-range")
                .and_then(|v| v.to_str().ok()),
            Some("bytes 70000-70127/100000")
        );
        assert_eq!(
            resp.headers()
                .get("content-length")
                .and_then(|v| v.to_str().ok()),
            Some("128")
        );
        let body = resp.bytes().await.expect("full reconnected body");
        assert_eq!(body.as_ref(), payload.as_slice());
        let _ = up_task.await;
        assert_eq!(req_count.load(Ordering::SeqCst), 2);
        assert_eq!(saw_identity.load(Ordering::SeqCst), 2);
    }

    #[tokio::test]
    async fn proxy_serves_cache_control_no_store_and_unique_keys() {
        let u1 = super::register_buffered_stream(b"track-kizaru-bytes".to_vec(), "audio/mpeg")
            .await
            .expect("buf 1");
        let u2 = super::register_buffered_stream(b"track-lilmaru-bytes".to_vec(), "audio/mp4")
            .await
            .expect("buf 2");
        assert_ne!(u1, u2);
        assert!(u1.contains("/stream?key=b"));
        assert!(u2.contains("/stream?key=b"));

        let s1 = super::attach_track_id_to_sourced(
            super::SourcedTrack {
                track_id: String::new(),
                stream_url: u1.clone(),
                fallback_urls: vec![u2.clone()],
                provider: "SoundCloud".into(),
                matched_id: "m1".into(),
                matched_title: "Мне это не нужно".into(),
                matched_artist: "kizaru".into(),
                duration_sec: 150,
                score: 200,
            },
            "ym:kizaru_1",
        );
        assert_eq!(s1.track_id, "ym:kizaru_1");
        assert!(s1.stream_url.contains("&tid=ym%3Akizaru_1"));
        assert!(s1.fallback_urls[0].contains("&tid=ym%3Akizaru_1"));

        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        let r1 = client.get(&s1.stream_url).send().await.unwrap();
        assert_eq!(r1.status().as_u16(), 200);
        let cc1 = r1
            .headers()
            .get("cache-control")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        assert!(cc1.contains("no-store"), "buffered proxy missing Cache-Control: no-store, got: {cc1}");
        assert_eq!(r1.bytes().await.unwrap().as_ref(), b"track-kizaru-bytes");

        // Local file proxy endpoint also emits Cache-Control: no-store
        let tmp_file = std::env::temp_dir().join(format!(
            "spotirust_test_nostore_{}.m4a",
            std::process::id()
        ));
        std::fs::write(&tmp_file, b"local-file-audio-payload").unwrap();
        let fu = super::register_file_stream(tmp_file.clone(), "audio/mp4")
            .await
            .expect("file stream");
        let rf = client.get(&fu).send().await.unwrap();
        assert_eq!(rf.status().as_u16(), 200);
        let ccf = rf
            .headers()
            .get("cache-control")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        assert!(ccf.contains("no-store"), "file proxy missing Cache-Control: no-store, got: {ccf}");
        assert_eq!(rf.bytes().await.unwrap().as_ref(), b"local-file-audio-payload");
        let _ = std::fs::remove_file(&tmp_file);
    }

    #[tokio::test]
    #[ignore = "live rapid switch check for kizaru — Мне это не нужно and lil maru — Would You"]
    async fn live_rapid_switch_kizaru_and_lil_maru() {
        super::prewarm_audio_engines().await;
        let client = reqwest::Client::builder()
            .no_proxy()
            .no_gzip()
            .no_deflate()
            .no_brotli()
            .build()
            .unwrap();

        let t1 = super::resolve_audio_url("test_kizaru_1", "kizaru", "Мне это не нужно", 0)
            .await
            .expect("resolve kizaru — Мне это не нужно");
        let t2 = super::resolve_audio_url("test_lilmaru_2", "lil maru", "Would You", 0)
            .await
            .expect("resolve lil maru — Would You");

        println!(
            "KIZARU => tid={} prov={} matched=\"{} - {}\" url={}",
            t1.track_id, t1.provider, t1.matched_artist, t1.matched_title, t1.stream_url
        );
        println!(
            "LIL_MARU => tid={} prov={} matched=\"{} - {}\" url={}",
            t2.track_id, t2.provider, t2.matched_artist, t2.matched_title, t2.stream_url
        );

        assert_eq!(t1.track_id, "test_kizaru_1");
        assert_eq!(t2.track_id, "test_lilmaru_2");
        assert_ne!(t1.stream_url, t2.stream_url);
        assert_ne!(t1.matched_id, t2.matched_id);

        for (label, tr) in [("kizaru", &t1), ("lil maru", &t2)] {
            let resp = client
                .get(&tr.stream_url)
                .header("Range", "bytes=0-1")
                .header("Accept-Encoding", "identity")
                .send()
                .await
                .unwrap_or_else(|e| panic!("{label} probe failed: {e}"));
            let st = resp.status().as_u16();
            let cc = resp
                .headers()
                .get("cache-control")
                .and_then(|v| v.to_str().ok())
                .unwrap_or("")
                .to_string();
            let ct = resp
                .headers()
                .get("content-type")
                .and_then(|v| v.to_str().ok())
                .unwrap_or("")
                .to_string();
            let bytes = resp.bytes().await.unwrap();
            println!("  {label} probe => HTTP {st} ct={ct} cc={cc} len={}", bytes.len());
            assert!(st == 200 || st == 206);
            if tr.stream_url.starts_with("http://127.0.0.1:") {
                assert!(cc.contains("no-store"), "{label} proxy missing no-store: {cc}");
                assert!(tr.stream_url.contains("&tid="), "{label} proxy missing tid");
            }
            assert!(!bytes.is_empty());
        }
    }

    #[tokio::test]
    #[ignore = "live network check for FEDUK — Память and kizaru — 2L8"]
    async fn live_resolve_feduk_and_kizaru() {
        super::prewarm_audio_engines().await;
        let client = reqwest::Client::builder()
            .no_proxy()
            .no_gzip()
            .no_deflate()
            .no_brotli()
            .build()
            .unwrap();

        for (artist, title, dur_ms) in [
            ("FEDUK", "Память", 128_000u64),
            ("kizaru", "2L8", 0u64),
        ] {
            let res = super::resolve_audio_url("", artist, title, dur_ms).await;
            println!(
                "LIVE_TRACK \"{artist} - {title}\" => {:?}",
                res.as_ref().map(|s| (
                    &s.provider,
                    &s.matched_id,
                    &s.matched_title,
                    &s.stream_url,
                    s.fallback_urls.len()
                ))
            );
            let sourced = res.unwrap_or_else(|e| panic!("failed to resolve {artist} - {title}: {e}"));

            // 1. iOS probe `Range: bytes=0-1`
            let probe = client
                .get(&sourced.stream_url)
                .header("Range", "bytes=0-1")
                .header("Accept-Encoding", "identity")
                .send()
                .await
                .unwrap_or_else(|e| panic!("probe failed for {artist} - {title}: {e}"));
            let st1 = probe.status().as_u16();
            let ct1 = probe
                .headers()
                .get("content-type")
                .and_then(|v| v.to_str().ok())
                .unwrap_or("")
                .to_string();
            let cr1 = probe
                .headers()
                .get("content-range")
                .and_then(|v| v.to_str().ok())
                .unwrap_or("")
                .to_string();
            let b1 = probe.bytes().await.unwrap();
            println!(
                "  PROBE bytes=0-1 => HTTP {st1} ct={ct1} cr={cr1} len={}",
                b1.len()
            );
            assert!(
                st1 == 206 || st1 == 200,
                "expected 206/200 for {artist} - {title}, got {st1}"
            );
            assert!(
                ct1.starts_with("audio/mp4")
                    || ct1.starts_with("audio/mpeg")
                    || ct1.starts_with("audio/aac")
                    || ct1.contains("mpegurl"),
                "unexpected Content-Type {ct1} for {artist} - {title}"
            );
            assert!(!b1.is_empty());

            // 2. First 64 KB audio read
            let chunk = client
                .get(&sourced.stream_url)
                .header("Range", "bytes=0-65535")
                .header("Accept-Encoding", "identity")
                .send()
                .await
                .unwrap_or_else(|e| panic!("64KB read failed for {artist} - {title}: {e}"));
            let st2 = chunk.status().as_u16();
            let b2 = chunk.bytes().await.unwrap();
            println!("  CHUNK bytes=0-65535 => HTTP {st2} len={}", b2.len());
            assert!(st2 == 206 || st2 == 200);
            assert!(b2.len() >= 1024, "too few bytes ({}) for {artist} - {title}", b2.len());
            assert!(
                !super::looks_like_html_or_json(&b2),
                "body looks like HTML/JSON for {artist} - {title}"
            );
        }
    }

    #[test]
    fn parse_mobile_youtube_html_candidates_extracts_ids() {
        let sample = r#"
        <script>var ytInitialData = {"contents":{"videoWithContextRenderer":{"videoId":"dQw4w9WgXcQ","headline":{"runs":[{"text":"Rick Astley - Never Gonna Give You Up (Official Music Video)"}]},"shortBylineText":{"runs":[{"text":"Rick Astley"}]},"lengthText":{"runs":[{"text":"3:33"}]}}}};
        "videoRenderer":{"videoId":"9bZkp7q19f0","title":{"runs":[{"text":"PSY - GANGNAM STYLE(강남스타일) M/V"}]},"ownerText":{"runs":[{"text":"officialpsy"}]}}</script>
        "#;
        let cands = super::parse_mobile_youtube_html_candidates(sample, "Rick Astley - Never Gonna Give You Up");
        assert!(cands.iter().any(|c| c.id == "dQw4w9WgXcQ"));
        assert!(cands.iter().any(|c| c.id == "9bZkp7q19f0"));
    }

    #[tokio::test]
    #[ignore = "live network check for music video clip search"]
    async fn live_resolves_music_video_clip_v12010() {
        for (artist, title) in [("The Weeknd", "Blinding Lights"), ("FEDUK", "Розовое вино")] {
            let clip = super::resolve_music_video("", artist, title, 200_000).await;
            println!(
                "LIVE_CLIP \"{artist} - {title}\" => {:?}",
                clip.as_ref().map(|c| (&c.video_id, &c.title, c.stream_url.is_some()))
            );
            let info = clip.unwrap_or_else(|| panic!("clip not found for {artist} - {title}"));
            assert_eq!(info.video_id.len(), 11);
        }
    }

    #[tokio::test]
    #[ignore = "live network check for Брутто — Ирландец (Freestyle)"]
    async fn live_resolve_brutto_irlandets() {
        let sc = super::resolve_from_soundcloud_diag("Брутто", "Ирландец (Freestyle)", 165).await;
        println!("LIVE_SC={:?}", sc.as_ref().map(|r| (&r.id, &r.title, &r.artist, r.score)));

        let yt = super::race_youtube_visionos_fast("Брутто".into(), "Ирландец (Freestyle)".into(), 165).await;
        match &yt {
            super::ParallelRaceOutcome::Ready(w) => {
                println!("LIVE_YT=Ready({} | {} | {} | score={})", w.sourced.provider, w.sourced.matched_id, w.sourced.matched_title, w.sourced.score);
            }
            super::ParallelRaceOutcome::YtCandidatesOnly(c, err) => {
                println!("LIVE_YT=CandsOnly(len={}, err={})", c.len(), err);
            }
            super::ParallelRaceOutcome::Miss(tag, err) => {
                println!("LIVE_YT=Miss({tag}: {err})");
            }
        }

        let js = super::resolve_from_jiosaavn_diag("Брутто", "Ирландец (Freestyle)", 165).await;
        println!("LIVE_JS={:?}", js.as_ref().map(|v| v.len()));

        let full = super::resolve_audio_url("", "Брутто", "Ирландец (Freestyle)", 165_000).await;
        println!("LIVE_FULL={:?}", full.as_ref().map(|s| (&s.provider, &s.matched_id, &s.matched_title, &s.stream_url)));
        assert!(full.is_ok(), "resolve_audio_url failed: {:?}", full.err());
    }

    #[tokio::test]
    async fn proxy_range_probe_and_tail_reconnect_works() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::sync::Arc;
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpListener;

        let total_len: usize = super::PROXY_HEAD_CACHE_BYTES + 16_384; // 272 KB (> 256 KB head cache)
        let payload: Arc<Vec<u8>> = Arc::new((0..total_len).map(|i| ((i * 31 + 7) % 251) as u8).collect());
        let tail_hits = Arc::new(AtomicUsize::new(0));

        let mock_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let mock_port = mock_listener.local_addr().unwrap().port();
        let payload_srv = payload.clone();
        let tail_hits_srv = tail_hits.clone();

        let srv_handle = tokio::spawn(async move {
            loop {
                let Ok((mut sock, _)) = mock_listener.accept().await else {
                    break;
                };
                let data = payload_srv.clone();
                let hits = tail_hits_srv.clone();
                tokio::spawn(async move {
                    let mut buf = [0u8; 4096];
                    let Ok(n) = sock.read(&mut buf).await else { return; };
                    if n == 0 { return; }
                    let req = String::from_utf8_lossy(&buf[..n]);
                    let range_hdr = req.lines().find_map(|l| {
                        let (k, v) = l.split_once(':')?;
                        if k.eq_ignore_ascii_case("range") { Some(v.trim().to_string()) } else { None }
                    });
                    let (start, end) = if let Some(rh) = range_hdr.as_deref() {
                        if let Some((s, e_opt)) = super::parse_requested_byte_range(rh) {
                            let s_u = (s as usize).min(data.len().saturating_sub(1));
                            let e_u = e_opt.map(|e| (e as usize).min(data.len() - 1)).unwrap_or(data.len() - 1);
                            (s_u, e_u)
                        } else {
                            (0, data.len() - 1)
                        }
                    } else {
                        (0, data.len() - 1)
                    };
                    let slice = &data[start..=end];
                    let hdr = format!(
                        "HTTP/1.1 206 Partial Content\r\nContent-Type: audio/mp4\r\nAccept-Ranges: bytes\r\nContent-Range: bytes {start}-{end}/{}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        data.len(),
                        slice.len()
                    );
                    if sock.write_all(hdr.as_bytes()).await.is_err() {
                        return;
                    }
                    // Simulate mid-stream drop on the first tail request right after 64 KB head
                    if start == super::PROXY_HEAD_CACHE_BYTES && hits.fetch_add(1, Ordering::SeqCst) == 0 {
                        let partial = slice.len().min(4096);
                        let _ = sock.write_all(&slice[..partial]).await;
                        let _ = sock.flush().await;
                        return;
                    }
                    let _ = sock.write_all(slice).await;
                    let _ = sock.flush().await;
                });
            }
        });

        let upstream_url = format!("http://127.0.0.1:{mock_port}/audio.m4a");
        let proxy_url = super::register_proxy_stream(upstream_url, "SpotiRustTest/1.0".into())
            .await
            .expect("proxy registered");

        let client = reqwest::Client::builder()
            .no_proxy()
            .no_gzip()
            .no_deflate()
            .no_brotli()
            .build()
            .unwrap();

        // 1. iOS probe `Range: bytes=0-1`
        let r1 = client
            .get(&proxy_url)
            .header("Range", "bytes=0-1")
            .send()
            .await
            .unwrap();
        assert_eq!(r1.status().as_u16(), 206);
        let expected_probe_cr = format!("bytes 0-1/{total_len}");
        assert_eq!(
            r1.headers().get("content-range").and_then(|v| v.to_str().ok()),
            Some(expected_probe_cr.as_str())
        );
        let b1 = r1.bytes().await.unwrap();
        assert_eq!(&b1[..], &payload[0..2]);

        // 2. Open range `Range: bytes=0-` must survive the mid-stream tail drop via Range reconnect
        let r2 = client
            .get(&proxy_url)
            .header("Range", "bytes=0-")
            .send()
            .await
            .unwrap();
        assert_eq!(r2.status().as_u16(), 206);
        let b2 = r2.bytes().await.unwrap();
        assert_eq!(b2.len(), total_len);
        assert_eq!(&b2[..], &payload[..]);

        srv_handle.abort();
    }

    #[tokio::test]
    async fn proxy_serves_local_cached_mp3_with_sniffed_mime_and_206_range() {
        let tmp_path = std::env::temp_dir().join(format!(
            "spotirust_test_cached_mp3_{}.m4a",
            std::process::id()
        ));
        let mut payload = vec![0xAAu8; 4096];
        payload[0] = b'I';
        payload[1] = b'D';
        payload[2] = b'3';
        payload[3] = 0x03;
        std::fs::write(&tmp_path, &payload).expect("write temp mp3-in-m4a");

        let proxy_url = super::register_file_stream(tmp_path.clone(), "audio/mp4")
            .await
            .expect("register local file stream");

        let client = reqwest::Client::builder()
            .no_proxy()
            .no_gzip()
            .no_deflate()
            .no_brotli()
            .build()
            .unwrap();

        // 1. iOS probe Range: bytes=0-1 must return 206 with sniffed audio/mpeg & Accept-Ranges: bytes
        let r1 = client
            .get(&proxy_url)
            .header("Range", "bytes=0-1")
            .send()
            .await
            .unwrap();
        assert_eq!(r1.status().as_u16(), 206);
        assert_eq!(
            r1.headers().get("content-type").and_then(|v| v.to_str().ok()),
            Some("audio/mpeg")
        );
        assert_eq!(
            r1.headers().get("accept-ranges").and_then(|v| v.to_str().ok()),
            Some("bytes")
        );
        assert_eq!(
            r1.headers().get("content-range").and_then(|v| v.to_str().ok()),
            Some("bytes 0-1/4096")
        );
        let b1 = r1.bytes().await.unwrap();
        assert_eq!(&b1[..], b"ID");

        // 2. Full GET without Range must return 200 OK with full 4096 bytes (proving seek(0) worked after magic sniff)
        let r2 = client.get(&proxy_url).send().await.unwrap();
        assert_eq!(r2.status().as_u16(), 200);
        assert_eq!(
            r2.headers().get("content-type").and_then(|v| v.to_str().ok()),
            Some("audio/mpeg")
        );
        assert_eq!(
            r2.headers().get("content-length").and_then(|v| v.to_str().ok()),
            Some("4096")
        );
        let b2 = r2.bytes().await.unwrap();
        assert_eq!(b2.len(), 4096);
        assert_eq!(&b2[..4], &[b'I', b'D', b'3', 0x03]);

        let _ = std::fs::remove_file(&tmp_path);
    }
}
