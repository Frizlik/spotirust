//! Полностью изолированный провайдер Яндекс Музыки (`ActiveProvider::Yandex`).
//! Все сессии и кэш хранятся строго в `%APPDATA%\spotirust\yandex\`.
//! Все ID треков/артистов/альбомов/плейлистов имеют префикс `ym:`, чтобы никогда не смешиваться со Spotify.

use crate::artist::{ArtistAlbum, ArtistProfile, ArtistTrack, RelatedArtist};
use crate::auth;
use crate::spotify::{Album, Playlist, SpotifyArtistItem, SpotifySearchResult, Track};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::Duration;

const YM_API_BASE: &str = "https://api.music.yandex.net";
const YM_CLIENT_HEADER: &str = "YandexMusicAndroid/24023621";
const YM_UA: &str = "Yandex-Music-API";

#[derive(Serialize, Deserialize, Default, Clone, Debug, PartialEq)]
pub struct YandexSession {
    pub access_token: String,
    #[serde(default)]
    pub uid: u64,
    #[serde(default)]
    pub login: String,
    #[serde(default)]
    pub display_name: String,
}

fn yandex_session_path() -> PathBuf {
    auth::yandex_dir().join("yandex_session.json")
}

fn cached_yandex_session() -> &'static std::sync::RwLock<Option<YandexSession>> {
    static CACHE: OnceLock<std::sync::RwLock<Option<YandexSession>>> = OnceLock::new();
    CACHE.get_or_init(|| std::sync::RwLock::new(None))
}

pub fn load_saved_session() -> Option<YandexSession> {
    if let Ok(g) = cached_yandex_session().read() {
        if let Some(ref s) = *g {
            return Some(s.clone());
        }
    }
    let data = std::fs::read_to_string(yandex_session_path()).ok()?;
    let sess: YandexSession = serde_json::from_str(&data).ok()?;
    if sess.access_token.trim().is_empty() {
        None
    } else {
        if let Ok(mut g) = cached_yandex_session().write() {
            *g = Some(sess.clone());
        }
        Some(sess)
    }
}

pub fn save_session(sess: &YandexSession) {
    if let Ok(mut g) = cached_yandex_session().write() {
        *g = Some(sess.clone());
    }
    if let Ok(json) = serde_json::to_string_pretty(sess) {
        let _ = std::fs::write(yandex_session_path(), json);
    }
}

pub fn clear_session() {
    if let Ok(mut g) = cached_yandex_session().write() {
        *g = None;
    }
    let _ = std::fs::remove_file(yandex_session_path());
    let _ = std::fs::remove_dir_all(auth::yandex_dir().join("browser_profile"));
}

fn http_client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .user_agent(YM_UA)
            .tcp_nodelay(true)
            .tcp_keepalive(Duration::from_secs(30))
            .pool_idle_timeout(Duration::from_secs(90))
            .pool_max_idle_per_host(16)
            .connect_timeout(Duration::from_secs(3))
            .timeout(Duration::from_secs(10))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new())
    })
}

pub fn ym_cover_url(raw: &str, size: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let with_size = trimmed.replace("%%", size);
    if with_size.starts_with("http://") || with_size.starts_with("https://") {
        with_size
    } else if with_size.starts_with("//") {
        format!("https:{with_size}")
    } else {
        format!("https://{with_size}")
    }
}

pub fn strip_ym_prefix(id: &str) -> &str {
    id.trim().strip_prefix("ym:").unwrap_or(id.trim())
}

pub fn is_ym_id(id: &str) -> bool {
    id.trim().starts_with("ym:")
}

fn auth_header(token: &str) -> String {
    let clean = token.trim();
    if clean.starts_with("OAuth ") || clean.starts_with("Bearer ") {
        clean.to_string()
    } else {
        format!("OAuth {clean}")
    }
}

async fn ym_get_json(path_and_query: &str, token: &str) -> Result<serde_json::Value, String> {
    let url = if path_and_query.starts_with("http") {
        path_and_query.to_string()
    } else {
        format!("{YM_API_BASE}{path_and_query}")
    };
    let resp = http_client()
        .get(&url)
        .header("Authorization", auth_header(token))
        .header("X-Yandex-Music-Client", YM_CLIENT_HEADER)
        .header("Accept-Language", "ru")
        .send()
        .await
        .map_err(|e| format!("Ошибка сети Яндекс Музыки: {e}"))?;
    let status = resp.status();
    if status.as_u16() == 401 || status.as_u16() == 403 {
        return Err("Токен Яндекс Музыки недействителен или устарел. Войди заново.".into());
    }
    if !status.is_success() {
        return Err(format!("Яндекс Музыка вернула HTTP {}", status.as_u16()));
    }
    resp.json::<serde_json::Value>()
        .await
        .map_err(|e| format!("Ошибка ответа Яндекс Музыки: {e}"))
}

async fn ym_post_form_json(
    path_and_query: &str,
    token: &str,
    form: &[(&str, String)],
) -> Result<serde_json::Value, String> {
    let url = format!("{YM_API_BASE}{path_and_query}");
    let resp = http_client()
        .post(&url)
        .header("Authorization", auth_header(token))
        .header("X-Yandex-Music-Client", YM_CLIENT_HEADER)
        .header("Accept-Language", "ru")
        .form(form)
        .send()
        .await
        .map_err(|e| format!("Ошибка сети Яндекс Музыки: {e}"))?;
    let status = resp.status();
    if status.as_u16() == 401 || status.as_u16() == 403 {
        return Err("Токен Яндекс Музыки недействителен или устарел. Войди заново.".into());
    }
    if !status.is_success() {
        return Err(format!("Яндекс Музыка вернула HTTP {}", status.as_u16()));
    }
    resp.json::<serde_json::Value>()
        .await
        .map_err(|e| format!("Ошибка ответа Яндекс Музыки: {e}"))
}

fn json_id_string(val: &serde_json::Value) -> String {
    if let Some(s) = val.as_str() {
        s.trim().to_string()
    } else if let Some(n) = val.as_u64() {
        n.to_string()
    } else if let Some(n) = val.as_i64() {
        n.to_string()
    } else {
        String::new()
    }
}

pub fn parse_ym_track(v: &serde_json::Value) -> Option<Track> {
    let raw_id = json_id_string(&v["id"]);
    if raw_id.is_empty() {
        return None;
    }
    let mut title = v["title"].as_str().unwrap_or_default().trim().to_string();
    if title.is_empty() {
        return None;
    }
    if let Some(ver) = v["version"].as_str().map(str::trim).filter(|s| !s.is_empty()) {
        if !title.to_lowercase().contains(&ver.to_lowercase()) {
            title = format!("{title} ({ver})");
        }
    }

    let artists_arr = v["artists"].as_array();
    let artist = artists_arr
        .map(|arr| {
            arr.iter()
                .filter_map(|a| a["name"].as_str().map(str::trim))
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join(", ")
        })
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Неизвестный исполнитель".to_string());

    let artist_id = artists_arr
        .and_then(|arr| arr.first())
        .map(|a| json_id_string(&a["id"]))
        .filter(|s| !s.is_empty())
        .map(|id| format!("ym:{id}"))
        .unwrap_or_default();

    let first_album = v["albums"].as_array().and_then(|arr| arr.first());
    let album_id = first_album
        .map(|a| json_id_string(&a["id"]))
        .filter(|s| !s.is_empty())
        .map(|id| format!("ym:{id}"))
        .unwrap_or_default();
    let album_name = first_album
        .and_then(|a| a["title"].as_str())
        .unwrap_or_default()
        .to_string();

    let cover_raw = v["coverUri"]
        .as_str()
        .or_else(|| v["ogImage"].as_str())
        .or_else(|| first_album.and_then(|a| a["coverUri"].as_str()))
        .or_else(|| first_album.and_then(|a| a["ogImage"].as_str()))
        .unwrap_or_default();
    let cover_url = ym_cover_url(cover_raw, "400x400");
    let duration_ms = v["durationMs"].as_u64().unwrap_or(0);

    Some(Track {
        id: format!("ym:{raw_id}"),
        title,
        artist,
        artist_id,
        album_id,
        album_name,
        cover_url,
        duration_ms,
    })
}

