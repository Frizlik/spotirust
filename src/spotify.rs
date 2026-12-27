use crate::auth::{refresh_session, SpotifySession};
use rand::seq::SliceRandom;
use reqwest::StatusCode;
use std::collections::HashSet;
use std::sync::OnceLock;
use std::time::Duration;

fn spotify_client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(8))
            .timeout(Duration::from_secs(15))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new())
    })
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Track {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub artist_id: String,
    pub album_id: String,
    pub album_name: String,
    pub cover_url: String,
    pub duration_ms: u64,
}

impl Track {
    pub fn duration_str(&self) -> String {
        let total_sec = self.duration_ms / 1000;
        let min = total_sec / 60;
        let sec = total_sec % 60;
        format!("{min}:{sec:02}")
    }
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Playlist {
    pub id: String,
    pub name: String,
    pub owner: String,
    pub cover_url: String,
    pub tracks_total: u64,
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Album {
    pub id: String,
    pub name: String,
    pub artist: String,
    pub cover_url: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SpotifyArtistDetails {
    pub name: String,
    pub image_url: String,
    pub followers: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SpotifyArtistItem {
    pub id: String,
    pub name: String,
    pub image_url: String,
    pub followers: u64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SpotifySearchResult {
    pub tracks: Vec<Track>,
    pub artists: Vec<SpotifyArtistItem>,
    pub albums: Vec<(Album, String, String)>,
    pub playlists: Vec<Playlist>,
}

fn parse_track(item: &serde_json::Value) -> Option<Track> {
    if item.is_null() {
        return None;
    }
    let id = item["id"].as_str()?.to_string();
    let title = item["name"].as_str().unwrap_or("Unknown").to_string();
    let artist_id = item["artists"][0]["id"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    let artist = item["artists"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|a| a["name"].as_str())
                .collect::<Vec<_>>()
                .join(", ")
        })
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Unknown".to_string());
    let album_id = item["album"]["id"].as_str().unwrap_or_default().to_string();
    let album_name = item["album"]["name"].as_str().unwrap_or_default().to_string();
    let cover_url = item["album"]["images"][0]["url"]
        .as_str()
        .or_else(|| item["album"]["images"][1]["url"].as_str())
        .unwrap_or_default()
        .to_string();
    let duration_ms = item["duration_ms"].as_u64().unwrap_or(0);
    Some(Track {
        id,
        title,
        artist,
        artist_id,
        album_id,
        album_name,
        cover_url,
        duration_ms,
    })
}

fn parse_playlist(p: &serde_json::Value) -> Option<Playlist> {
    let id = p["id"].as_str()?.to_string();
    Some(Playlist {
        id,
        name: p["name"].as_str().unwrap_or("Playlist").to_string(),
        owner: p["owner"]["display_name"]
            .as_str()
            .unwrap_or("Spotify")
            .to_string(),
        cover_url: p["images"][0]["url"]
            .as_str()
            .unwrap_or_default()
            .to_string(),
        tracks_total: p["tracks"]["total"].as_u64().unwrap_or(0),
    })
}

/// Запрос к официальному Spotify Web API (OAuth 2.0 PKCE) с авто-обновлением токена при 401 и ожиданием 429
async fn get_json_with_retry(
    client: &reqwest::Client,
    url: &str,
    sess: &SpotifySession,
) -> Result<serde_json::Value, String> {
    let mut current_token = sess.access_token.clone();
    let mut refreshed = false;

    for attempt in 0..4 {
        let resp = client
            .get(url)
            .bearer_auth(&current_token)
            .header("Accept", "application/json")
            .send()
            .await
            .map_err(|e| format!("Ошибка сети: {e}"))?;

        if resp.status() == StatusCode::TOO_MANY_REQUESTS {
            let wait_secs = resp
                .headers()
                .get("Retry-After")
                .and_then(|v| v.to_str().ok())
                .and_then(|s| s.parse::<u64>().ok())
                .unwrap_or(2 + attempt * 2)
                .clamp(1, 30);
            tokio::time::sleep(Duration::from_secs(wait_secs)).await;
            continue;
        }

        if resp.status() == StatusCode::UNAUTHORIZED {
            if !refreshed && !sess.refresh_token.is_empty() {
                refreshed = true;
                if let Ok(fresh) = refresh_session(sess).await {
                    current_token = fresh.access_token;
                    continue;
                }
            }
            return Err("Сессия Spotify истекла (401) — нажми «Войти» и авторизуйся снова.".into());
        }

        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            let detail = serde_json::from_str::<serde_json::Value>(&body)
                .ok()
                .and_then(|v| v["error"]["message"].as_str().map(ToString::to_string))
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| body.trim().chars().take(180).collect());
            if detail.is_empty() {
                return Err(format!("Spotify API вернул {status}"));
            }
            return Err(format!("Spotify API вернул {status}: {detail}"));
        }

        return resp
            .json::<serde_json::Value>()
            .await
            .map_err(|e| format!("Ошибка JSON: {e}"));
    }
    Err("Spotify временно ограничил запросы (429). Подожди пару секунд и попробуй снова.".into())
}

pub async fn get_profile_name(sess: &SpotifySession) -> Option<String> {
    let client = spotify_client();
    let json = get_json_with_retry(client, "https://api.spotify.com/v1/me", sess)
        .await
        .ok()?;
    json["display_name"]
        .as_str()
        .or_else(|| json["id"].as_str())
        .map(|s| s.to_string())
}

pub async fn search_tracks(query: &str, sess: &SpotifySession) -> Result<Vec<Track>, String> {
    let res = search_all(query, sess).await?;
    Ok(res.tracks)
}

/// Верхний поиск Spotify: запрашивает одновременно track,artist,album,playlist и парсит artist.id
pub async fn search_all(query: &str, sess: &SpotifySession) -> Result<SpotifySearchResult, String> {
    let client = spotify_client();
    let url = format!(
        "https://api.spotify.com/v1/search?q={}&type=track,artist,album,playlist&limit=15",
        urlencoding::encode(query)
    );
    let json = tokio::time::timeout(Duration::from_secs(6), get_json_with_retry(client, &url, sess))
        .await
        .map_err(|_| "Таймаут поиска Spotify (6с)".to_string())??;

    let tracks: Vec<Track> = json["tracks"]["items"]
        .as_array()
        .map(|arr| arr.iter().filter_map(parse_track).collect())
        .unwrap_or_default();

    let mut artists = Vec::new();
    if let Some(items) = json["artists"]["items"].as_array() {
        for a in items {
            let Some(id) = a["id"].as_str() else {
                continue;
            };
            let name = a["name"].as_str().unwrap_or_default().to_string();
            if name.is_empty() {
                continue;
            }
            let image_url = a["images"][0]["url"]
                .as_str()
                .or_else(|| a["images"][1]["url"].as_str())
                .unwrap_or_default()
                .to_string();
            let followers = a["followers"]["total"].as_u64().unwrap_or(0);
            artists.push(SpotifyArtistItem {
                id: id.to_string(),
                name,
                image_url,
                followers,
            });
        }
    }

    let mut albums = Vec::new();
    if let Some(items) = json["albums"]["items"].as_array() {
        for a in items {
            let Some(id) = a["id"].as_str() else {
                continue;
            };
            let release_year = a["release_date"]
                .as_str()
                .and_then(|d| d.split('-').next())
                .unwrap_or("")
                .to_string();
            let record_type = match a["album_type"].as_str().unwrap_or("album") {
                "single" => "Сингл",
                "compilation" => "Сборник",
                _ => "Альбом",
            }
            .to_string();
            albums.push((
                Album {
                    id: id.to_string(),
                    name: a["name"].as_str().unwrap_or("Album").to_string(),
                    artist: a["artists"][0]["name"]
                        .as_str()
                        .unwrap_or("Unknown")
                        .to_string(),
                    cover_url: a["images"][0]["url"]
                        .as_str()
                        .or_else(|| a["images"][1]["url"].as_str())
                        .unwrap_or_default()
                        .to_string(),
                },
                release_year,
                record_type,
            ));
        }
    }

    let mut playlists = Vec::new();
    if let Some(items) = json["playlists"]["items"].as_array() {
        for p in items {
            if let Some(pl) = parse_playlist(p) {
                playlists.push(pl);
            }
        }
    }

    eprintln!(
        "[SpotiRust][Search] Spotify search_all q=\"{query}\" -> tracks={}, artists={}, albums={}, playlists={}",
        tracks.len(),
        artists.len(),
        albums.len(),
        playlists.len()
    );

    Ok(SpotifySearchResult {
        tracks,
        artists,
        albums,
        playlists,
    })
}

/// Поиск Spotify artist_id по имени: `/v1/search?q={name}&type=artist&limit=10` (таймаут 6с)
/// Выбирает только точное совпадение имени (с максимумом подписчиков), чтобы «YASMI» не подменялся на «Yasmine».
pub async fn search_artist_id(name: &str, sess: &SpotifySession) -> Option<String> {
    let client = spotify_client();
    let url = format!(
        "https://api.spotify.com/v1/search?q={}&type=artist&limit=10",
        urlencoding::encode(name)
    );
    let res = tokio::time::timeout(Duration::from_secs(6), get_json_with_retry(client, &url, sess)).await;
    match res {
        Ok(Ok(json)) => {
            let items = json["artists"]["items"].as_array();
            let id = items
                .and_then(|arr| {
                    arr.iter()
                        .filter(|a| {
                            a["name"]
                                .as_str()
                                .map(|an| crate::artist::artist_names_match(an, name))
                                .unwrap_or(false)
                        })
                        .max_by_key(|a| a["followers"]["total"].as_u64().unwrap_or(0))
                        .or_else(|| {
                            arr.iter()
                                .filter(|a| {
                                    a["name"]
                                        .as_str()
                                        .map(|an| crate::artist::artist_names_match_profile(an, name))
                                        .unwrap_or(false)
                                })
                                .max_by_key(|a| a["followers"]["total"].as_u64().unwrap_or(0))
                        })
                })
                .and_then(|a| a["id"].as_str())
                .map(ToString::to_string);
            eprintln!(
                "[SpotiRust][Artist] /v1/search?type=artist&limit=10 name=\"{name}\" -> id={:?}",
                id
            );
            id
        }
        Ok(Err(e)) => {
            eprintln!("[SpotiRust][Artist] /v1/search artist err for \"{name}\": {e}");
            None
        }
        Err(_) => {
            eprintln!("[SpotiRust][Artist] /v1/search artist timeout (6s) for \"{name}\"");
            None
        }
    }
}

pub async fn get_new_releases(sess: &SpotifySession) -> Result<Vec<Album>, String> {
    let client = spotify_client();
    let json = get_json_with_retry(
        client,
        "https://api.spotify.com/v1/browse/new-releases?limit=16",
        sess,
    )
    .await?;

    let mut out = Vec::new();
    if let Some(items) = json["albums"]["items"].as_array() {
        for a in items {
            if let Some(id) = a["id"].as_str() {
                out.push(Album {
                    id: id.to_string(),
                    name: a["name"].as_str().unwrap_or("Album").to_string(),
                    artist: a["artists"][0]["name"]
                        .as_str()
                        .unwrap_or("Unknown")
                        .to_string(),
                    cover_url: a["images"][0]["url"]
                        .as_str()
                        .or_else(|| a["images"][1]["url"].as_str())
                        .unwrap_or_default()
                        .to_string(),
                });
            }
        }
    }
    Ok(out)
}

pub async fn get_album_tracks(
    album_id: &str,
    album_name: &str,
    album_cover: &str,
    sess: &SpotifySession,
) -> Result<Vec<Track>, String> {
    let client = spotify_client();
    let url = format!("https://api.spotify.com/v1/albums/{}/tracks?limit=50", album_id);
    let json = get_json_with_retry(client, &url, sess).await?;
    let mut out = Vec::new();
    if let Some(items) = json["items"].as_array() {
        for item in items {
            if let Some(id) = item["id"].as_str() {
                let title = item["name"].as_str().unwrap_or("Unknown").to_string();
                let artist_id = item["artists"][0]["id"].as_str().unwrap_or_default().to_string();
                let artist = item["artists"]
                    .as_array()
                    .map(|arr| arr.iter().filter_map(|a| a["name"].as_str()).collect::<Vec<_>>().join(", "))
                    .unwrap_or_else(|| "Unknown".to_string());
                let duration_ms = item["duration_ms"].as_u64().unwrap_or(0);
                out.push(Track {
                    id: id.to_string(),
                    title,
                    artist,
                    artist_id,
                    album_id: album_id.to_string(),
                    album_name: album_name.to_string(),
                    cover_url: album_cover.to_string(),
                    duration_ms,
                });
            }
        }
    }
    Ok(out)
}

pub async fn get_made_for_you_mixes(sess: &SpotifySession) -> Vec<Playlist> {
    let client = spotify_client();
    let url = "https://api.spotify.com/v1/search?q=Daily%20Mix&type=playlist&limit=10";
    let mut mixes = Vec::new();
    if let Ok(json) = get_json_with_retry(client, url, sess).await {
        if let Some(items) = json["playlists"]["items"].as_array() {
            for p in items {
                if let Some(pl) = parse_playlist(p) {
                    mixes.push(pl);
                }
            }
        }
    }
    mixes
}

pub async fn get_radio_for_track(track: &Track, sess: &SpotifySession) -> Result<Vec<Track>, String> {
    let client = spotify_client();
    let rec_url = format!(
        "https://api.spotify.com/v1/recommendations?seed_tracks={}&limit=25",
        track.id
    );
    if let Ok(json) = get_json_with_retry(client, &rec_url, sess).await {
        let recs: Vec<Track> = json["tracks"]
            .as_array()
            .map(|arr| arr.iter().filter_map(parse_track).collect())
            .unwrap_or_default();
        if !recs.is_empty() {
            return Ok(recs);
        }
    }
    search_tracks(&track.artist, sess).await
}

pub async fn generate_my_wave(seed_pool: &[Track], sess: &SpotifySession) -> Result<Vec<Track>, String> {
    let mut seeds = seed_pool.to_vec();
    if seeds.is_empty() {
        return Err("Сначала подключи аккаунт или найди любой трек.".into());
    }
    let mut rng = rand::thread_rng();
    seeds.shuffle(&mut rng);
    let mut seen = HashSet::new();
    let mut wave = Vec::new();
    for seed in seeds.iter().take(2) {
        if let Ok(batch) = get_radio_for_track(seed, sess).await {
            for t in batch {
                if seen.insert(t.id.clone()) {
                    wave.push(t);
                }
            }
        }
        tokio::time::sleep(Duration::from_millis(350)).await;
    }
    if wave.is_empty() {
        return Err("Не удалось собрать «Мою волну».".into());
    }
    wave.shuffle(&mut rng);
    Ok(wave)
}

pub async fn get_all_liked_tracks<F>(sess: &SpotifySession, mut on_progress: F) -> Result<Vec<Track>, String>
where
    F: FnMut(usize, u64),
{
    let client = spotify_client();
    let mut next_url = Some("https://api.spotify.com/v1/me/tracks?limit=50&offset=0".to_string());
    let mut all_tracks = Vec::new();

    while let Some(url) = next_url {
        let json = get_json_with_retry(client, &url, sess).await?;
        let total = json["total"].as_u64().unwrap_or(0);
        if let Some(items) = json["items"].as_array() {
            for item in items {
                if let Some(track) = parse_track(&item["track"]) {
                    all_tracks.push(track);
                }
            }
        }
        on_progress(all_tracks.len(), total);
        next_url = json["next"].as_str().map(|s| s.to_string());
        if next_url.is_some() {
            tokio::time::sleep(Duration::from_millis(300)).await;
        }
    }
    Ok(all_tracks)
}

pub async fn get_all_user_playlists(sess: &SpotifySession) -> Result<Vec<Playlist>, String> {
    let client = spotify_client();
    let mut next_url = Some("https://api.spotify.com/v1/me/playlists?limit=50&offset=0".to_string());
    let mut out = Vec::new();
    while let Some(url) = next_url {
        let json = get_json_with_retry(client, &url, sess).await?;
        if let Some(items) = json["items"].as_array() {
            for p in items {
                if let Some(pl) = parse_playlist(p) {
                    out.push(pl);
                }
            }
        }
        next_url = json["next"].as_str().map(|s| s.to_string());
        if next_url.is_some() {
            tokio::time::sleep(Duration::from_millis(300)).await;
        }
    }
    Ok(out)
}

pub async fn get_all_playlist_tracks<F>(
    playlist_id: &str,
    sess: &SpotifySession,
    mut on_progress: F,
) -> Result<Vec<Track>, String>
where
    F: FnMut(usize, u64),
{
    let client = spotify_client();
    // В 2026 Spotify перевёл плейлисты на /items; при 403/404 откатываемся на /tracks
    let items_url = format!(
        "https://api.spotify.com/v1/playlists/{}/items?limit=100&offset=0",
        playlist_id
    );
    let first_json = match get_json_with_retry(client, &items_url, sess).await {
        Ok(j) => j,
        Err(_) => {
            let legacy_url = format!(
                "https://api.spotify.com/v1/playlists/{}/tracks?limit=100&offset=0",
                playlist_id
            );
            get_json_with_retry(client, &legacy_url, sess).await?
        }
    };

    let mut all_tracks = Vec::new();
    let mut current_json = Some(first_json);

    while let Some(json) = current_json {
        let total = json["total"].as_u64().unwrap_or(0);
        if let Some(items) = json["items"].as_array() {
            for entry in items {
                let track_val = if !entry["item"].is_null() {
                    &entry["item"]
                } else {
                    &entry["track"]
                };
                if let Some(track) = parse_track(track_val) {
                    all_tracks.push(track);
                }
            }
        }
        on_progress(all_tracks.len(), total);
        if let Some(next_url) = json["next"].as_str() {
            tokio::time::sleep(Duration::from_millis(300)).await;
            current_json = Some(get_json_with_retry(client, next_url, sess).await?);
        } else {
            current_json = None;
        }
    }
    Ok(all_tracks)
}

pub async fn get_artist_details(
    artist_id: &str,
    sess: &SpotifySession,
) -> Result<SpotifyArtistDetails, String> {
    let client = spotify_client();
    let url = format!("https://api.spotify.com/v1/artists/{artist_id}");
    let json = get_json_with_retry(client, &url, sess).await?;
    Ok(SpotifyArtistDetails {
        name: json["name"].as_str().unwrap_or_default().to_string(),
        image_url: json["images"][0]["url"]
            .as_str()
            .or_else(|| json["images"][1]["url"].as_str())
            .unwrap_or_default()
            .to_string(),
        followers: json["followers"]["total"].as_u64().unwrap_or(0),
    })
}

pub async fn get_artist_top_tracks(
    artist_id: &str,
    sess: &SpotifySession,
) -> Result<Vec<(Track, bool)>, String> {
    let client = spotify_client();
    let url = format!("https://api.spotify.com/v1/artists/{artist_id}/top-tracks?market=US");
    let json = get_json_with_retry(client, &url, sess).await?;
    let mut out = Vec::new();
    if let Some(items) = json["tracks"].as_array() {
        for item in items {
            if let Some(tr) = parse_track(item) {
                let explicit = item["explicit"].as_bool().unwrap_or(false);
                out.push((tr, explicit));
            }
        }
    }
    Ok(out)
}

pub async fn get_artist_albums(
    artist_id: &str,
    sess: &SpotifySession,
) -> Result<Vec<(Album, String, String)>, String> {
    let client = spotify_client();
    let url = format!(
        "https://api.spotify.com/v1/artists/{artist_id}/albums?include_groups=album,single&limit=20"
    );
    let json = get_json_with_retry(client, &url, sess).await?;
    let mut out = Vec::new();
    let mut seen_names = HashSet::new();
    if let Some(items) = json["items"].as_array() {
        for a in items {
            let Some(id) = a["id"].as_str() else {
                continue;
            };
            let name = a["name"].as_str().unwrap_or("Album").to_string();
            if !seen_names.insert(name.to_lowercase()) {
                continue;
            }
            let artist = a["artists"][0]["name"]
                .as_str()
                .unwrap_or("Unknown")
                .to_string();
            let cover_url = a["images"][0]["url"]
                .as_str()
                .or_else(|| a["images"][1]["url"].as_str())
                .unwrap_or_default()
                .to_string();
            let release_year = a["release_date"]
                .as_str()
                .and_then(|d| d.split('-').next())
                .unwrap_or("")
                .to_string();
            let record_type = match a["album_type"].as_str().unwrap_or("album") {
                "single" => "Сингл",
                "compilation" => "Сборник",
                _ => "Альбом",
            }
            .to_string();
            out.push((
                Album {
                    id: id.to_string(),
                    name,
                    artist,
                    cover_url,
                },
                release_year,
                record_type,
            ));
        }
    }
    Ok(out)
}

/// Параллельная загрузка профиля артиста с жёстким таймаутом 6с на каждый подзапрос.
/// При ошибке одного подзапроса возвращает всё, что успешно загрузилось.
pub async fn get_artist_bundle(
    artist_id: &str,
    sess: &SpotifySession,
) -> (
    Option<SpotifyArtistDetails>,
    Vec<(Track, bool)>,
    Vec<(Album, String, String)>,
) {
    let d_fut = tokio::time::timeout(Duration::from_secs(6), get_artist_details(artist_id, sess));
    let t_fut = tokio::time::timeout(Duration::from_secs(6), get_artist_top_tracks(artist_id, sess));
    let a_fut = tokio::time::timeout(Duration::from_secs(6), get_artist_albums(artist_id, sess));
    let (d_res, t_res, a_res) = tokio::join!(d_fut, t_fut, a_fut);

    let d_ok = matches!(&d_res, Ok(Ok(_)));
    let t_cnt = t_res.as_ref().ok().and_then(|r| r.as_ref().ok()).map(|v| v.len()).unwrap_or(0);
    let a_cnt = a_res.as_ref().ok().and_then(|r| r.as_ref().ok()).map(|v| v.len()).unwrap_or(0);
    eprintln!(
        "[SpotiRust][Artist] OAuth bundle id={artist_id}: details_ok={d_ok}, top_tracks={t_cnt}, albums={a_cnt}"
    );

    let details = d_res.ok().and_then(|r| r.ok());
    let tracks = t_res.ok().and_then(|r| r.ok()).unwrap_or_default();
    let albums = a_res.ok().and_then(|r| r.ok()).unwrap_or_default();
    (details, tracks, albums)
}

/// Быстрый сбор официальных треков артиста через `/v1/search?q=artist:"{artist_name}"&type=track&limit=50`.
pub async fn search_artist_official_tracks(artist_name: &str, sess: &SpotifySession) -> Vec<Track> {
    let clean = artist_name.trim();
    if clean.is_empty() {
        return Vec::new();
    }
    let client = spotify_client();
    let q = format!("artist:\"{clean}\"");
    let url = format!(
        "https://api.spotify.com/v1/search?q={}&type=track&limit=50",
        urlencoding::encode(&q)
    );
    let Ok(Ok(json)) = tokio::time::timeout(
        Duration::from_secs(5),
        get_json_with_retry(client, &url, sess),
    )
    .await
    else {
        return Vec::new();
    };
    json["tracks"]["items"]
        .as_array()
        .map(|arr| arr.iter().filter_map(parse_track).collect())
        .unwrap_or_default()
}

/// Точная проверка наличия официального релиза в Spotify: `track:"{clean_title}" artist:"{artist_name}"`.
pub async fn search_exact_track_release(
    artist_name: &str,
    clean_title: &str,
    sess: &SpotifySession,
) -> Vec<Track> {
    let a = artist_name.trim();
    let t = clean_title.trim();
    if a.is_empty() || t.is_empty() {
        return Vec::new();
    }
    let client = spotify_client();
    let q = format!("track:\"{t}\" artist:\"{a}\"");
    let url = format!(
        "https://api.spotify.com/v1/search?q={}&type=track&limit=5",
        urlencoding::encode(&q)
    );
    let Ok(Ok(json)) = tokio::time::timeout(
        Duration::from_secs(4),
        get_json_with_retry(client, &url, sess),
    )
    .await
    else {
        return Vec::new();
    };
    json["tracks"]["items"]
        .as_array()
        .map(|arr| arr.iter().filter_map(parse_track).collect())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::Track;

    #[test]
    fn track_duration_formats_cleanly() {
        let t = Track {
            id: "1".into(),
            title: "Test".into(),
            artist: "Artist".into(),
            artist_id: "a1".into(),
            album_id: "alb1".into(),
            album_name: "Album".into(),
            cover_url: String::new(),
            duration_ms: 185_000,
        };
        assert_eq!(t.duration_str(), "3:05");
    }
}
