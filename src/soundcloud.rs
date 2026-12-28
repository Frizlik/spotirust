//! Провайдер SoundCloud API v2 и поиск анрелизов (SoundCloud + YouTube).
//! - Автоматически извлекает актуальный публичный `client_id` из JS-бандлов `https://soundcloud.com`
//!   и кэширует его на сессию (с автообновлением при 401/403).
//! - Ищет треки через `https://api-v2.soundcloud.com/search/tracks?q=...&client_id=...&limit=...`.
//! - Резолвит аудио через `media.transcodings` (`progressive` MP3 или `hls` fMP4/mp3 через локальный прокси;
//!   на Windows с фолбэком на `yt-dlp`).
//! - Предоставляет поиск анрелизов для профиля артиста и глобального поиска с фильтрацией официальных треков.

use crate::audio_source;
use crate::auth::WEB_UA;
use crate::spotify::Track;
use regex::Regex;
use reqwest::header::{ACCEPT_ENCODING, USER_AGENT};
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use tokio::sync::RwLock;
use tokio::task::JoinSet;

const CLIENT_ID_TTL: Duration = Duration::from_secs(6 * 3600);
const OFFICIAL_CATALOG_TTL: Duration = Duration::from_secs(6 * 3600);
const MIN_UNRELEASED_DUR_MS: u64 = 80_000;
const MAX_UNRELEASED_DUR_MS: u64 = 7 * 60 * 1000;

#[derive(Clone, Debug)]
pub struct ScTrack {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub permalink_url: String,
    pub artwork_url: String,
    pub duration_ms: u64,
    pub transcode_url: Option<String>,
    pub track_auth: String,
    pub is_progressive: bool,
    pub preset: String,
    pub description: String,
    pub tag_list: String,
    pub likes_count: u64,
    pub playback_count: u64,
    pub has_official_isrc: bool,
    pub uploader_verified: bool,
}

fn sc_client_id_cache() -> &'static RwLock<Option<(String, Instant)>> {
    static CACHE: OnceLock<RwLock<Option<(String, Instant)>>> = OnceLock::new();
    CACHE.get_or_init(|| RwLock::new(None))
}

fn sc_client_id_lock() -> &'static tokio::sync::Mutex<()> {
    static LOCK: OnceLock<tokio::sync::Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| tokio::sync::Mutex::new(()))
}

fn official_catalog_cache() -> &'static RwLock<HashMap<String, (Vec<String>, Instant)>> {
    static CACHE: OnceLock<RwLock<HashMap<String, (Vec<String>, Instant)>>> = OnceLock::new();
    CACHE.get_or_init(|| RwLock::new(HashMap::new()))
}

fn sc_track_meta_cache() -> &'static RwLock<HashMap<String, ScTrack>> {
    static CACHE: OnceLock<RwLock<HashMap<String, ScTrack>>> = OnceLock::new();
    CACHE.get_or_init(|| RwLock::new(HashMap::new()))
}

fn http() -> &'static reqwest::Client {
    audio_source::shared_http_client()
}