fn parse_ym_playlist(v: &serde_json::Value, fallback_uid: u64) -> Option<Playlist> {
    let kind = json_id_string(&v["kind"]);
    if kind.is_empty() {
        return None;
    }
    let owner_uid = json_id_string(&v["owner"]["uid"]);
    let uid_str = if !owner_uid.is_empty() {
        owner_uid
    } else if !json_id_string(&v["uid"]).is_empty() {
        json_id_string(&v["uid"])
    } else if fallback_uid > 0 {
        fallback_uid.to_string()
    } else {
        return None;
    };

    let name = v["title"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Плейлист")
        .to_string();
    let owner = v["owner"]["name"]
        .as_str()
        .or_else(|| v["owner"]["login"].as_str())
        .unwrap_or("Яндекс Музыка")
        .to_string();
    let cover_raw = v["cover"]["uri"]
        .as_str()
        .or_else(|| {
            v["cover"]["itemsUri"]
                .as_array()
                .and_then(|arr| arr.first())
                .and_then(|x| x.as_str())
        })
        .or_else(|| v["ogImage"].as_str())
        .unwrap_or_default();
    let cover_url = ym_cover_url(cover_raw, "400x400");
    let tracks_total = v["trackCount"].as_u64().unwrap_or(0);

    Some(Playlist {
        id: format!("ym:{uid_str}:{kind}"),
        name,
        owner,
        cover_url,
        tracks_total,
    })
}

fn parse_ym_album(v: &serde_json::Value) -> Option<(Album, String, String)> {
    let raw_id = json_id_string(&v["id"]);
    if raw_id.is_empty() {
        return None;
    }
    let name = v["title"].as_str().unwrap_or("Альбом").trim().to_string();
    let artist = v["artists"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|a| a["name"].as_str())
                .collect::<Vec<_>>()
                .join(", ")
        })
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Неизвестный исполнитель".to_string());
    let cover_raw = v["coverUri"]
        .as_str()
        .or_else(|| v["ogImage"].as_str())
        .unwrap_or_default();
    let cover_url = ym_cover_url(cover_raw, "400x400");
    let year = v["year"]
        .as_u64()
        .map(|y| y.to_string())
        .or_else(|| {
            v["releaseDate"]
                .as_str()
                .and_then(|d| d.split('-').next())
                .map(ToString::to_string)
        })
        .unwrap_or_default();
    let rtype = match v["type"].as_str().unwrap_or("album") {
        "single" => "Сингл",
        "compilation" => "Сборник",
        "podcast" => "Подкаст",
        _ => "Альбом",
    }
    .to_string();

    Some((
        Album {
            id: format!("ym:{raw_id}"),
            name,
            artist,
            cover_url,
        },
        year,
        rtype,
    ))
}

/// Проверяет OAuth-токен Яндекс Музыки и возвращает заполненную сессию (uid, login, display_name).
pub async fn verify_token(raw_token: &str) -> Result<YandexSession, String> {
    let clean = raw_token
        .trim()
        .trim_start_matches("OAuth ")
        .trim_start_matches("Bearer ")
        .trim()
        .to_string();
    if clean.len() < 16 {
        return Err("Слишком короткий OAuth-токен Яндекс Музыки.".into());
    }
    let json = ym_get_json("/account/status", &clean).await?;
    let acc = &json["result"]["account"];
    let uid = acc["uid"].as_u64().unwrap_or(0);
    if uid == 0 {
        return Err("Не удалось получить профиль Яндекс Музыки (возможно, токен истёк).".into());
    }
    let login = acc["login"].as_str().unwrap_or_default().to_string();
    let display_name = acc["displayName"]
        .as_str()
        .or_else(|| acc["fullName"].as_str())
        .or_else(|| acc["firstName"].as_str())
        .or_else(|| acc["login"].as_str())
        .unwrap_or("Яндекс Музыка")
        .trim()
        .to_string();

    Ok(YandexSession {
        access_token: clean,
        uid,
        login,
        display_name: if display_name.is_empty() {
            "Яндекс Музыка".to_string()
        } else {
            display_name
        },
    })
}

pub async fn connect_with_token(raw_token: &str) -> Result<YandexSession, String> {
    let sess = verify_token(raw_token).await?;
    save_session(&sess);
    Ok(sess)
}

pub async fn connect_auto_with_status<F>(mut on_status: F) -> Result<YandexSession, String>
where
    F: FnMut(String),
{
    let tok = crate::cookies::capture_yandex_token_via_browser(&mut on_status).await?;
    on_status("Токен получен! Проверяю аккаунт Яндекс Музыки...".to_string());
    let sess = verify_token(&tok).await?;
    save_session(&sess);
    Ok(sess)
}

pub async fn get_profile_name(sess: &YandexSession) -> Option<String> {
    if let Ok(fresh) = verify_token(&sess.access_token).await {
        save_session(&fresh);
        return Some(fresh.display_name);
    }
    if !sess.display_name.trim().is_empty() {
        Some(sess.display_name.clone())
    } else if !sess.login.trim().is_empty() {
        Some(sess.login.clone())
    } else {
        Some("Яндекс Музыка".to_string())
    }
}

pub async fn get_all_user_playlists(sess: &YandexSession) -> Result<Vec<Playlist>, String> {
    let path = format!("/users/{}/playlists/list", sess.uid);
    let json = ym_get_json(&path, &sess.access_token).await?;
    let mut out = Vec::new();
    if let Some(items) = json["result"].as_array() {
        for item in items {
            if let Some(pl) = parse_ym_playlist(item, sess.uid) {
                out.push(pl);
            }
        }
    }
    Ok(out)
}

pub async fn get_all_liked_tracks<F>(
    sess: &YandexSession,
    mut on_progress: F,
) -> Result<Vec<Track>, String>
where
    F: FnMut(usize, u64),
{
    let path = format!("/users/{}/likes/tracks", sess.uid);
    let json = ym_get_json(&path, &sess.access_token).await?;
    let raw_refs = json["result"]["library"]["tracks"]
        .as_array()
        .cloned()
        .unwrap_or_default();

    let total = raw_refs.len() as u64;
    if raw_refs.is_empty() {
        on_progress(0, 0);
        return Ok(Vec::new());
    }

    let id_pairs: Vec<String> = raw_refs
        .iter()
        .filter_map(|item| {
            let tid = json_id_string(&item["id"]);
            if tid.is_empty() {
                return None;
            }
            let aid = json_id_string(&item["albumId"]);
            if aid.is_empty() {
                Some(tid)
            } else {
                Some(format!("{tid}:{aid}"))
            }
        })
        .collect();

    let mut out = Vec::with_capacity(id_pairs.len());
    for chunk in id_pairs.chunks(100) {
        let joined = chunk.join(",");
        match ym_post_form_json("/tracks", &sess.access_token, &[("track-ids", joined)]).await {
            Ok(resp) => {
                if let Some(arr) = resp["result"].as_array() {
                    for tr_val in arr {
                        if let Some(tr) = parse_ym_track(tr_val) {
                            out.push(tr);
                        }
                    }
                }
            }
            Err(e) => {
                if out.is_empty() {
                    return Err(e);
                }
                break;
            }
        }
        on_progress(out.len(), total);
    }

    Ok(out)
}

pub async fn get_all_playlist_tracks<F>(
    playlist_id: &str,
    sess: &YandexSession,
    mut on_progress: F,
) -> Result<Vec<Track>, String>
where
    F: FnMut(usize, u64),
{
    let clean = strip_ym_prefix(playlist_id);
    let (owner_uid, kind) = if let Some((u, k)) = clean.split_once(':') {
        (u.to_string(), k.to_string())
    } else {
        (sess.uid.to_string(), clean.to_string())
    };
    let path = format!("/users/{owner_uid}/playlists/{kind}");
    let json = ym_get_json(&path, &sess.access_token).await?;
    let items = json["result"]["tracks"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let total = items.len() as u64;
    let mut out = Vec::with_capacity(items.len());
    let mut missing_ids = Vec::new();
    for entry in &items {
        let track_node = if entry["track"].is_object() {
            &entry["track"]
        } else {
            entry
        };
        if let Some(tr) = parse_ym_track(track_node) {
            out.push(tr);
        } else {
            let tid = json_id_string(&entry["id"]);
            if !tid.is_empty() {
                let aid = json_id_string(&entry["albumId"]);
                if aid.is_empty() {
                    missing_ids.push(tid);
                } else {
                    missing_ids.push(format!("{tid}:{aid}"));
                }
            }
        }
    }
    if !missing_ids.is_empty() {
        for chunk in missing_ids.chunks(100) {
            if let Ok(resp) = ym_post_form_json(
                "/tracks",
                &sess.access_token,
                &[("track-ids", chunk.join(","))],
            )
            .await
            {
                if let Some(arr) = resp["result"].as_array() {
                    for tv in arr {
                        if let Some(tr) = parse_ym_track(tv) {
                            out.push(tr);
                        }
                    }
                }
            }
        }
    }
    on_progress(out.len(), total.max(out.len() as u64));
    Ok(out)
}

pub async fn get_made_for_you_mixes(sess: &YandexSession) -> Vec<Playlist> {
    let Ok(json) = ym_get_json("/landing3?blocks=personalplaylists", &sess.access_token).await
    else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    if let Some(blocks) = json["result"]["blocks"].as_array() {
        for b in blocks {
            if let Some(entities) = b["entities"].as_array() {
                for ent in entities {
                    let pl_data = &ent["data"]["data"];
                    let node = if pl_data.is_object() {
                        pl_data
                    } else {
                        &ent["data"]
                    };
                    if let Some(pl) = parse_ym_playlist(node, sess.uid) {
                        if seen.insert(pl.id.clone()) {
                            out.push(pl);
                        }
                    }
                }
            }
        }
    }
    out
}

pub async fn get_new_releases(sess: &YandexSession) -> Result<Vec<Album>, String> {
    let json = ym_get_json("/landing3?blocks=new-releases", &sess.access_token).await?;
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    if let Some(blocks) = json["result"]["blocks"].as_array() {
        for b in blocks {
            if let Some(entities) = b["entities"].as_array() {
                for ent in entities {
                    let node = &ent["data"];
                    if let Some((alb, _, _)) = parse_ym_album(node) {
                        if seen.insert(alb.id.clone()) {
                            out.push(alb);
                        }
                    }
                }
            }
        }
    }
    Ok(out)
}

pub async fn search_all(query: &str, sess: &YandexSession) -> Result<SpotifySearchResult, String> {
    let q = query.trim();
    if q.is_empty() {
        return Ok(SpotifySearchResult::default());
    }
    let path = format!(
        "/search?text={}&page=0&type=all&nocorrect=false",
        urlencoding::encode(q)
    );
    let json = ym_get_json(&path, &sess.access_token).await?;
    let res = &json["result"];

    let mut tracks = Vec::new();
    if let Some(arr) = res["tracks"]["results"].as_array() {
        for item in arr {
            if let Some(tr) = parse_ym_track(item) {
                tracks.push(tr);
            }
        }
    }

    let mut artists = Vec::new();
    if let Some(arr) = res["artists"]["results"].as_array() {
        for a in arr {
            let aid = json_id_string(&a["id"]);
            let name = a["name"].as_str().unwrap_or_default().trim().to_string();
            if aid.is_empty() || name.is_empty() {
                continue;
            }
            let cover_raw = a["cover"]["uri"]
                .as_str()
                .or_else(|| a["ogImage"].as_str())
                .unwrap_or_default();
            artists.push(SpotifyArtistItem {
                id: format!("ym:{aid}"),
                name,
                image_url: ym_cover_url(cover_raw, "400x400"),
                followers: a["likesCount"]
                    .as_u64()
                    .or_else(|| a["counts"]["tracks"].as_u64())
                    .unwrap_or(0),
            });
        }
    }

    let mut albums = Vec::new();
    if let Some(arr) = res["albums"]["results"].as_array() {
        for al in arr {
            if let Some(parsed) = parse_ym_album(al) {
                albums.push(parsed);
            }
        }
    }

    let mut playlists = Vec::new();
    if let Some(arr) = res["playlists"]["results"].as_array() {
        for pl in arr {
            if let Some(parsed) = parse_ym_playlist(pl, sess.uid) {
                playlists.push(parsed);
            }
        }
    }

    Ok(SpotifySearchResult {
        tracks,
        artists,
        albums,
        playlists,
    })
}

pub async fn search_artist_id(name: &str, sess: &YandexSession) -> Option<String> {
    let q = name.trim();
    if q.is_empty() {
        return None;
    }
    let path = format!(
        "/search?text={}&page=0&type=artist&nocorrect=false",
        urlencoding::encode(q)
    );
    let json = ym_get_json(&path, &sess.access_token).await.ok()?;
    let arr = json["result"]["artists"]["results"].as_array()?;
    let best = arr
        .iter()
        .filter(|a| {
            a["name"]
                .as_str()
                .map(|an| crate::artist::artist_names_match(an, q))
                .unwrap_or(false)
        })
        .max_by_key(|a| a["likesCount"].as_u64().unwrap_or(0))
        .or_else(|| {
            arr.iter()
                .filter(|a| {
                    a["name"]
                        .as_str()
                        .map(|an| crate::artist::artist_names_match_profile(an, q))
                        .unwrap_or(false)
                })
                .max_by_key(|a| a["likesCount"].as_u64().unwrap_or(0))
        })?;
    let aid = json_id_string(&best["id"]);
    if aid.is_empty() {
        None
    } else {
        Some(format!("ym:{aid}"))
    }
}

fn ym_album_release_date(v: &serde_json::Value, fallback_year: &str) -> String {
    if let Some(rd) = v["releaseDate"].as_str().map(str::trim).filter(|s| s.len() >= 4) {
        // Формат Яндекса обычно "2025-11-14T00:00:00+03:00" или "2025-11-14" -> берём YYYY-MM-DD
        return rd.chars().take(10).collect();
    }
    if !fallback_year.is_empty() {
        format!("{fallback_year}-00-00")
    } else {
        String::new()
    }
}

pub async fn fetch_artist_profile(
    artist_name: &str,
    ym_artist_id: Option<&str>,
    sess: &YandexSession,
) -> Result<ArtistProfile, String> {
    let clean_name = crate::artist::primary_artist_name(artist_name);

    // Параллельно опрашиваем Яндекс Музыку и бесплатный Deezer API, чтобы подтянуть свежие релизы
    // зарубежных и новых артистов (например, `lil maru`), отсутствующие в каталоге Яндекса.
    let ym_fut = async {
        let resolved_id = match ym_artist_id
            .map(str::trim)
            .filter(|id| is_ym_id(id) || id.chars().all(|c| c.is_ascii_digit()))
        {
            Some(id) if !id.is_empty() => strip_ym_prefix(id).to_string(),
            _ => match search_artist_id(&clean_name, sess).await {
                Some(found) => strip_ym_prefix(&found).to_string(),
                None => {
                    return Err(format!(
                        "Исполнитель «{clean_name}» не найден в Яндекс Музыке."
                    ))
                }
            },
        };

        let path = format!("/artists/{resolved_id}/brief-info");
        let json = ym_get_json(&path, &sess.access_token).await?;
        let res = &json["result"];
        let ar = &res["artist"];
        let name = ar["name"]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(&clean_name)
            .to_string();
        let cover_raw = ar["cover"]["uri"]
            .as_str()
            .or_else(|| ar["ogImage"].as_str())
            .unwrap_or_default();
        let image_url = ym_cover_url(cover_raw, "600x600");
        let fans_count = ar["likesCount"]
            .as_u64()
            .or_else(|| res["stats"]["lastMonthListeners"].as_u64())
            .unwrap_or(0);
        let listeners_label = if res["stats"]["lastMonthListeners"].as_u64().unwrap_or(0) > 0 {
            "слушателей в месяц (Яндекс)".to_string()
        } else {
            "лайков в Яндекс Музыке".to_string()
        };
        let fans_final = res["stats"]["lastMonthListeners"]
            .as_u64()
            .filter(|&n| n > 0)
            .unwrap_or(fans_count);
        let bio = ar["description"]["text"]
            .as_str()
            .unwrap_or_default()
            .to_string();

        let mut top_tracks = Vec::new();
        if let Some(arr) = res["popularTracks"].as_array() {
            for item in arr.iter().take(12) {
                if let Some(tr) = parse_ym_track(item) {
                    let explicit = item["contentWarning"].as_str() == Some("explicit");
                    top_tracks.push(ArtistTrack {
                        track: tr,
                        play_count: 0,
                        explicit,
                    });
                }
            }
        }

        let mut discography_dated: Vec<(ArtistAlbum, String)> = Vec::new();
        let mut seen_alb_id = HashSet::new();
        for key in ["albums", "alsoAlbums"] {
            if let Some(arr) = res[key].as_array() {
                for al in arr {
                    if let Some((album, release_year, record_type)) = parse_ym_album(al) {
                        if seen_alb_id.insert(album.id.clone()) {
                            let rdate = ym_album_release_date(al, &release_year);
                            discography_dated.push((
                                ArtistAlbum {
                                    album,
                                    release_year,
                                    record_type,
                                },
                                rdate,
                            ));
                        }
                    }
                }
            }
        }

        let mut related = Vec::new();
        if let Some(arr) = res["similarArtists"].as_array() {
            for r in arr.iter().take(12) {
                let rid = json_id_string(&r["id"]);
                let rname = r["name"].as_str().unwrap_or_default().trim().to_string();
                if rid.is_empty() || rname.is_empty() {
                    continue;
                }
                let rcov = r["cover"]["uri"]
                    .as_str()
                    .or_else(|| r["ogImage"].as_str())
                    .unwrap_or_default();
                related.push(RelatedArtist {
                    name: rname,
                    spotify_id: Some(format!("ym:{rid}")),
                    image_url: ym_cover_url(rcov, "400x400"),
                    fans_count: r["likesCount"].as_u64().unwrap_or(0),
                });
            }
        }

        Ok((
            name,
            image_url,
            fans_final,
            listeners_label,
            bio,
            top_tracks,
            discography_dated,
            related,
        ))
    };

    let (ym_res, dz_opt) = tokio::join!(
        ym_fut,
        crate::artist::fetch_deezer_artist_catalog(&clean_name)
    );

    match (ym_res, dz_opt) {
        (
            Ok((
                name,
                mut image_url,
                fans_final,
                listeners_label,
                bio,
                mut top_tracks,
                mut discography_dated,
                related,
            )),
            dz_opt,
        ) => {
            if let Some(dz) = dz_opt {
                if image_url.is_empty() {
                    image_url = dz.image_url;
                }
                // Приоритет у Яндекса; недостающие свежие релизы добираем из Deezer по нормализованному названию
                let mut seen_alb_titles: HashSet<String> = discography_dated
                    .iter()
                    .map(|(a, _)| crate::artist::normalize_catalog_title(&a.album.name))
                    .filter(|s| !s.is_empty())
                    .collect();
                for (dz_alb, dz_date) in dz.discography {
                    let norm = crate::artist::normalize_catalog_title(&dz_alb.album.name);
                    if norm.is_empty() || seen_alb_titles.insert(norm) {
                        discography_dated.push((dz_alb, dz_date));
                    }
                }
                // Дополняем популярные треки недостающими хитами из Deezer (приоритет у Яндекса)
                let mut seen_tr_titles: HashSet<String> = top_tracks
                    .iter()
                    .map(|t| crate::artist::normalize_catalog_title(&t.track.title))
                    .filter(|s| !s.is_empty())
                    .collect();
                for dz_tr in dz.top_tracks {
                    if top_tracks.len() >= 15 {
                        break;
                    }
                    let norm = crate::artist::normalize_catalog_title(&dz_tr.track.title);
                    if norm.is_empty() || seen_tr_titles.insert(norm) {
                        top_tracks.push(dz_tr);
                    }
                }
            }

            discography_dated.sort_by(|a, b| {
                b.1.cmp(&a.1)
                    .then_with(|| b.0.release_year.cmp(&a.0.release_year))
            });
            let discography: Vec<ArtistAlbum> =
                discography_dated.into_iter().map(|(a, _)| a).collect();
            let albums_count = discography.len() as u64;

            Ok(ArtistProfile {
                name,
                image_url,
                fans_count: fans_final,
                listeners_label,
                bio,
                albums_count,
                verified: fans_final >= 1000,
                top_tracks,
                discography,
                related,
            })
        }
        (Err(_), Some(dz)) => {
            let discography: Vec<ArtistAlbum> =
                dz.discography.into_iter().map(|(a, _)| a).collect();
            let albums_count = discography.len() as u64;
            Ok(ArtistProfile {
                name: dz.name,
                image_url: dz.image_url,
                fans_count: dz.fans_count,
                listeners_label: "подписчиков (Deezer)".to_string(),
                bio: String::new(),
                albums_count,
                verified: dz.fans_count >= 1000,
                top_tracks: dz.top_tracks,
                discography,
                related: Vec::new(),
            })
        }
        (Err(e), None) => Err(e),
    }
}

pub async fn get_album_tracks(
    album_id: &str,
    fallback_name: &str,
    fallback_cover: &str,
    sess: &YandexSession,
) -> Result<(Album, String, String, Vec<Track>), String> {
    let raw_id = strip_ym_prefix(album_id);
    if raw_id.is_empty() {
        return Err("Пустой ID альбома Яндекс Музыки.".into());
    }
    let path = format!("/albums/{raw_id}/with-tracks");
    let json = ym_get_json(&path, &sess.access_token).await?;
    let res = &json["result"];
    let (mut album, year, rtype) = parse_ym_album(res).unwrap_or_else(|| {
        (
            Album {
                id: format!("ym:{raw_id}"),
                name: fallback_name.to_string(),
                artist: String::new(),
                cover_url: fallback_cover.to_string(),
            },
            String::new(),
            "Альбом".to_string(),
        )
    });
    if album.cover_url.is_empty() {
        album.cover_url = fallback_cover.to_string();
    }

    let mut tracks = Vec::new();
    if let Some(volumes) = res["volumes"].as_array() {
        for vol in volumes {
            if let Some(arr) = vol.as_array() {
                for tv in arr {
                    if let Some(mut tr) = parse_ym_track(tv) {
                        if tr.album_id.is_empty() {
                            tr.album_id = album.id.clone();
                        }
                        if tr.album_name.is_empty() {
                            tr.album_name = album.name.clone();
                        }
                        if tr.cover_url.is_empty() {
                            tr.cover_url = album.cover_url.clone();
                        }
                        tracks.push(tr);
                    }
                }
            }
        }
    }
    if tracks.is_empty() {
        return Err("В альбоме Яндекс Музыки не найдено треков.".into());
    }
    Ok((album, year, rtype, tracks))
}

/// Нормализованная сигнатура `(основной артист | название)` для отсева дублей треков
/// даже если в каталоге Яндекса один и тот же трек есть на альбоме и на сингле с разными ID.
pub fn track_dedup_sig(track: &Track) -> String {
    let art = crate::artist::primary_artist_name(&track.artist)
        .to_lowercase()
        .replace('ё', "е");
    let title = crate::lyrics::clean_track_title(&track.title)
        .to_lowercase()
        .replace('ё', "е");
    let clean_part = |s: &str| -> String {
        s.chars()
            .filter(|c| c.is_alphanumeric())
            .collect()
    };
    format!("{}|{}", clean_part(&art), clean_part(&title))
}

/// Убирает из `candidates` все треки, которые уже есть в `existing` или повторяются
/// внутри `candidates` (проверка и по `track.id`, и по нормализованной паре `артист|название`).
pub fn dedup_tracks_against(candidates: Vec<Track>, existing: &[Track]) -> Vec<Track> {
    let mut seen_ids: HashSet<String> = existing.iter().map(|t| t.id.clone()).collect();
    let mut seen_sigs: HashSet<String> = existing.iter().map(track_dedup_sig).collect();
    let mut out = Vec::with_capacity(candidates.len());
    for tr in candidates {
        let sig = track_dedup_sig(&tr);
        let id_new = seen_ids.insert(tr.id.clone());
        let sig_new = sig.len() <= 2 || seen_sigs.insert(sig);
        if id_new && sig_new {
            out.push(tr);
        }
    }
    out
}

async fn fetch_rotor_batch(
    station: &str,
    queue_track_id: Option<&str>,
    sess: &YandexSession,
) -> Result<(Vec<Track>, Option<String>), String> {
    let mut path = format!("/rotor/station/{station}/tracks?settings2=true");
    if let Some(qid) = queue_track_id.map(strip_ym_prefix).filter(|s| !s.is_empty()) {
        path.push_str("&queue=");
        path.push_str(&urlencoding::encode(qid));
    }
    let json = ym_get_json(&path, &sess.access_token).await?;
    let mut out = Vec::new();
    let mut last_raw_id = None;
    if let Some(seq) = json["result"]["sequence"].as_array() {
        for item in seq {
            if let Some(tr) = parse_ym_track(&item["track"]) {
                last_raw_id = Some(strip_ym_prefix(&tr.id).to_string());
                out.push(tr);
            }
        }
    }
    Ok((out, last_raw_id))
}

/// Определяет зарубежный/американский трек (латиница без кириллицы в имени артиста и названии).
pub fn is_foreign_track(track: &Track) -> bool {
    let has_cyr = |s: &str| s.chars().any(|c| ('\u{0400}'..='\u{04FF}').contains(&c));
    let has_lat = |s: &str| s.chars().any(|c| c.is_ascii_alphabetic());
    !has_cyr(&track.artist) && !has_cyr(&track.title) && (has_lat(&track.artist) || has_lat(&track.title))
}

/// Перемешивает треки (Фишер–Йейтс) и разводит одинаковых исполнителей,
/// чтобы один артист не шёл по 2–3 раза подряд.
pub fn shuffle_spread_artists(mut tracks: Vec<Track>) -> Vec<Track> {
    use rand::seq::SliceRandom;
    {
        let mut rng = rand::thread_rng();
        tracks.shuffle(&mut rng);
    }
    let art_key = |t: &Track| crate::artist::primary_artist_name(&t.artist).to_lowercase();
    let mut out: Vec<Track> = Vec::with_capacity(tracks.len());
    let mut pool = tracks;
    while !pool.is_empty() {
        let prev_art = out.last().map(&art_key);
        let pick_idx = match prev_art {
            Some(ref pa) => pool.iter().position(|t| art_key(t) != *pa),
            None => Some(0),
        };
        if let Some(idx) = pick_idx {
            out.push(pool.remove(idx));
        } else {
            let tr = pool.remove(0);
            let k = art_key(&tr);
            let insert_pos = (0..out.len()).find(|&pos| {
                let left_ok = pos == 0 || art_key(&out[pos - 1]) != k;
                let right_ok = art_key(&out[pos]) != k;
                left_ok && right_ok
            });
            if let Some(pos) = insert_pos {
                out.insert(pos, tr);
            } else {
                out.push(tr);
            }
        }
    }
    out
}

/// Стартовый набор «Моей волны» Яндекса (~40 уникальных треков сразу):
/// - ~12 любимых треков из твоей медиатеки («Мне нравится»),
/// - ~14 похожих НЕ добавленных треков (из персонального ротора и радио по твоим лайкам),
/// - ~14 зарубежных / американских треков (по твоим зарубежным лайкам + `genre:foreignrap` / `genre:rnb`).
pub async fn generate_my_wave(
    sess: &YandexSession,
    liked_pool: &[Track],
) -> Result<Vec<Track>, String> {
    use rand::seq::SliceRandom;

    const TARGET_TOTAL: usize = 40;
    const TARGET_LIKED: usize = 12;
    const TARGET_FOREIGN_NEW: usize = 14;

    // 1. Разделяем лайки пользователя на зарубежные (американские) и остальные + выбираем сиды
    let (picked_liked, gen_seeds, foreign_seeds): (Vec<Track>, Vec<Track>, Vec<Track>) = {
        let mut rng = rand::thread_rng();
        let mut f_liked: Vec<Track> = liked_pool
            .iter()
            .filter(|t| is_foreign_track(t))
            .cloned()
            .collect();
        let mut o_liked: Vec<Track> = liked_pool
            .iter()
            .filter(|t| !is_foreign_track(t))
            .cloned()
            .collect();
        f_liked.shuffle(&mut rng);
        o_liked.shuffle(&mut rng);

        let mut picked = Vec::with_capacity(TARGET_LIKED);
        let take_f = f_liked.len().min(5);
        picked.extend(f_liked.iter().take(take_f).cloned());
        let rem = TARGET_LIKED.saturating_sub(picked.len());
        picked.extend(o_liked.iter().take(rem).cloned());
        if picked.len() < TARGET_LIKED {
            picked.extend(
                f_liked
                    .iter()
                    .skip(take_f)
                    .take(TARGET_LIKED - picked.len())
                    .cloned(),
            );
        }

        let g_seeds: Vec<Track> = o_liked.iter().take(2).cloned().collect();
        let f_seeds: Vec<Track> = f_liked.iter().take(2).cloned().collect();
        (picked, g_seeds, f_seeds)
    };

    // 2. Параллельно тянем несколько потоков Rotor (~1.2–1.8 сек вместо последовательного ожидания!)
    let wave_fut = async {
        let mut res = Vec::new();
        let mut cursor: Option<String> = None;
        for _ in 0..3 {
            if let Ok((batch, last_id)) =
                fetch_rotor_batch("user:onyourwave", cursor.as_deref(), sess).await
            {
                if last_id.is_some() {
                    cursor = last_id;
                }
                res.extend(batch);
            } else {
                break;
            }
        }
        res
    };

    let gen_radio_fut = async {
        let mut res = Vec::new();
        for s in &gen_seeds {
            let rid = strip_ym_prefix(&s.id);
            if !rid.is_empty() && rid.chars().all(|c| c.is_ascii_digit()) {
                if let Ok((batch, _)) =
                    fetch_rotor_batch(&format!("track:{rid}"), Some(rid), sess).await
                {
                    res.extend(batch);
                }
            }
        }
        res
    };

    let foreign_radio_fut = async {
        let mut res = Vec::new();
        for s in &foreign_seeds {
            let rid = strip_ym_prefix(&s.id);
            if !rid.is_empty() && rid.chars().all(|c| c.is_ascii_digit()) {
                if let Ok((batch, _)) =
                    fetch_rotor_batch(&format!("track:{rid}"), Some(rid), sess).await
                {
                    res.extend(batch);
                }
            }
        }
        res
    };

    let foreign_rap_fut = async {
        let mut res = Vec::new();
        let mut cursor: Option<String> = None;
        for _ in 0..3 {
            if let Ok((batch, last_id)) =
                fetch_rotor_batch("genre:foreignrap", cursor.as_deref(), sess).await
            {
                if last_id.is_some() {
                    cursor = last_id;
                }
                res.extend(batch);
            } else {
                break;
            }
        }
        res
    };

    let foreign_rnb_fut = async {
        let mut res = Vec::new();
        for station in ["genre:rnb", "genre:hiphop"] {
            if let Ok((batch, _)) = fetch_rotor_batch(station, None, sess).await {
                res.extend(batch);
            }
        }
        res
    };

    let (wave_raw, gen_radio_raw, foreign_radio_raw, foreign_rap_raw, foreign_rnb_raw) = tokio::join!(
        wave_fut,
        gen_radio_fut,
        foreign_radio_fut,
        foreign_rap_fut,
        foreign_rnb_fut
    );

    // 3. Собираем сбалансированный список из 40 строго уникальных треков
    let liked_id_set: HashSet<String> = liked_pool.iter().map(|t| t.id.clone()).collect();
    let liked_sig_set: HashSet<String> = liked_pool.iter().map(track_dedup_sig).collect();
    let is_already_liked = |t: &Track| -> bool {
        liked_id_set.contains(&t.id) || liked_sig_set.contains(&track_dedup_sig(t))
    };

    let mut seen_ids: HashSet<String> = HashSet::new();
    let mut seen_sigs: HashSet<String> = HashSet::new();
    let mut try_push = |bucket: &mut Vec<Track>, tr: Track| -> bool {
        let sig = track_dedup_sig(&tr);
        let id_ok = seen_ids.insert(tr.id.clone());
        let sig_ok = sig.len() <= 2 || seen_sigs.insert(sig);
        if id_ok && sig_ok {
            bucket.push(tr);
            true
        } else {
            false
        }
    };

    let mut final_wave: Vec<Track> = Vec::with_capacity(TARGET_TOTAL);

    // (A) Добавленные пользователем треки (~12 шт.)
    for tr in picked_liked {
        if final_wave.len() >= TARGET_LIKED {
            break;
        }
        try_push(&mut final_wave, tr);
    }

    // (B) Зарубежные / американские НЕ добавленные треки (~14 шт.)
    let mut foreign_candidates: Vec<Track> = Vec::new();
    foreign_candidates.extend(foreign_radio_raw);
    foreign_candidates.extend(foreign_rap_raw);
    foreign_candidates.extend(foreign_rnb_raw);
    let mut foreign_added = 0usize;
    let mut overflow_pool: Vec<Track> = Vec::new();
    for tr in foreign_candidates {
        if !is_already_liked(&tr) && is_foreign_track(&tr) && foreign_added < TARGET_FOREIGN_NEW {
            if try_push(&mut final_wave, tr) {
                foreign_added += 1;
            }
        } else {
            overflow_pool.push(tr);
        }
    }

    // (C) Похожие НЕ добавленные треки из «Моей волны» и радио (~14 шт.)
    let mut similar_candidates: Vec<Track> = Vec::new();
    similar_candidates.extend(wave_raw);
    similar_candidates.extend(gen_radio_raw);
    for tr in similar_candidates {
        if final_wave.len() >= TARGET_TOTAL {
            overflow_pool.push(tr);
            continue;
        }
        if !is_already_liked(&tr) {
            try_push(&mut final_wave, tr);
        } else {
            overflow_pool.push(tr);
        }
    }

    // (D) Добиваем до 40 из оставшихся уникальных открытий, затем (если не хватило) из лайков
    for tr in overflow_pool {
        if final_wave.len() >= TARGET_TOTAL {
            break;
        }
        if !is_already_liked(&tr) {
            try_push(&mut final_wave, tr);
        }
    }
    if final_wave.len() < TARGET_TOTAL {
        let mut extra_liked = liked_pool.to_vec();
        {
            let mut rng = rand::thread_rng();
            extra_liked.shuffle(&mut rng);
        }
        for tr in extra_liked {
            if final_wave.len() >= TARGET_TOTAL {
                break;
            }
            try_push(&mut final_wave, tr);
        }
    }

    if final_wave.is_empty() {
        return Err("Яндекс Музыка не вернула треки для «Моей волны».".into());
    }

    Ok(shuffle_spread_artists(final_wave))
}

/// Догрузка следующей порции «Моей волны» Яндекса без повторов относительно `existing_queue`.
pub async fn generate_my_wave_next(
    sess: &YandexSession,
    existing_queue: &[Track],
) -> Result<Vec<Track>, String> {
    let target_count = if existing_queue.is_empty() { 20 } else { 14 };
    let max_batches = 4;

    let mut seen_ids: HashSet<String> = existing_queue.iter().map(|t| t.id.clone()).collect();
    let mut seen_sigs: HashSet<String> = existing_queue.iter().map(track_dedup_sig).collect();
    let mut cursor: Option<String> = existing_queue
        .last()
        .map(|t| strip_ym_prefix(&t.id).to_string())
        .filter(|s| !s.is_empty());

    let mut collected = Vec::new();
    let mut last_err = None;

    for i in 0..max_batches {
        // Чередуем персональную волну и зарубежный рэп/R&B, чтобы поток оставался разнообразным
        let station = if i == 2 { "genre:foreignrap" } else { "user:onyourwave" };
        let q_param = if station == "user:onyourwave" {
            cursor.as_deref()
        } else {
            None
        };
        match fetch_rotor_batch(station, q_param, sess).await {
            Ok((batch, batch_last)) => {
                if station == "user:onyourwave" && batch_last.is_some() {
                    cursor = batch_last;
                }
                let before = collected.len();
                for tr in batch {
                    let sig = track_dedup_sig(&tr);
                    let id_new = seen_ids.insert(tr.id.clone());
                    let sig_new = sig.len() <= 2 || seen_sigs.insert(sig);
                    if id_new && sig_new {
                        collected.push(tr);
                    }
                }
                if collected.len() >= target_count {
                    break;
                }
                if collected.len() == before && cursor.is_none() {
                    break;
                }
            }
            Err(e) => {
                last_err = Some(e);
                break;
            }
        }
    }

    if collected.is_empty() {
        return Err(last_err.unwrap_or_else(|| {
            "Яндекс Музыка не вернула новых треков для «Моей волны».".into()
        }));
    }
    Ok(shuffle_spread_artists(collected))
}

pub async fn get_radio_for_track(
    track: &Track,
    sess: &YandexSession,
) -> Result<Vec<Track>, String> {
    let raw_id = strip_ym_prefix(&track.id);
    if !raw_id.is_empty() && raw_id.chars().all(|c| c.is_ascii_digit()) {
        let station = format!("track:{raw_id}");
        if let Ok((batch, _)) = fetch_rotor_batch(&station, Some(raw_id), sess).await {
            let unique = dedup_tracks_against(batch, std::slice::from_ref(track));
            if !unique.is_empty() {
                return Ok(unique);
            }
        }
    }
    let sr = search_all(&track.artist, sess).await?;
    Ok(dedup_tracks_against(sr.tracks, std::slice::from_ref(track)))
}

pub async fn set_track_liked(
    sess: &YandexSession,
    track_id: &str,
    liked: bool,
) -> Result<(), String> {
    let raw_id = strip_ym_prefix(track_id);
    if raw_id.is_empty() || !raw_id.chars().all(|c| c.is_ascii_digit()) {
        return Ok(());
    }
    let path = if liked {
        format!("/users/{}/likes/tracks/add-multiple", sess.uid)
    } else {
        format!("/users/{}/likes/tracks/remove", sess.uid)
    };
    ym_post_form_json(&path, &sess.access_token, &[("track-ids", raw_id.to_string())]).await?;
    Ok(())
}

pub async fn fetch_artist_official_tracks(artist_name: &str, sess: &YandexSession) -> Vec<Track> {
    match search_all(artist_name, sess).await {
        Ok(res) => res.tracks,
        Err(_) => Vec::new(),
    }
}

/// Чистый RFC 1321 MD5 (hex lowercase) для подписи прямых ссылок Яндекс Музыки без внешних зависимостей.
fn md5_hex(input: &[u8]) -> String {
    const S: [u32; 64] = [
        7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22,
        5,  9, 14, 20, 5,  9, 14, 20, 5,  9, 14, 20, 5,  9, 14, 20,
        4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23,
        6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21,
    ];
    const K: [u32; 64] = [
        0xd76aa478, 0xe8c7b756, 0x242070db, 0xc1bdceee,
        0xf57c0faf, 0x4787c62a, 0xa8304613, 0xfd469501,
        0x698098d8, 0x8b44f7af, 0xffff5bb1, 0x895cd7be,
        0x6b901122, 0xfd987193, 0xa679438e, 0x49b40821,
        0xf61e2562, 0xc040b340, 0x265e5a51, 0xe9b6c7aa,
        0xd62f105d, 0x02441453, 0xd8a1e681, 0xe7d3fbc8,
        0x21e1cde6, 0xc33707d6, 0xf4d50d87, 0x455a14ed,
        0xa9e3e905, 0xfcefa3f8, 0x676f02d9, 0x8d2a4c8a,
        0xfffa3942, 0x8771f681, 0x6d9d6122, 0xfde5380c,
        0xa4beea44, 0x4bdecfa9, 0xf6bb4b60, 0xbebfbc70,
        0x289b7ec6, 0xeaa127fa, 0xd4ef3085, 0x04881d05,
        0xd9d4d039, 0xe6db99e5, 0x1fa27cf8, 0xc4ac5665,
        0xf4292244, 0x432aff97, 0xab9423a7, 0xfc93a039,
        0x655b59c3, 0x8f0ccc92, 0xffeff47d, 0x85845dd1,
        0x6fa87e4f, 0xfe2ce6e0, 0xa3014314, 0x4e0811a1,
        0xf7537e82, 0xbd3af235, 0x2ad7d2bb, 0xeb86d391,
    ];
    let mut msg = input.to_vec();
    let bit_len = (msg.len() as u64).wrapping_mul(8);
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_le_bytes());

    let mut a0: u32 = 0x67452301;
    let mut b0: u32 = 0xefcdab89;
    let mut c0: u32 = 0x98badcfe;
    let mut d0: u32 = 0x10325476;

    for chunk in msg.chunks_exact(64) {
        let mut m = [0u32; 16];
        for (i, w) in m.iter_mut().enumerate() {
            *w = u32::from_le_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        let (mut a, mut b, mut c, mut d) = (a0, b0, c0, d0);
        for i in 0..64 {
            let (f, g) = match i {
                0..=15 => ((b & c) | ((!b) & d), i),
                16..=31 => ((d & b) | ((!d) & c), (5 * i + 1) % 16),
                32..=47 => (b ^ c ^ d, (3 * i + 5) % 16),
                _ => (c ^ (b | (!d)), (7 * i) % 16),
            };
            let f = f.wrapping_add(a).wrapping_add(K[i]).wrapping_add(m[g]);
            a = d;
            d = c;
            c = b;
            b = b.wrapping_add(f.rotate_left(S[i]));
        }
        a0 = a0.wrapping_add(a);
        b0 = b0.wrapping_add(b);
        c0 = c0.wrapping_add(c);
        d0 = d0.wrapping_add(d);
    }

    let mut out = String::with_capacity(32);
    for w in [a0, b0, c0, d0] {
        for byte in w.to_le_bytes() {
            use std::fmt::Write as _;
            let _ = write!(out, "{byte:02x}");
        }
    }
    out
}

fn extract_xml_tag<'a>(xml: &'a str, tag: &str) -> Option<&'a str> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let start = xml.find(&open)? + open.len();
    let rest = &xml[start..];
    let end = rest.find(&close)?;
    Some(rest[..end].trim())
}