pub async fn get_client_id(force_refresh: bool) -> Option<String> {
    if !force_refresh {
        if let Some((cid, ts)) = sc_client_id_cache().read().await.clone() {
            if ts.elapsed() < CLIENT_ID_TTL {
                return Some(cid);
            }
        }
    }
    let _guard = sc_client_id_lock().lock().await;
    if !force_refresh {
        if let Some((cid, ts)) = sc_client_id_cache().read().await.clone() {
            if ts.elapsed() < CLIENT_ID_TTL {
                return Some(cid);
            }
        }
    } else {
        *sc_client_id_cache().write().await = None;
    }

    let resp = match tokio::time::timeout(
        Duration::from_secs(6),
        http()
            .get("https://soundcloud.com")
            .header(USER_AGENT, WEB_UA)
            .send(),
    )
    .await
    {
        Ok(Ok(r)) => r,
        Ok(Err(e)) => {
            eprintln!("[SpotiRust][SoundCloud] homepage request error: {e}");
            return None;
        }
        Err(_) => {
            eprintln!("[SpotiRust][SoundCloud] homepage request timeout");
            return None;
        }
    };
    if !resp.status().is_success() {
        eprintln!("[SpotiRust][SoundCloud] homepage HTTP {}", resp.status().as_u16());
        return None;
    }
    let html = resp.text().await.ok()?;

    static RE_JS: OnceLock<Regex> = OnceLock::new();
    static RE_CID: OnceLock<Regex> = OnceLock::new();
    let re_js = RE_JS.get_or_init(|| {
        Regex::new(r#"https://[a-z0-9\-]+\.sndcdn\.com/assets/[0-9a-zA-Z\-_\.]+\.js"#).unwrap()
    });
    let re_cid = RE_CID.get_or_init(|| {
        Regex::new(r#"(?:client_id\s*:\s*["']|client_id=)([a-zA-Z0-9]{20,40})"#).unwrap()
    });

    let mut urls: Vec<String> = re_js.find_iter(&html).map(|m| m.as_str().to_string()).collect();
    urls.dedup();
    if urls.is_empty() {
        eprintln!("[SpotiRust][SoundCloud] no a-v2.sndcdn.com JS bundles found in HTML");
        return None;
    }

    // Последние JS-бандлы SoundCloud содержат актуальный client_id
    for js_url in urls.into_iter().rev().take(15) {
        match tokio::time::timeout(
            Duration::from_secs(4),
            http().get(&js_url).header(USER_AGENT, WEB_UA).send(),
        )
        .await
        {
            Ok(Ok(r)) if r.status().is_success() => {
                if let Ok(js) = r.text().await {
                    if let Some(cap) = re_cid.captures(&js) {
                        let cid = cap[1].to_string();
                        *sc_client_id_cache().write().await = Some((cid.clone(), Instant::now()));
                        eprintln!("[SpotiRust][SoundCloud] extracted client_id={cid}");
                        return Some(cid);
                    }
                }
            }
            Ok(Ok(r)) => {
                eprintln!("[SpotiRust][SoundCloud] asset HTTP {} for {js_url}", r.status().as_u16());
            }
            _ => {}
        }
    }
    eprintln!("[SpotiRust][SoundCloud] client_id not found in JS assets");
    None
}

fn upgrade_artwork_url(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if trimmed.contains("-large.") {
        trimmed.replace("-large.", "-t500x500.")
    } else {
        trimmed.to_string()
    }
}

fn parse_sc_item(item: &serde_json::Value) -> Option<ScTrack> {
    let sc_id = item["id"].as_u64().map(|n| n.to_string())?;
    let title = item["title"].as_str()?.trim().to_string();
    if title.is_empty() {
        return None;
    }
    let artist = item["user"]["username"]
        .as_str()
        .unwrap_or_default()
        .trim()
        .to_string();
    let permalink_url = item["permalink_url"]
        .as_str()
        .unwrap_or_default()
        .trim()
        .to_string();
    let artwork_raw = item["artwork_url"]
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| item["user"]["avatar_url"].as_str())
        .unwrap_or_default();
    let artwork_url = upgrade_artwork_url(artwork_raw);
    let duration_ms = item["duration"].as_u64().unwrap_or(0);
    let track_auth = item["track_authorization"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    let description = item["description"]
        .as_str()
        .unwrap_or_default()
        .trim()
        .to_string();
    let tag_list = item["tag_list"]
        .as_str()
        .unwrap_or_default()
        .trim()
        .to_string();
    let likes_count = item["likes_count"]
        .as_u64()
        .or_else(|| item["favoritings_count"].as_u64())
        .unwrap_or(0);
    let playback_count = item["playback_count"].as_u64().unwrap_or(0);
    let has_official_isrc = item["publisher_metadata"]["isrc"]
        .as_str()
        .map(|s| !s.trim().is_empty())
        .unwrap_or(false)
        || item["publisher_metadata"]["upc_or_ean"]
            .as_str()
            .map(|s| !s.trim().is_empty())
            .unwrap_or(false);
    let uploader_verified = item["user"]["verified"].as_bool().unwrap_or(false);

    let (transcode_url, is_progressive, preset) =
        if let Some(transcodings) = item["media"]["transcodings"].as_array() {
            let is_ios_safe_tc = |tc: &serde_json::Value| -> bool {
                let mt = tc["format"]["mime_type"]
                    .as_str()
                    .unwrap_or_default()
                    .to_ascii_lowercase();
                let pre = tc["preset"].as_str().unwrap_or_default().to_ascii_lowercase();
                if mt.contains("ogg") || mt.contains("opus") || mt.contains("webm") || pre.contains("opus") {
                    return false;
                }
                mt.starts_with("audio/mpeg")
                    || mt.starts_with("audio/mp4")
                    || mt.starts_with("audio/aac")
                    || mt.is_empty()
            };
            let chosen = transcodings
                .iter()
                .find(|tc| {
                    tc["format"]["protocol"].as_str() == Some("progressive")
                        && tc["snipped"].as_bool() != Some(true)
                        && is_ios_safe_tc(tc)
                })
                .or_else(|| {
                    transcodings.iter().find(|tc| {
                        tc["format"]["protocol"].as_str() == Some("hls")
                            && tc["format"]["mime_type"]
                                .as_str()
                                .unwrap_or_default()
                                .to_ascii_lowercase()
                                .starts_with("audio/mp4")
                            && tc["snipped"].as_bool() != Some(true)
                    })
                })
                .or_else(|| {
                    transcodings.iter().find(|tc| {
                        tc["format"]["protocol"].as_str() == Some("hls")
                            && tc["format"]["mime_type"]
                                .as_str()
                                .unwrap_or_default()
                                .to_ascii_lowercase()
                                .starts_with("audio/mpeg")
                            && tc["snipped"].as_bool() != Some(true)
                    })
                })
                .or_else(|| {
                    #[cfg(target_os = "ios")]
                    {
                        None
                    }
                    #[cfg(not(target_os = "ios"))]
                    {
                        transcodings.iter().find(|tc| {
                            tc["format"]["protocol"].as_str() == Some("hls")
                                && tc["snipped"].as_bool() != Some(true)
                        })
                    }
                });
            if let Some(tc) = chosen {
                let u = tc["url"].as_str().map(ToString::to_string);
                let prog = tc["format"]["protocol"].as_str() == Some("progressive");
                let pre = tc["preset"].as_str().unwrap_or("aac_160k").to_string();
                (u, prog, pre)
            } else {
                (None, false, String::new())
            }
        } else {
            (None, false, String::new())
        };

    Some(ScTrack {
        id: sc_id,
        title,
        artist,
        permalink_url,
        artwork_url,
        duration_ms,
        transcode_url,
        track_auth,
        is_progressive,
        preset,
        description,
        tag_list,
        likes_count,
        playback_count,
        has_official_isrc,
        uploader_verified,
    })
}

async fn cache_sc_tracks(tracks: &[ScTrack]) {
    if tracks.is_empty() {
        return;
    }
    let mut map = sc_track_meta_cache().write().await;
    if map.len() > 600 {
        map.clear();
    }
    for t in tracks {
        map.insert(t.id.clone(), t.clone());
    }
}

async fn search_tracks_api(query: &str, limit: usize, cid: &str) -> Result<Vec<ScTrack>, u16> {
    let url = format!(
        "https://api-v2.soundcloud.com/search/tracks?q={}&client_id={}&limit={}",
        urlencoding::encode(query),
        cid,
        limit.clamp(1, 25)
    );
    let resp = tokio::time::timeout(
        Duration::from_secs(5),
        http().get(&url).header(USER_AGENT, WEB_UA).send(),
    )
    .await
    .map_err(|_| 408u16)?
    .map_err(|_| 502u16)?;

    let status = resp.status().as_u16();
    if status == 401 || status == 403 {
        return Err(status);
    }
    if !resp.status().is_success() {
        return Err(status);
    }
    let json: serde_json::Value = resp.json().await.map_err(|_| 500u16)?;
    let Some(items) = json["collection"].as_array() else {
        return Ok(Vec::new());
    };
    let tracks: Vec<ScTrack> = items.iter().filter_map(parse_sc_item).collect();
    cache_sc_tracks(&tracks).await;
    Ok(tracks)
}

#[cfg(target_os = "windows")]
async fn ytdlp_sc_search(query: &str, limit: usize) -> Vec<ScTrack> {
    const CREATE_NO_WINDOW: u32 = 0x08000000;

    let Some(bin) = audio_source::ensure_ytdlp_ready().await else {
        return Vec::new();
    };
    let spec = format!("scsearch{}:{query}", limit.clamp(1, 15));
    let mut cmd = tokio::process::Command::new(bin);
    cmd.args([
        "--flat-playlist",
        "--dump-single-json",
        "--no-warnings",
        "--socket-timeout",
        "6",
        &spec,
    ])
    .creation_flags(CREATE_NO_WINDOW);

    let Ok(Ok(out)) = tokio::time::timeout(Duration::from_secs(10), cmd.output()).await else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }
    let Ok(json) = serde_json::from_slice::<serde_json::Value>(&out.stdout) else {
        return Vec::new();
    };
    let Some(entries) = json["entries"].as_array() else {
        return Vec::new();
    };

    let mut tracks = Vec::new();
    for e in entries {
        let id = e["id"]
            .as_str()
            .map(ToString::to_string)
            .or_else(|| e["id"].as_u64().map(|n| n.to_string()))
            .unwrap_or_default();
        let title = e["title"].as_str().unwrap_or_default().trim().to_string();
        let url = e["url"]
            .as_str()
            .or_else(|| e["webpage_url"].as_str())
            .unwrap_or_default()
            .trim()
            .to_string();
        if id.is_empty() || title.is_empty() || url.is_empty() {
            continue;
        }
        let artist = e["uploader"]
            .as_str()
            .or_else(|| e["channel"].as_str())
            .unwrap_or("SoundCloud")
            .trim()
            .to_string();
        let dur_ms = e["duration"].as_f64().map(|d| (d * 1000.0) as u64).unwrap_or(0);
        let art = e["thumbnail"]
            .as_str()
            .or_else(|| {
                e["thumbnails"]
                    .as_array()
                    .and_then(|arr| arr.last())
                    .and_then(|t| t["url"].as_str())
            })
            .unwrap_or_default();
        tracks.push(ScTrack {
            id,
            title,
            artist,
            permalink_url: url,
            artwork_url: upgrade_artwork_url(art),
            duration_ms: dur_ms,
            transcode_url: None,
            track_auth: String::new(),
            is_progressive: false,
            preset: "yt-dlp".into(),
            description: e["description"].as_str().unwrap_or_default().to_string(),
            tag_list: String::new(),
            likes_count: e["like_count"].as_u64().unwrap_or(0),
            playback_count: e["view_count"].as_u64().unwrap_or(0),
            has_official_isrc: false,
            uploader_verified: false,
        });
    }
    cache_sc_tracks(&tracks).await;
    tracks
}

#[cfg(not(target_os = "windows"))]
async fn ytdlp_sc_search(_query: &str, _limit: usize) -> Vec<ScTrack> {
    Vec::new()
}

#[cfg(target_os = "windows")]
async fn ytdlp_resolve_direct_url(target_url_or_query: &str) -> Option<String> {
    const CREATE_NO_WINDOW: u32 = 0x08000000;

    let bin = audio_source::ensure_ytdlp_ready().await?;
    let mut cmd = tokio::process::Command::new(bin);
    cmd.args([
        "-f",
        "bestaudio[protocol=http]/bestaudio[protocol=https]/bestaudio/best",
        "-g",
        "--no-playlist",
        "--no-warnings",
        "--socket-timeout",
        "6",
        target_url_or_query,
    ])
    .creation_flags(CREATE_NO_WINDOW);

    let out = tokio::time::timeout(Duration::from_secs(10), cmd.output())
        .await
        .ok()?
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let url = String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(str::trim)
        .find(|l| l.starts_with("http"))?
        .to_string();
    Some(url)
}

#[cfg(not(target_os = "windows"))]
async fn ytdlp_resolve_direct_url(_target_url_or_query: &str) -> Option<String> {
    None
}

/// Поиск треков на SoundCloud API v2 с возвратом короткого статуса диагностики
/// (авто-обновление `client_id` при 401/403 и фолбэк на `yt-dlp scsearch` на Windows).
pub async fn search_tracks_with_status(query: &str, limit: usize) -> (Vec<ScTrack>, String) {
    let q = query.trim();
    if q.is_empty() {
        return (Vec::new(), "0".to_string());
    }
    let mut last_status = "no_cid".to_string();
    if let Some(cid) = get_client_id(false).await {
        match search_tracks_api(q, limit, &cid).await {
            Ok(list) if !list.is_empty() => return (list, "ok".to_string()),
            Ok(_) => {
                last_status = "0".to_string();
            }
            Err(code @ (401 | 403)) => {
                eprintln!("[SpotiRust][SoundCloud] search HTTP {code}, refreshing client_id...");
                if let Some(fresh_cid) = get_client_id(true).await {
                    match search_tracks_api(q, limit, &fresh_cid).await {
                        Ok(list) if !list.is_empty() => return (list, "ok".to_string()),
                        Ok(_) => last_status = "0".to_string(),
                        Err(code2) => last_status = code2.to_string(),
                    }
                } else {
                    last_status = "no_cid".to_string();
                }
            }
            Err(code) => {
                last_status = code.to_string();
            }
        }
    }
    let fb = ytdlp_sc_search(q, limit).await;
    if !fb.is_empty() {
        return (fb, "ok".to_string());
    }
    (Vec::new(), last_status)
}

/// Поиск треков на SoundCloud API v2 (с авто-обновлением `client_id` при 401/403 и фолбэком на `yt-dlp scsearch` на Windows).
pub async fn search_tracks(query: &str, limit: usize) -> Vec<ScTrack> {
    search_tracks_with_status(query, limit).await.0
}

pub async fn download_hls_stream(m3u8_url: &str) -> Option<(Vec<u8>, &'static str)> {
    let m3u8_bytes = tokio::time::timeout(
        Duration::from_secs(5),
        crate::http_client::stream_client()
            .get(m3u8_url)
            .header(USER_AGENT, WEB_UA)
            .header(ACCEPT_ENCODING, "identity")
            .send(),
    )
    .await
    .ok()?
    .ok()?
    .error_for_status()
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
    if seg_urls.is_empty() || seg_urls.len() > 160 {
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
                    crate::http_client::stream_client()
                        .get(&url)
                        .header(USER_AGENT, WEB_UA)
                        .header(ACCEPT_ENCODING, "identity")
                        .send(),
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

    let deadline = tokio::time::Instant::now() + Duration::from_secs(14);
    while tokio::time::Instant::now() < deadline {
        let rem = deadline.saturating_duration_since(tokio::time::Instant::now());
        match tokio::time::timeout(rem, set.join_next()).await {
            Ok(Some(Ok(Some((idx, bytes))))) => {
                parts[idx] = Some(bytes);
                if let Some((nidx, nurl)) = queue.next() {
                    set.spawn(async move {
                        let bytes = tokio::time::timeout(
                            Duration::from_secs(6),
                            crate::http_client::stream_client()
                                .get(&nurl)
                                .header(USER_AGENT, WEB_UA)
                                .header(ACCEPT_ENCODING, "identity")
                                .send(),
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

async fn resolve_transcoding_media_url(tc_url: &str, ta: &str, cid: &str) -> Result<String, u16> {
    let mut url = format!("{tc_url}?client_id={cid}");
    if !ta.is_empty() {
        url.push_str(&format!("&track_authorization={}", urlencoding::encode(ta)));
    }
    let resp = tokio::time::timeout(
        Duration::from_secs(4),
        http().get(&url).header(USER_AGENT, WEB_UA).send(),
    )
    .await
    .map_err(|_| 408u16)?
    .map_err(|_| 502u16)?;

    let status = resp.status().as_u16();
    if status == 401 || status == 403 {
        return Err(status);
    }
    if !resp.status().is_success() {
        return Err(status);
    }
    let j: serde_json::Value = resp.json().await.map_err(|_| 500u16)?;
    j["url"]
        .as_str()
        .map(ToString::to_string)
        .ok_or(404u16)
}

/// Получает готовый основной URL + резервные fallback URL для `ScTrack`.
/// Для чистых progressive MP3 возвращает прямой HTTPS URL (минуя `127.0.0.1/stream`), с прокси в fallback.
pub async fn resolve_track_stream_urls_with_status(
    track: &ScTrack,
) -> Result<(String, Vec<String>), String> {
    let mut last_err = if track.transcode_url.is_none() {
        "drm".to_string()
    } else {
        "err".to_string()
    };

    if let Some(ref tc_url) = track.transcode_url {
        if let Some(cid) = get_client_id(false).await {
            let media_res = match resolve_transcoding_media_url(tc_url, &track.track_auth, &cid).await {
                Ok(u) => Ok(u),
                Err(code @ (401 | 403)) => {
                    eprintln!("[SpotiRust][SoundCloud] transcoding HTTP {code}, refreshing client_id...");
                    if let Some(fresh_cid) = get_client_id(true).await {
                        resolve_transcoding_media_url(tc_url, &track.track_auth, &fresh_cid).await
                    } else {
                        Err(code)
                    }
                }
                Err(code) => Err(code),
            };

            match media_res {
                Ok(media_url) => {
                    if track.is_progressive {
                        match audio_source::preflight_audio_url(&media_url, WEB_UA).await {
                            Ok(_ct) => {
                                let proxy_opt = audio_source::register_proxy_stream(
                                    media_url.clone(),
                                    WEB_UA.to_string(),
                                )
                                .await;
                                return Ok(audio_source::select_direct_or_proxy(
                                    media_url, proxy_opt,
                                ));
                            }
                            Err(e) => {
                                eprintln!("[SpotiRust][SoundCloud] progressive preflight failed: {e}");
                                last_err = e;
                            }
                        }
                    } else {
                        #[cfg(target_os = "ios")]
                        {
                            // На iOS отдаём HLS `.m3u8` нативно в AVPlayer с точным
                            // `Content-Type: application/vnd.apple.mpegurl` вместо склейки fMP4.
                            match tokio::time::timeout(
                                Duration::from_secs(3),
                                crate::http_client::stream_client()
                                    .get(&media_url)
                                    .header(USER_AGENT, WEB_UA)
                                    .header(ACCEPT_ENCODING, "identity")
                                    .send(),
                            )
                            .await
                            {
                                Ok(Ok(resp)) => {
                                    let st = resp.status().as_u16();
                                    if st == 200 || st == 206 {
                                        if let Ok(bytes) = resp.bytes().await {
                                            let txt = String::from_utf8_lossy(&bytes);
                                            if txt.contains("#EXT-X-KEY") {
                                                last_err = "drm".to_string();
                                            } else if txt.contains("#EXTM3U") {
                                                if let Some(proxy_url) =
                                                    audio_source::register_buffered_stream(
                                                        bytes.to_vec(),
                                                        "application/vnd.apple.mpegurl",
                                                    )
                                                    .await
                                                {
                                                    return Ok((proxy_url, Vec::new()));
                                                }
                                                last_err = "proxy".to_string();
                                            } else {
                                                last_err = format!("{st} text/html");
                                            }
                                        } else {
                                            last_err = "hls_read".to_string();
                                        }
                                    } else {
                                        last_err = st.to_string();
                                    }
                                }
                                Ok(Err(_)) => last_err = "hls_net".to_string(),
                                Err(_) => last_err = "hls_timeout".to_string(),
                            }
                        }
                        #[cfg(not(target_os = "ios"))]
                        {
                            if let Some((stitched, ct)) = download_hls_stream(&media_url).await {
                                if let Some(proxy_url) =
                                    audio_source::register_buffered_stream(stitched, ct).await
                                {
                                    return Ok((proxy_url, Vec::new()));
                                }
                                last_err = "proxy".to_string();
                            } else {
                                last_err = "hls".to_string();
                            }
                        }
                    }
                }
                Err(code) => {
                    last_err = code.to_string();
                }
            }
        } else {
            last_err = "no_cid".to_string();
        }
    }

    // Фолбэк на Windows: yt-dlp по permalink_url (или scsearch1)
    let fallback_target = if !track.permalink_url.is_empty() {
        track.permalink_url.clone()
    } else {
        format!("scsearch1:{} {}", track.artist, track.title)
    };
    if let Some(direct_url) = ytdlp_resolve_direct_url(&fallback_target).await {
        if direct_url.contains(".m3u8") {
            if let Some((stitched, ct)) = download_hls_stream(&direct_url).await {
                if let Some(proxy) = audio_source::register_buffered_stream(stitched, ct).await {
                    return Ok((proxy, Vec::new()));
                }
            }
        } else {
            let proxy_opt =
                audio_source::register_proxy_stream(direct_url.clone(), WEB_UA.to_string()).await;
            return Ok(audio_source::select_direct_or_proxy(direct_url, proxy_opt));
        }
    }
    Err(last_err)
}

/// Получает готовый локальный прокси-URL для `ScTrack` (`progressive` -> `hls` -> `yt-dlp` на Windows)
/// с короткой диагностикой ошибки.
pub async fn resolve_track_proxy_url_with_status(track: &ScTrack) -> Result<String, String> {
    resolve_track_stream_urls_with_status(track)
        .await
        .map(|(primary, _)| primary)
}

/// Получает готовый локальный прокси-URL для `ScTrack` (`progressive` -> `hls` -> `yt-dlp` на Windows).
pub async fn resolve_track_proxy_url(track: &ScTrack) -> Option<String> {
    resolve_track_proxy_url_with_status(track).await.ok()
}

async fn fetch_sc_track_by_id_api(sc_id: &str) -> Option<ScTrack> {
    let cid = get_client_id(false).await?;
    let url = format!("https://api-v2.soundcloud.com/tracks/{sc_id}?client_id={cid}");
    let resp = tokio::time::timeout(
        Duration::from_secs(4),
        http().get(&url).header(USER_AGENT, WEB_UA).send(),
    )
    .await
    .ok()?
    .ok()?;
    let resp = if resp.status().as_u16() == 401 || resp.status().as_u16() == 403 {
        let fresh = get_client_id(true).await?;
        let url2 = format!("https://api-v2.soundcloud.com/tracks/{sc_id}?client_id={fresh}");
        tokio::time::timeout(
            Duration::from_secs(4),
            http().get(&url2).header(USER_AGENT, WEB_UA).send(),
        )
        .await
        .ok()?
        .ok()?
    } else {
        resp
    };
    if !resp.status().is_success() {
        return None;
    }
    let json: serde_json::Value = resp.json().await.ok()?;
    let track = parse_sc_item(&json)?;
    cache_sc_tracks(std::slice::from_ref(&track)).await;
    Some(track)
}

/// Прямое разрешение SoundCloud-трека по его `sc_id` (для анрелизов `id = "sc:{sc_id}"`).
pub async fn resolve_by_id(
    sc_id: &str,
    fallback_artist: &str,
    fallback_title: &str,
) -> Option<(String, String, String, u64)> {
    let cached = sc_track_meta_cache().read().await.get(sc_id).cloned();
    let track = if let Some(t) = cached {
        t
    } else if let Some(t) = fetch_sc_track_by_id_api(sc_id).await {
        t
    } else {
        let q = format!("{fallback_artist} {fallback_title}");
        let found = search_tracks(&q, 5).await;
        found
            .iter()
            .find(|t| t.id == sc_id)
            .cloned()
            .or_else(|| found.into_iter().next())?
    };

    let proxy_url = resolve_track_proxy_url(&track).await?;
    Some((
        proxy_url,
        track.title,
        track.artist,
        track.duration_ms / 1000,
    ))
}

/// Фолбэк-резолв обычного трека через `yt-dlp scsearch1:` (только Windows, если SoundCloud API не отдал стрим).
pub async fn resolve_via_ytdlp_scsearch(artist: &str, title: &str) -> Option<String> {
    let q = format!("scsearch1:{artist} {title}");
    let direct = ytdlp_resolve_direct_url(&q).await?;
    if direct.contains(".m3u8") {
        let (stitched, ct) = download_hls_stream(&direct).await?;
        audio_source::register_buffered_stream(stitched, ct).await
    } else {
        audio_source::register_proxy_stream(direct, WEB_UA.to_string()).await
    }
}

fn strip_all_brackets(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut paren = 0i32;
    let mut brack = 0i32;
    let mut brace = 0i32;
    for ch in input.chars() {
        match ch {
            '(' => {
                paren += 1;
                out.push(' ');
            }
            ')' => {
                if paren > 0 {
                    paren -= 1;
                }
                out.push(' ');
            }
            '[' => {
                brack += 1;
                out.push(' ');
            }
            ']' => {
                if brack > 0 {
                    brack -= 1;
                }
                out.push(' ');
            }
            '{' => {
                brace += 1;
                out.push(' ');
            }
            '}' => {
                if brace > 0 {
                    brace -= 1;
                }
                out.push(' ');
            }
            _ => {
                if paren == 0 && brack == 0 && brace == 0 {
                    out.push(ch);
                }
            }
        }
    }
    out
}

fn strip_phrase_token_aware(text: &str, phrase: &str) -> String {
    let p = phrase.trim();
    if p.is_empty() {
        return text.to_string();
    }
    let padded = format!(" {text} ");
    let needle = format!(" {p} ");
    padded.replace(&needle, " ").trim().to_string()
}

/// Глубокая нормализация названия трека для сравнения Spotify vs SoundCloud и дедупликации анрелизов:
/// - нижний регистр
/// - удаление `(...)`, `[...]`, `{...}`
/// - удаление имени артиста, `feat.` / `ft.` / `prod.` хвостов, служебных слов (`unreleased`, `слив`, `full`, `og`, `demo`, `cdq`, `no tag` и т.д.)
/// - очистка спецсимволов и схлопывание пробелов
fn fold_unicode_cyrillic(input: &str) -> String {
    // Преобразуем NFD-разложенные русские буквы ("и" + U+0306 -> "й", "е" + U+0308 -> "е", "ё" -> "е")
    // и убираем комбинирующие диакритические знаки для надёжного сравнения
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            'и' | 'И' if chars.peek() == Some(&'\u{0306}') => {
                chars.next();
                out.push('й');
            }
            'е' | 'Е' if chars.peek() == Some(&'\u{0308}') => {
                chars.next();
                out.push('е');
            }
            'ё' | 'Ё' => out.push('е'),
            c if ('\u{0300}'..='\u{036f}').contains(&c) => {}
            c => out.push(c),
        }
    }
    out
}

pub(crate) fn deep_normalize_title(raw: &str, artist_name: &str) -> String {
    let folded = fold_unicode_cyrillic(raw);
    let no_brackets = strip_all_brackets(&folded);
    let mut s = no_brackets.to_lowercase();

    // Обрезаем хвосты feat. / ft. / prod. / featuring вне скобок
    for marker in [" feat.", " feat ", " ft.", " ft ", " prod.", " prod ", " featuring "] {
        if let Some(pos) = s.find(marker) {
            s.truncate(pos);
        }
    }

    // Приводим все разделители и спецсимволы к пробелам
    s = s
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");

    // Вырезаем имя самого артиста (оригинал, primary и латинизированную транслитерацию)
    let mut artist_variants: Vec<String> = Vec::new();
    let art_clean = artist_name
        .to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if !art_clean.is_empty() {
        artist_variants.push(art_clean.clone());
        let primary = crate::artist::primary_artist_name(artist_name)
            .to_lowercase()
            .chars()
            .map(|c| if c.is_alphanumeric() { c } else { ' ' })
            .collect::<String>()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        if !primary.is_empty() && primary != art_clean {
            artist_variants.push(primary);
        }
        let lat = audio_source::translit_ru_to_lat_pub(&art_clean)
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        if !lat.is_empty() && !artist_variants.contains(&lat) {
            artist_variants.push(lat);
        }
    }
    for av in &artist_variants {
        s = strip_phrase_token_aware(&s, av);
    }

    // Удаляем многословные и одиночные служебные метки анрелизов (строго по границам слов)
    for phrase in [
        "no tag",
        "no tags",
        "without tag",
        "without tags",
        "official audio",
        "official video",
        "music video",
        "full version",
        "unreleased",
        "untagged",
        "анрелиз",
        "слив",
        "слитый",
        "leaked",
        "leak",
        "full",
        "og",
        "demo",
        "cdq",
        "hq",
        "lq",
        "master",
        "mastered",
        "studio",
        "snippet",
        "сниппет",
        "preview",
        "превью",
        "v1",
        "v2",
        "v3",
        "v4",
        "version",
        "audio",
        "official",
        "bonus",
    ] {
        s = strip_phrase_token_aware(&s, phrase);
    }

    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn contains_word(haystack_words: &HashSet<&str>, word: &str) -> bool {
    haystack_words.contains(word)
}

/// Чёрный список стоп-слов: отсеивает сниппеты, концерты, переделки/биты, войс-теги и спам-перезаливы.
/// Проверяет `title`, `description`, `tag_list` и `username` загрузчика.
pub(crate) fn has_junk_or_voicetag_stopwords(
    title: &str,
    description: &str,
    tag_list: &str,
    username: &str,
) -> bool {
    let combined = format!(
        "{} {} {} {}",
        title.to_lowercase(),
        description.to_lowercase(),
        tag_list.to_lowercase(),
        username.to_lowercase()
    );

    // Защищаем маркеры чистых версий ("untagged", "no tag", "no tags") от ложного срабатывания на "tagged"
    let sanitized = combined
        .replace("untagged", " ")
        .replace("no tags", " ")
        .replace("no tag", " ");

    // 1. Многословные и подстрочные стоп-маркеры (URL, спам, переделки, войс-теги)
    const SUBSTRING_BANS: &[&str] = &[
        "snippet",
        "сниппет",
        "отрывок",
        "preview",
        "превью",
        "concert",
        "концерт",
        "instagram live",
        "ig live",
        "tg live",
        "radio rip",
        "slowed",
        "reverb",
        "sped up",
        "speed up",
        "nightcore",
        "remix",
        "ремикс",
        "type beat",
        "тайп бит",
        "instrumental",
        "минус",
        "кавер",
        "mashup",
        "мэшап",
        "ai cover",
        "ai remaster",
        "ai version",
        "(ai)",
        "[ai]",
        "with tag",
        "leaked by",
        "t.me/",
        "tg:",
        "telegram",
        "телеграм",
        "телеграмм",
        "подпишись",
        "подписывайся",
        "сливы в тг",
        "купить",
    ];
    if SUBSTRING_BANS.iter().any(|bad| sanitized.contains(bad)) {
        return true;
    }

    // Проверка префикса "dj " (в названии, тегах или нике загрузчика)
    if sanitized.starts_with("dj ") || sanitized.contains(" dj ") || sanitized.contains("(dj ") || sanitized.contains("[dj ") {
        return true;
    }

    // 2. Короткие слова, требующие границы слова (чтобы "alive"/"heartbeat"/"channel" не давали ложных срабатываний)
    let words_owned: String = sanitized
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect();
    let words: HashSet<&str> = words_owned.split_whitespace().collect();

    const WORD_BANS: &[&str] = &[
        "live",
        "lq",
        "beat",
        "beats",
        "бит",
        "cover",
        "8d",
        "ai",
        "tagged",
        "exclusive",
        "канал",
        "buy",
    ];
    if WORD_BANS.iter().any(|w| contains_word(&words, w)) {
        return true;
    }

    false
}

fn token_jaccard(a: &str, b: &str) -> f64 {
    let ta: HashSet<&str> = a.split_whitespace().collect();
    let tb: HashSet<&str> = b.split_whitespace().collect();
    if ta.is_empty() || tb.is_empty() {
        return 0.0;
    }
    let inter = ta.intersection(&tb).count() as f64;
    let union = ta.union(&tb).count() as f64;
    if union <= 0.0 {
        0.0
    } else {
        inter / union
    }
}

/// Нечёткое сравнение кандидата с базой официальных треков артиста:
/// 1. Точное совпадение нормализованного названия (или его транслита).
/// 2. Вхождение официального названия в кандидата или наоборот (при длине > 4 символов).
/// 3. Совпадение слов Jaccard >= 75%.
pub(crate) fn is_official_fuzzy_match(
    cand_title: &str,
    artist_name: &str,
    official_norms: &[String],
) -> bool {
    let cand_norm = deep_normalize_title(cand_title, artist_name);
    if cand_norm.is_empty() {
        return true;
    }
    let cand_lat = audio_source::translit_ru_to_lat_pub(&cand_norm)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let cand_len = cand_norm.chars().count();

    for off in official_norms {
        if off.is_empty() {
            continue;
        }
        if &cand_norm == off {
            return true;
        }
        let off_lat = audio_source::translit_ru_to_lat_pub(off)
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        if !cand_lat.is_empty() && !off_lat.is_empty() && cand_lat == off_lat {
            return true;
        }

        let off_len = off.chars().count();
        if cand_len > 4 && off_len > 4 {
            if cand_norm.contains(off.as_str())
                || off.contains(cand_norm.as_str())
                || (!cand_lat.is_empty()
                    && !off_lat.is_empty()
                    && (cand_lat.contains(off_lat.as_str()) || off_lat.contains(cand_lat.as_str())))
            {
                return true;
            }
        }

        if token_jaccard(&cand_norm, off) >= 0.75 {
            return true;
        }
        if !cand_lat.is_empty() && !off_lat.is_empty() && token_jaccard(&cand_lat, &off_lat) >= 0.75
        {
            return true;
        }
    }
    false
}

/// Скоринг чистых версий анрелизов (поднимает наверх CDQ / no tag / untagged / OG / full / master / demo / studio
/// и треки с высоким соотношением `likes_count / playback_count`).
pub(crate) fn score_clean_unreleased(
    title: &str,
    description: &str,
    tag_list: &str,
    likes_count: u64,
    playback_count: u64,
    is_soundcloud: bool,
) -> i32 {
    let hay = format!(
        " {} {} {} ",
        title.to_lowercase(),
        description.to_lowercase(),
        tag_list.to_lowercase()
    );
    let words_owned: String = hay
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect();
    let words: HashSet<&str> = words_owned.split_whitespace().collect();

    let mut score: i32 = if is_soundcloud { 15 } else { 0 };

    if hay.contains("no tag") || hay.contains("no tags") || contains_word(&words, "untagged") {
        score += 55;
    }
    if contains_word(&words, "cdq") {
        score += 45;
    }
    if contains_word(&words, "og") {
        score += 30;
    }
    if contains_word(&words, "master") || contains_word(&words, "studio") {
        score += 30;
    }
    if contains_word(&words, "unreleased") || contains_word(&words, "анрелиз") {
        score += 25;
    }
    if contains_word(&words, "full") {
        score += 20;
    }
    if contains_word(&words, "demo") {
        score += 20;
    }

    // Соотношение лайков к прослушиваниям: чистые версии без войс-тегов лайкают заметно чаще
    if playback_count >= 50 && likes_count > 0 {
        let ratio = (likes_count as f64) / (playback_count as f64);
        score += (ratio * 1200.0).min(80.0) as i32;
    }
    if likes_count > 0 {
        score += ((likes_count as f64 + 1.0).log10() * 14.0).min(56.0) as i32;
    }

    score
}

fn artist_tokens_match(artist_name: &str, title: &str, uploader: &str) -> bool {
    let art_tokens: Vec<String> = artist_name
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|t| t.chars().count() >= 2)
        .map(ToString::to_string)
        .collect();
    if art_tokens.is_empty() {
        return true;
    }
    let hay = format!("{} {}", title.to_lowercase(), uploader.to_lowercase());
    let hay_lat = audio_source::translit_ru_to_lat_pub(&hay);
    let matched = art_tokens
        .iter()
        .filter(|tok| {
            let tok_lat = audio_source::translit_ru_to_lat_pub(tok);
            hay.contains(tok.as_str())
                || (!tok_lat.is_empty() && hay_lat.contains(tok_lat.as_str()))
        })
        .count();
    if art_tokens.len() <= 1 {
        matched >= 1
    } else {
        // Если имя состоит из нескольких слов (например "ALBLAK 52", "FRIENDLY THUG"), требуем основное имя
        let longest = art_tokens
            .iter()
            .max_by_key(|t| t.chars().count())
            .map(String::as_str)
            .unwrap_or("");
        let longest_lat = audio_source::translit_ru_to_lat_pub(longest);
        hay.contains(longest) || (!longest_lat.is_empty() && hay_lat.contains(longest_lat.as_str()))
    }
}

async fn fetch_public_deezer_official_titles(artist_name: &str) -> Vec<String> {
    let q1 = format!("artist:\"{}\"", artist_name.trim());
    let q2 = artist_name.trim().to_string();
    let u1 = format!(
        "https://api.deezer.com/search?q={}&limit=100",
        urlencoding::encode(&q1)
    );
    let u2 = format!(
        "https://api.deezer.com/search?q={}&limit=50",
        urlencoding::encode(&q2)
    );
    let (r1, r2) = tokio::join!(
        tokio::time::timeout(Duration::from_secs(4), http().get(&u1).send()),
        tokio::time::timeout(Duration::from_secs(4), http().get(&u2).send()),
    );
    let mut titles = Vec::new();
    for r in [r1, r2] {
        let Ok(Ok(resp)) = r else { continue };
        if !resp.status().is_success() {
            continue;
        }
        let Ok(json) = resp.json::<serde_json::Value>().await else {
            continue;
        };
        if let Some(arr) = json["data"].as_array() {
            for item in arr {
                let tr_artist = item["artist"]["name"].as_str().unwrap_or_default();
                let tr_title = item["title"].as_str().unwrap_or_default();
                if tr_title.is_empty() {
                    continue;
                }
                if artist_tokens_match(artist_name, tr_title, tr_artist) {
                    titles.push(tr_title.to_string());
                }
            }
        }
    }
    titles
}

async fn fetch_public_itunes_official_titles(artist_name: &str) -> Vec<String> {
    let url = format!(
        "https://itunes.apple.com/search?term={}&entity=song&limit=100",
        urlencoding::encode(artist_name.trim())
    );
    let Ok(Ok(resp)) = tokio::time::timeout(Duration::from_secs(4), http().get(&url).send()).await
    else {
        return Vec::new();
    };
    if !resp.status().is_success() {
        return Vec::new();
    }
    let Ok(json) = resp.json::<serde_json::Value>().await else {
        return Vec::new();
    };
    let mut titles = Vec::new();
    if let Some(arr) = json["results"].as_array() {
        for item in arr {
            let tr_artist = item["artistName"].as_str().unwrap_or_default();
            let tr_title = item["trackName"].as_str().unwrap_or_default();
            if tr_title.is_empty() {
                continue;
            }
            if artist_tokens_match(artist_name, tr_title, tr_artist) {
                titles.push(tr_title.to_string());
            }
        }
    }
    titles
}

/// Собирает и кэширует по `artist_id` полную нормализованную базу официальных треков артиста:
/// топ-треки + треки альбомов/синглов + Spotify `/v1/search?q=artist:"..."&limit=50` + Deezer/iTunes.
async fn collect_official_catalog_cached(
    artist_id: Option<&str>,
    artist_name: &str,
    seed_titles: &[String],
    album_refs: &[(String, String, String)],
    session: Option<&crate::library::Session>,
) -> Vec<String> {
    let cache_key = artist_id
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|id| format!("id:{id}"))
        .unwrap_or_else(|| format!("name:{}", artist_name.trim().to_lowercase()));

    if let Some((cached, ts)) = official_catalog_cache().read().await.get(&cache_key).cloned() {
        if ts.elapsed() < OFFICIAL_CATALOG_TTL && !cached.is_empty() {
            return cached;
        }
    }

    let mut raw_titles: Vec<String> = seed_titles.to_vec();

    // Параллельно собираем: Spotify official search, треки из свежих альбомов, Deezer и iTunes
    let sp_fut = async {
        match session {
            Some(sess) => crate::library::fetch_artist_official_tracks(artist_name, sess).await,
            None => Vec::new(),
        }
    };

    let albums_fut = async {
        let mut set = JoinSet::new();
        for (alb_id, alb_name, alb_cov) in album_refs.iter().take(6).cloned() {
            let sess_clone = session.cloned();
            set.spawn(async move {
                if alb_id.starts_with("dz:") {
                    crate::artist::fetch_deezer_album_tracks(&alb_id, &alb_name, &alb_cov)
                        .await
                        .unwrap_or_default()
                } else if crate::artist::is_valid_spotify_id(&alb_id) {
                    if let Some(ref s) = sess_clone {
                        crate::library::get_album_tracks(&alb_id, &alb_name, &alb_cov, s)
                            .await
                            .unwrap_or_default()
                    } else {
                        Vec::new()
                    }
                } else {
                    Vec::new()
                }
            });
        }
        let mut collected = Vec::new();
        let deadline = tokio::time::Instant::now() + Duration::from_millis(2600);
        while tokio::time::Instant::now() < deadline {
            let rem = deadline.saturating_duration_since(tokio::time::Instant::now());
            match tokio::time::timeout(rem, set.join_next()).await {
                Ok(Some(Ok(batch))) => collected.extend(batch),
                Ok(Some(Err(_))) => {}
                Ok(None) | Err(_) => {
                    set.abort_all();
                    break;
                }
            }
        }
        collected
    };

    let (sp_tracks, album_tracks, dz_titles, itunes_titles) = tokio::join!(
        sp_fut,
        albums_fut,
        fetch_public_deezer_official_titles(artist_name),
        fetch_public_itunes_official_titles(artist_name),
    );

    for t in sp_tracks {
        if artist_tokens_match(artist_name, &t.title, &t.artist) {
            raw_titles.push(t.title);
        }
    }
    for t in album_tracks {
        raw_titles.push(t.title);
    }
    raw_titles.extend(dz_titles);
    raw_titles.extend(itunes_titles);

    let mut norm_set: HashSet<String> = HashSet::new();
    let mut official_norms: Vec<String> = Vec::new();
    for rt in raw_titles {
        let n = deep_normalize_title(&rt, artist_name);
        if !n.is_empty() && norm_set.insert(n.clone()) {
            official_norms.push(n);
        }
    }

    eprintln!(
        "[SpotiRust][Unreleased] official catalog cached for \"{artist_name}\" ({cache_key}): {} unique titles",
        official_norms.len()
    );

    let mut cache = official_catalog_cache().write().await;
    if cache.len() > 120 {
        cache.clear();
    }
    cache.insert(cache_key, (official_norms.clone(), Instant::now()));
    official_norms
}

/// Дополнительная страховка для выжившего кандидата: точный запрос в Spotify (`track:"..." artist:"..."`, OAuth)
/// и публичный iTunes exact-check на случай, если трек вышел синглом/фитом вне топ-50.
async fn verify_not_officially_released_send(
    artist_name: &str,
    clean_title: &str,
    oauth_sess: Option<&crate::auth::SpotifySession>,
) -> bool {
    if clean_title.chars().count() < 3 {
        return true;
    }
    if let Some(sess) = oauth_sess {
        let hits = crate::spotify::search_exact_track_release(artist_name, clean_title, sess).await;
        for h in hits {
            if !artist_tokens_match(artist_name, &h.title, &h.artist) {
                continue;
            }
            let h_norm = deep_normalize_title(&h.title, artist_name);
            if h_norm == clean_title || token_jaccard(&h_norm, clean_title) >= 0.75 {
                return false;
            }
        }
    }

    // Публичная страховка через iTunes (работает и без OAuth-сессии)
    let q = format!("{artist_name} {clean_title}");
    let url = format!(
        "https://itunes.apple.com/search?term={}&entity=song&limit=5",
        urlencoding::encode(&q)
    );
    if let Ok(Ok(resp)) = tokio::time::timeout(Duration::from_secs(2), http().get(&url).send()).await
    {
        if resp.status().is_success() {
            if let Ok(json) = resp.json::<serde_json::Value>().await {
                if let Some(arr) = json["results"].as_array() {
                    for item in arr {
                        let ia = item["artistName"].as_str().unwrap_or_default();
                        let it = item["trackName"].as_str().unwrap_or_default();
                        if !artist_tokens_match(artist_name, it, ia) {
                            continue;
                        }
                        let it_norm = deep_normalize_title(it, artist_name);
                        if it_norm == clean_title || token_jaccard(&it_norm, clean_title) >= 0.75 {
                            return false;
                        }
                    }
                }
            }
        }
    }
    true
}

fn sc_track_to_app_track(sc: ScTrack, fallback_artist: Option<&str>) -> Track {
    let artist_display = if let Some(a) = fallback_artist {
        if sc.artist.is_empty() || !artist_tokens_match(a, "", &sc.artist) {
            if sc.artist.is_empty() {
                a.to_string()
            } else {
                format!("{a} • {}", sc.artist)
            }
        } else {
            sc.artist.clone()
        }
    } else if sc.artist.is_empty() {
        "SoundCloud".to_string()
    } else {
        sc.artist.clone()
    };

    Track {
        id: format!("sc:{}", sc.id),
        title: sc.title,
        artist: artist_display,
        artist_id: String::new(),
        album_id: sc.permalink_url,
        album_name: "SoundCloud • Анрелиз".to_string(),
        cover_url: sc.artwork_url,
        duration_ms: sc.duration_ms,
    }
}

struct RankedUnreleased {
    track: Track,
    norm_key: String,
    score: i32,
    likes: u64,
}

/// Строгий поиск ТОЛЬКО реально невышедших чистых анрелизов артиста (SoundCloud + YouTube):
/// - Собирает и кэширует полную базу официальных треков артиста (Spotify + альбомы + Deezer/iTunes).
/// - Глубокая нормализация + нечёткое исключение (exact / containment > 4 / Jaccard >= 75%).
/// - Чёрный список стоп-слов (сниппеты, live, slowed/reverb, биты, войс-теги, `t.me/`/`tg:`/`telegram`).
/// - Фильтр длительности `80 сек .. 7 мин`.
/// - Скоринг чистых версий (`CDQ`, `no tag`, `untagged`, `OG`, `full`, `master`, `demo`, `studio`, `likes/plays`).
/// - Дедупликация: для каждого анрелиза остаётся ровно 1 лучший вариант.
pub async fn search_artist_unreleased_filtered(
    artist_id: Option<&str>,
    artist_name: &str,
    official_titles: &[String],
    album_refs: &[(String, String, String)],
    session: Option<&crate::library::Session>,
) -> Vec<Track> {
    let name = artist_name.trim();
    if name.is_empty() {
        return Vec::new();
    }

    let q_unrel = format!("{name} unreleased");
    let q_cdq = format!("{name} cdq");
    let q_ru = format!("{name} анрелиз");
    let q_yt = format!("{name} unreleased full");

    let (official_norms, sc_unrel, sc_cdq, sc_ru, yt_unrel) = tokio::join!(
        collect_official_catalog_cached(artist_id, name, official_titles, album_refs, session),
        search_tracks(&q_unrel, 20),
        search_tracks(&q_cdq, 15),
        search_tracks(&q_ru, 15),
        audio_source::search_unreleased_youtube(&q_yt, 10),
    );

    let mut best_by_key: HashMap<String, RankedUnreleased> = HashMap::new();
    let mut seen_sc_ids: HashSet<String> = HashSet::new();

    for sc in sc_unrel
        .into_iter()
        .chain(sc_cdq.into_iter())
        .chain(sc_ru.into_iter())
    {
        if !seen_sc_ids.insert(sc.id.clone()) {
            continue;
        }
        // Жёсткий фильтр длительности: 80 сек .. 7 мин
        if sc.duration_ms < MIN_UNRELEASED_DUR_MS || sc.duration_ms > MAX_UNRELEASED_DUR_MS {
            continue;
        }
        // Официально дистрибутируемые треки с коммерческим ISRC/UPC-кодом — это уже вышедшие релизы
        if sc.has_official_isrc {
            continue;
        }
        // Верифицированный аккаунт артиста/лейбла: пропускаем официальные релизы и фиты,
        // если в названии явно не указано unreleased/анрелиз/demo/leak
        if sc.uploader_verified {
            let t_lc = sc.title.to_lowercase();
            let explicit_unrel = t_lc.contains("unreleased")
                || t_lc.contains("анрелиз")
                || t_lc.contains("demo")
                || t_lc.contains("leak");
            if !explicit_unrel {
                continue;
            }
        }
        if !artist_tokens_match(name, &sc.title, &sc.artist) {
            continue;
        }
        if has_junk_or_voicetag_stopwords(&sc.title, &sc.description, &sc.tag_list, &sc.artist) {
            continue;
        }
        if is_official_fuzzy_match(&sc.title, name, &official_norms) {
            continue;
        }
        let norm_key = deep_normalize_title(&sc.title, name);
        if norm_key.chars().count() < 2 {
            continue;
        }
        let dedup_key = {
            let lat = audio_source::translit_ru_to_lat_pub(&norm_key);
            if lat.is_empty() {
                norm_key.clone()
            } else {
                lat
            }
        };
        let score = score_clean_unreleased(
            &sc.title,
            &sc.description,
            &sc.tag_list,
            sc.likes_count,
            sc.playback_count,
            true,
        );
        let likes = sc.likes_count;
        let cand = RankedUnreleased {
            track: sc_track_to_app_track(sc, Some(name)),
            norm_key,
            score,
            likes,
        };
        best_by_key
            .entry(dedup_key)
            .and_modify(|existing| {
                if (cand.score, cand.likes) > (existing.score, existing.likes) {
                    *existing = RankedUnreleased {
                        track: cand.track.clone(),
                        norm_key: cand.norm_key.clone(),
                        score: cand.score,
                        likes: cand.likes,
                    };
                }
            })
            .or_insert(cand);
    }

    for yt in yt_unrel {
        if yt.duration_ms < MIN_UNRELEASED_DUR_MS || yt.duration_ms > MAX_UNRELEASED_DUR_MS {
            continue;
        }
        if !artist_tokens_match(name, &yt.title, &yt.artist) {
            continue;
        }
        if has_junk_or_voicetag_stopwords(&yt.title, "", "", &yt.artist) {
            continue;
        }
        if is_official_fuzzy_match(&yt.title, name, &official_norms) {
            continue;
        }
        let norm_key = deep_normalize_title(&yt.title, name);
        if norm_key.chars().count() < 2 {
            continue;
        }
        let dedup_key = {
            let lat = audio_source::translit_ru_to_lat_pub(&norm_key);
            if lat.is_empty() {
                norm_key.clone()
            } else {
                lat
            }
        };
        let score = score_clean_unreleased(&yt.title, "", "", 0, 0, false);
        let cand = RankedUnreleased {
            track: yt,
            norm_key,
            score,
            likes: 0,
        };
        best_by_key
            .entry(dedup_key)
            .and_modify(|existing| {
                if (cand.score, cand.likes) > (existing.score, existing.likes) {
                    *existing = RankedUnreleased {
                        track: cand.track.clone(),
                        norm_key: cand.norm_key.clone(),
                        score: cand.score,
                        likes: cand.likes,
                    };
                }
            })
            .or_insert(cand);
    }

    let mut ranked: Vec<RankedUnreleased> = best_by_key.into_values().collect();
    ranked.sort_by(|a, b| b.score.cmp(&a.score).then_with(|| b.likes.cmp(&a.likes)));
    ranked.truncate(20);

    // Финальная страховка на топ-10 выживших кандидатах: проверяем точный поиск официального релиза
    let mut verified: Vec<Track> = Vec::with_capacity(ranked.len());
    let mut check_set = JoinSet::new();
    let check_limit = ranked.len().min(10);
    let oauth_owned = session.and_then(|s| s.oauth()).cloned();
    for (idx, item) in ranked.iter().take(check_limit).enumerate() {
        let a_owned = name.to_string();
        let t_owned = item.norm_key.clone();
        let oauth_c = oauth_owned.clone();
        check_set.spawn(async move {
            let is_clean =
                verify_not_officially_released_send(&a_owned, &t_owned, oauth_c.as_ref()).await;
            (idx, is_clean)
        });
    }
    let mut allowed = vec![true; ranked.len()];
    let deadline = tokio::time::Instant::now() + Duration::from_millis(2800);
    while tokio::time::Instant::now() < deadline {
        let rem = deadline.saturating_duration_since(tokio::time::Instant::now());
        match tokio::time::timeout(rem, check_set.join_next()).await {
            Ok(Some(Ok((idx, is_clean)))) => {
                if let Some(slot) = allowed.get_mut(idx) {
                    *slot = is_clean;
                }
            }
            Ok(Some(Err(_))) => {}
            Ok(None) | Err(_) => {
                check_set.abort_all();
                break;
            }
        }
    }

    // Если активна Web-сессия Spotify (без OAuth), дополнительно проверяем топ-5 выживших через webapi
    if oauth_owned.is_none() {
        if let Some(sess) = session {
            let web_deadline = tokio::time::Instant::now() + Duration::from_millis(2200);
            for (idx, item) in ranked.iter().take(5).enumerate() {
                if !allowed.get(idx).copied().unwrap_or(true)
                    || tokio::time::Instant::now() >= web_deadline
                {
                    continue;
                }
                let hits =
                    crate::library::search_exact_spotify_release(name, &item.norm_key, sess).await;
                for h in hits {
                    if !artist_tokens_match(name, &h.title, &h.artist) {
                        continue;
                    }
                    let h_norm = deep_normalize_title(&h.title, name);
                    if h_norm == item.norm_key || token_jaccard(&h_norm, &item.norm_key) >= 0.75 {
                        if let Some(slot) = allowed.get_mut(idx) {
                            *slot = false;
                        }
                        break;
                    }
                }
            }
        }
    }

    for (idx, item) in ranked.into_iter().enumerate() {
        if allowed.get(idx).copied().unwrap_or(true) {
            verified.push(item.track);
        }
    }

    verified
}

/// Упрощённая обёртка для поиска анрелизов артиста без активной сессии Spotify.
#[allow(dead_code)]
pub async fn search_artist_unreleased(
    artist_name: &str,
    official_titles: &[String],
) -> Vec<Track> {
    search_artist_unreleased_filtered(None, artist_name, official_titles, &[], None).await
}

/// Глобальный поиск анрелизов и треков на SoundCloud (+ YouTube unreleased).
pub async fn search_global_unreleased(query: &str) -> Vec<Track> {
    let q = query.trim();
    if q.is_empty() {
        return Vec::new();
    }
    let q_yt = if q.to_lowercase().contains("unreleased") || q.to_lowercase().contains("анрелиз") {
        q.to_string()
    } else {
        format!("{q} unreleased")
    };

    let (sc_list, yt_list) = tokio::join!(
        search_tracks(q, 15),
        audio_source::search_unreleased_youtube(&q_yt, 8),
    );

    let mut out = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();

    for sc in sc_list {
        if sc.duration_ms < MIN_UNRELEASED_DUR_MS || sc.duration_ms > MAX_UNRELEASED_DUR_MS {
            continue;
        }
        if has_junk_or_voicetag_stopwords(&sc.title, &sc.description, &sc.tag_list, &sc.artist) {
            continue;
        }
        let key = deep_normalize_title(&sc.title, "");
        if !key.is_empty() && !seen.insert(key) {
            continue;
        }
        out.push(sc_track_to_app_track(sc, None));
    }
    for yt in yt_list {
        if yt.duration_ms < MIN_UNRELEASED_DUR_MS || yt.duration_ms > MAX_UNRELEASED_DUR_MS {
            continue;
        }
        if has_junk_or_voicetag_stopwords(&yt.title, "", "", &yt.artist) {
            continue;
        }
        let key = deep_normalize_title(&yt.title, "");
        if !key.is_empty() && !seen.insert(key) {
            continue;
        }
        out.push(yt);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_official_tracks_and_normalizes_unreleased_titles() {
        let official = vec![
            deep_normalize_title("Let It Show", "ALBLAK 52"),
            deep_normalize_title("YEEI 2 (feat. FRIENDLY THUG 52 NGG)", "ALBLAK 52"),
            deep_normalize_title("Спокойной ночи (feat. Скриптонит)", "ALBLAK 52"),
            deep_normalize_title("Top Dawg (feat. ALBLAK 52)", "ALBLAK 52"),
        ];

        // Точное и скобочное совпадение
        assert!(is_official_fuzzy_match(
            "ALBLAK 52 - Let It Show [Official Audio] (CDQ)",
            "ALBLAK 52",
            &official
        ));
        // Вхождение > 4 символов
        assert!(is_official_fuzzy_match(
            "ALBLAK 52 - Спокойной ночи (feat. Скриптонит & FRIENDLY THUG 52 NGG)",
            "ALBLAK 52",
            &official
        ));
        // Jaccard >= 75%
        assert!(is_official_fuzzy_match(
            "Top Dawg {Unreleased Full} - ALBLAK 52",
            "ALBLAK 52",
            &official
        ));
        // Реальный невышедший трек не должен отбрасываться
        assert!(!is_official_fuzzy_match(
            "ALBLAK 52 - Night City (Unreleased CDQ No Tag)",
            "ALBLAK 52",
            &official
        ));
        assert!(artist_tokens_match(
            "ALBLAK 52",
            "ALBLAK 52 - Night City Unreleased",
            "sc_leaks"
        ));
        assert!(!artist_tokens_match(
            "ALBLAK 52",
            "Random Rock Ballad",
            "unrelated_user"
        ));
    }

    #[test]
    fn blocks_voicetags_snippets_edits_and_allows_clean_untagged() {
        assert!(has_junk_or_voicetag_stopwords(
            "Playboi Carti - Cancun (Snippet)",
            "",
            "",
            "leaker"
        ));
        assert!(has_junk_or_voicetag_stopwords(
            "ALBLAK 52 - Track (Slowed + Reverb)",
            "",
            "",
            "user"
        ));
        assert!(has_junk_or_voicetag_stopwords(
            "ALBLAK 52 - Unreleased Full",
            "Больше сливов в t.me/leaks52 подпишись!",
            "",
            "tg_channel"
        ));
        assert!(has_junk_or_voicetag_stopwords(
            "DJ Smoke - ALBLAK 52 Exclusive",
            "",
            "tagged",
            "dj_smoke"
        ));
        assert!(has_junk_or_voicetag_stopwords(
            "ALBLAK 52 Type Beat 2025",
            "",
            "",
            "producer"
        ));
        // Чистая версия без войс-тегов (CDQ / No Tag / Untagged) должна проходить!
        assert!(!has_junk_or_voicetag_stopwords(
            "ALBLAK 52 - Night City (CDQ No Tag Full)",
            "Studio demo untagged",
            "unreleased cdq untagged",
            "archive52"
        ));
    }

    #[test]
    fn ranks_clean_cdq_high_ratio_above_low_quality_duplicate() {
        let clean = score_clean_unreleased(
            "Carti - Molly (CDQ No Tag OG Full)",
            "studio master",
            "untagged cdq",
            450,
            5000,
            true,
        );
        let plain = score_clean_unreleased("Carti - Molly", "", "", 5, 4000, true);
        assert!(clean > plain + 80);
    }

    #[test]
    fn upgrades_soundcloud_artwork_to_500px() {
        assert_eq!(
            upgrade_artwork_url("https://i1.sndcdn.com/artworks-abc-large.jpg"),
            "https://i1.sndcdn.com/artworks-abc-t500x500.jpg"
        );
    }

    #[tokio::test]
    #[ignore]
    async fn live_search_artist_unreleased_soundcloud() {
        for artist in ["Playboi Carti", "ALBLAK 52", "Juice WRLD"] {
            let tracks = super::search_artist_unreleased_filtered(
                None,
                artist,
                &[],
                &[],
                None,
            )
            .await;
            println!("=== LIVE UNRELEASED [{artist}] count={} ===", tracks.len());
            for t in tracks.iter().take(6) {
                println!(
                    "  - [{}] {} | {} ({}s)",
                    t.id,
                    t.title,
                    t.artist,
                    t.duration_ms / 1000
                );
            }
        }
    }
}