/// Пытается получить прямой HTTPS аудиопоток MP3/AAC напрямую из Яндекс Музыки (`/tracks/{id}/download-info`).
/// Возвращает `Some((direct_https_url, mime))` если активная сессия отдаёт полный (не preview) поток,
/// иначе `None` (тогда резолвер мгновенно переключается на JioSaavn / SoundCloud / YouTube).
pub async fn resolve_direct_audio_url(track_id: &str) -> Option<(String, String)> {
    let raw_id = strip_ym_prefix(track_id);
    if raw_id.is_empty() || !raw_id.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let sess = load_saved_session()?;
    let path = format!("/tracks/{raw_id}/download-info");
    let json = tokio::time::timeout(
        Duration::from_millis(2600),
        ym_get_json(&path, &sess.access_token),
    )
    .await
    .ok()?
    .ok()?;

    let items = json["result"].as_array()?;
    let best = items
        .iter()
        .filter(|it| {
            let codec = it["codec"].as_str().unwrap_or_default().to_ascii_lowercase();
            let preview = it["preview"].as_bool().unwrap_or(false);
            let has_url = it["downloadInfoUrl"]
                .as_str()
                .map(|s| !s.is_empty())
                .unwrap_or(false);
            !preview && has_url && (codec == "mp3" || codec == "aac")
        })
        .max_by_key(|it| {
            let codec = it["codec"].as_str().unwrap_or_default().to_ascii_lowercase();
            let br = it["bitrateInKbps"].as_u64().unwrap_or(0);
            let codec_bonus = if codec == "mp3" { 10 } else { 0 };
            br * 10 + codec_bonus
        })?;

    let info_url = best["downloadInfoUrl"].as_str()?;
    let codec = best["codec"].as_str().unwrap_or("mp3").to_ascii_lowercase();
    let mime = if codec == "aac" {
        "audio/mp4".to_string()
    } else {
        "audio/mpeg".to_string()
    };

    let xml_resp = tokio::time::timeout(
        Duration::from_millis(2600),
        http_client()
            .get(info_url)
            .header("Authorization", auth_header(&sess.access_token))
            .header("X-Yandex-Music-Client", YM_CLIENT_HEADER)
            .send(),
    )
    .await
    .ok()?
    .ok()?;
    if !xml_resp.status().is_success() {
        return None;
    }
    let xml = xml_resp.text().await.ok()?;
    let host = extract_xml_tag(&xml, "host")?;
    let p = extract_xml_tag(&xml, "path")?;
    let ts = extract_xml_tag(&xml, "ts")?;
    let s = extract_xml_tag(&xml, "s")?;
    if host.is_empty() || p.is_empty() || ts.is_empty() || s.is_empty() {
        return None;
    }
    let sign_src = format!("XGRlBW9FXlekgbPrRHuSiA{}{}", p.trim_start_matches('/'), s);
    let sign = md5_hex(sign_src.as_bytes());
    let path_norm = if p.starts_with('/') {
        p.to_string()
    } else {
        format!("/{p}")
    };
    let direct_url = format!("https://{host}/get-mp3/{sign}/{ts}{path_norm}");
    Some((direct_url, mime))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn md5_matches_rfc1321_vectors() {
        assert_eq!(md5_hex(b""), "d41d8cd98f00b204e9800998ecf8427e");
        assert_eq!(md5_hex(b"abc"), "900150983cd24fb0d6963f7d28e17f72");
        assert_eq!(
            md5_hex(b"message digest"),
            "f96b697d7cb7938d525a2f31aaf161d0"
        );
    }

    #[test]
    fn expands_yandex_cover_urls() {
        assert_eq!(
            ym_cover_url("avatars.yandex.net/get-music-content/1/abc/%%", "400x400"),
            "https://avatars.yandex.net/get-music-content/1/abc/400x400"
        );
        assert_eq!(
            ym_cover_url("https://avatars.yandex.net/x/%%", "600x600"),
            "https://avatars.yandex.net/x/600x600"
        );
    }

    #[test]
    fn parses_yandex_track_with_strict_ym_prefixes() {
        let sample = serde_json::json!({
            "id": 12345678,
            "title": "OR WHAT",
            "durationMs": 129000,
            "coverUri": "avatars.yandex.net/get-music-content/1/x/%%",
            "artists": [{"id": 9988, "name": "YASMI"}],
            "albums": [{"id": 7766, "title": "Showbiz"}]
        });
        let tr = parse_ym_track(&sample).expect("must parse ym track");
        assert_eq!(tr.id, "ym:12345678");
        assert_eq!(tr.artist_id, "ym:9988");
        assert_eq!(tr.album_id, "ym:7766");
        assert_eq!(tr.artist, "YASMI");
        assert_eq!(tr.album_name, "Showbiz");
        assert!(tr.cover_url.starts_with("https://avatars.yandex.net/"));
    }

    #[test]
    fn parses_yandex_playlist_with_owner_and_kind() {
        let sample = serde_json::json!({
            "kind": 1003,
            "title": "Плейлист дня",
            "trackCount": 42,
            "owner": { "uid": 555123, "name": "Яндекс" },
            "cover": { "uri": "avatars.yandex.net/pl/%%" }
        });
        let pl = parse_ym_playlist(&sample, 0).expect("must parse ym playlist");
        assert_eq!(pl.id, "ym:555123:1003");
        assert_eq!(pl.tracks_total, 42);
    }

    #[test]
    fn dedup_tracks_removes_same_id_and_same_artist_title_reuploads() {
        let t1 = Track {
            id: "ym:1001".into(),
            title: "Буду".into(),
            artist: "Баста".into(),
            artist_id: "ym:1".into(),
            album_id: "ym:10".into(),
            album_name: "Баста 5. Часть 1".into(),
            cover_url: String::new(),
            duration_ms: 352000,
        };
        let t1_reupload = Track {
            id: "ym:9999".into(),
            title: "Буду (Remastered)".into(),
            artist: "Баста".into(),
            artist_id: "ym:1".into(),
            album_id: "ym:20".into(),
            album_name: "Сборник".into(),
            cover_url: String::new(),
            duration_ms: 352000,
        };
        let t2 = Track {
            id: "ym:1002".into(),
            title: "Верочка".into(),
            artist: "Баста".into(),
            artist_id: "ym:1".into(),
            album_id: "ym:11".into(),
            album_name: "Баста 2".into(),
            cover_url: String::new(),
            duration_ms: 185000,
        };
        let res = dedup_tracks_against(vec![t1.clone(), t1_reupload, t2.clone(), t2.clone()], &[t1]);
        assert_eq!(res.len(), 1);
        assert_eq!(res[0].id, "ym:1002");
    }

    #[test]
    fn detects_foreign_tracks_and_spreads_artists() {
        let us1 = Track {
            id: "ym:1".into(),
            title: "Don't Wanna Breathe".into(),
            artist: "Kodak Black".into(),
            artist_id: "ym:10".into(),
            album_id: "ym:100".into(),
            album_name: "Project Baby 2".into(),
            cover_url: String::new(),
            duration_ms: 196000,
        };
        let us2 = Track {
            id: "ym:2".into(),
            title: "Tunnel Vision".into(),
            artist: "Kodak Black".into(),
            artist_id: "ym:10".into(),
            album_id: "ym:101".into(),
            album_name: "Painting Pictures".into(),
            cover_url: String::new(),
            duration_ms: 268000,
        };
        let ru1 = Track {
            id: "ym:3".into(),
            title: "Верочка".into(),
            artist: "Баста".into(),
            artist_id: "ym:20".into(),
            album_id: "ym:200".into(),
            album_name: "Баста 2".into(),
            cover_url: String::new(),
            duration_ms: 185000,
        };
        let ru2 = Track {
            id: "ym:4".into(),
            title: "Заново".into(),
            artist: "MACAN".into(),
            artist_id: "ym:30".into(),
            album_id: "ym:300".into(),
            album_name: "I AM".into(),
            cover_url: String::new(),
            duration_ms: 120000,
        };
        assert!(is_foreign_track(&us1));
        assert!(!is_foreign_track(&ru1));
        assert!(!is_foreign_track(&ru2));

        let spread = shuffle_spread_artists(vec![us1, us2, ru1, ru2]);
        assert_eq!(spread.len(), 4);
        for pair in spread.windows(2) {
            assert_ne!(
                crate::artist::primary_artist_name(&pair[0].artist).to_lowercase(),
                crate::artist::primary_artist_name(&pair[1].artist).to_lowercase()
            );
        }
    }
}
