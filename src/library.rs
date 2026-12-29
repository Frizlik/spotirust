//! Единая точка доступа к медиатеке: автоматически выбирает бэкенд —
//! внутренний API веб-плеера (бесплатный аккаунт, без 403) или
//! официальный Spotify Web API (OAuth PKCE, для Premium/dev-приложений).

use crate::auth::{ActiveProvider, SpotifySession};
use crate::spotify::{self, Album, Playlist, SpotifyArtistItem, SpotifySearchResult, Track};
use crate::webapi::{self, WebSession};
use crate::yandex::{self, YandexSession};
use std::collections::HashSet;
use std::time::Duration;

#[derive(Clone, Debug)]
pub enum Session {
    /// Бесплатный аккаунт Spotify через open.spotify.com web-player API
    Web(WebSession),
    /// Официальный Spotify OAuth PKCE
    OAuth(SpotifySession),
    /// Полностью изолированная сессия Яндекс Музыки
    Yandex(YandexSession),
}

impl Session {
    pub fn provider(&self) -> ActiveProvider {
        match self {
            Session::Web(_) | Session::OAuth(_) => ActiveProvider::Spotify,
            Session::Yandex(_) => ActiveProvider::Yandex,
        }
    }
    pub fn web(&self) -> Option<&WebSession> {
        match self {
            Session::Web(s) => Some(s),
            _ => None,
        }
    }
    pub fn oauth(&self) -> Option<&SpotifySession> {
        match self {
            Session::OAuth(s) => Some(s),
            _ => None,
        }
    }
    pub fn yandex(&self) -> Option<&YandexSession> {
        match self {
            Session::Yandex(s) => Some(s),
            _ => None,
        }
    }
}

pub async fn get_profile_name(sess: &Session) -> Option<String> {
    match sess {
        Session::Web(s) => webapi::profile_name(s).await,
        Session::OAuth(s) => spotify::get_profile_name(s).await,
        Session::Yandex(s) => yandex::get_profile_name(s).await,
    }
}

/// Полный верхний поиск (строго в рамках выбранного провайдера!)
pub async fn search_all(query: &str, sess: &Session) -> Result<SpotifySearchResult, String> {
    match sess {
        Session::OAuth(s) => spotify::search_all(query, s).await,
        Session::Yandex(s) => yandex::search_all(query, s).await,
        Session::Web(s) => {
            let tracks = tokio::time::timeout(
                Duration::from_secs(6),
                webapi::search_tracks(s, query),
            )
            .await
            .map_err(|_| "Таймаут поиска Spotify (6с)".to_string())??;

            // Извлекаем уникальных исполнителей с реальным 22-символьным Spotify artist.id прямо из найденных треков
            let mut seen = HashSet::new();
            let mut artists = Vec::new();
            for t in &tracks {
                let primary = crate::artist::primary_artist_name(&t.artist);
                if primary.is_empty() || !crate::artist::is_valid_spotify_id(&t.artist_id) {
                    continue;
                }
                if seen.insert(t.artist_id.clone()) {
                    artists.push(SpotifyArtistItem {
                        id: t.artist_id.clone(),
                        name: primary,
                        image_url: t.cover_url.clone(),
                        followers: 0,
                    });
                }
            }
            eprintln!(
                "[SpotiRust][Search] Web search_all q=\"{query}\" -> tracks={}, artists_with_id={}",
                tracks.len(),
                artists.len()
            );
            Ok(SpotifySearchResult {
                tracks,
                artists,
                albums: Vec::new(),
                playlists: Vec::new(),
            })
        }
    }
}

/// Получает Spotify artist_id по имени (строгое совпадение имени — никогда не подменяет
/// артиста на другого с похожим началом вроде «YASMI» -> «Yasmine»).
pub async fn search_artist_id(name: &str, sess: &Session) -> Option<String> {
    match sess {
        Session::OAuth(s) => spotify::search_artist_id(name, s).await,
        Session::Yandex(s) => yandex::search_artist_id(name, s).await,
        Session::Web(s) => {
            let pick_exact = |tracks: &[Track]| -> Option<String> {
                tracks
                    .iter()
                    .find(|t| {
                        crate::artist::is_valid_spotify_id(&t.artist_id)
                            && crate::artist::artist_names_match(
                                &crate::artist::primary_artist_name(&t.artist),
                                name,
                            )
                    })
                    .map(|t| t.artist_id.clone())
            };

            let mut id = None;
            if let Ok(Ok(found)) = tokio::time::timeout(
                Duration::from_secs(4),
                webapi::search_tracks(s, name),
            )
            .await
            {
                id = pick_exact(&found);
            }

            if id.is_none() {
                let scoped_q = format!("artist:\"{}\"", name.trim());
                if let Ok(Ok(found)) = tokio::time::timeout(
                    Duration::from_secs(4),
                    webapi::search_tracks(s, &scoped_q),
                )
                .await
                {
                    id = pick_exact(&found);
                }
            }

            eprintln!(
                "[SpotiRust][Artist] Web search_artist_id name=\"{name}\" -> id={:?}",
                id
            );
            id
        }
    }
}

pub async fn get_new_releases(sess: &Session) -> Result<Vec<Album>, String> {
    match sess {
        Session::Web(s) => webapi::new_releases(s).await,
        Session::OAuth(s) => spotify::get_new_releases(s).await,
        Session::Yandex(s) => yandex::get_new_releases(s).await,
    }
}

pub async fn get_album_tracks(
    album_id: &str,
    album_name: &str,
    album_cover: &str,
    sess: &Session,
) -> Result<Vec<Track>, String> {
    match sess {
        Session::Web(s) => webapi::album_tracks(s, album_id, album_name, album_cover).await,
        Session::OAuth(s) => spotify::get_album_tracks(album_id, album_name, album_cover, s).await,
        Session::Yandex(s) => yandex::get_album_tracks(album_id, album_name, album_cover, s)
            .await
            .map(|(_, _, _, tracks)| tracks),
    }
}

pub async fn get_made_for_you_mixes(sess: &Session) -> Vec<Playlist> {
    match sess {
        Session::Web(s) => webapi::made_for_you(s).await,
        Session::OAuth(s) => spotify::get_made_for_you_mixes(s).await,
        Session::Yandex(s) => yandex::get_made_for_you_mixes(s).await,
    }
}

pub async fn get_radio_for_track(track: &Track, sess: &Session) -> Result<Vec<Track>, String> {
    match sess {
        Session::Web(s) => webapi::radio_for_track(s, track).await,
        Session::OAuth(s) => spotify::get_radio_for_track(track, s).await,
        Session::Yandex(s) => yandex::get_radio_for_track(track, s).await,
    }
}

/// Фолбэк «Радио по треку» через публичный Deezer API (`/artist/{id}/radio` и `/artist/{id}/top`),
/// работает даже без авторизации и когда основной провайдер вернул пустой список.
pub async fn get_deezer_related_tracks(track: &Track) -> Vec<Track> {
    let client = crate::http_client::fast_search_client();
    let artist_name = crate::artist::primary_artist_name(&track.artist);
    let q_base = if !artist_name.trim().is_empty() {
        artist_name.trim().to_string()
    } else {
        track.title.trim().to_string()
    };
    if q_base.is_empty() {
        return Vec::new();
    }

    let search_url = format!(
        "https://api.deezer.com/search/artist?q={}&limit=3",
        urlencoding::encode(&q_base)
    );
    let artist_id: Option<u64> = async {
        let resp = tokio::time::timeout(Duration::from_secs(5), client.get(&search_url).send())
            .await
            .ok()?
            .ok()?;
        let val: serde_json::Value = resp.json().await.ok()?;
        val.get("data")?
            .as_array()?
            .first()?
            .get("id")?
            .as_u64()
    }
    .await;

    let mut raw_items: Vec<serde_json::Value> = Vec::new();
    if let Some(aid) = artist_id {
        let radio_url = format!("https://api.deezer.com/artist/{aid}/radio?limit=20");
        if let Ok(Ok(resp)) =
            tokio::time::timeout(Duration::from_secs(6), client.get(&radio_url).send()).await
        {
            if let Ok(val) = resp.json::<serde_json::Value>().await {
                if let Some(arr) = val.get("data").and_then(|v| v.as_array()) {
                    raw_items.extend(arr.iter().cloned());
                }
            }
        }
        if raw_items.len() < 6 {
            let top_url = format!("https://api.deezer.com/artist/{aid}/top?limit=15");
            if let Ok(Ok(resp)) =
                tokio::time::timeout(Duration::from_secs(6), client.get(&top_url).send()).await
            {
                if let Ok(val) = resp.json::<serde_json::Value>().await {
                    if let Some(arr) = val.get("data").and_then(|v| v.as_array()) {
                        raw_items.extend(arr.iter().cloned());
                    }
                }
            }
        }
    }

    if raw_items.is_empty() {
        let fallback_q = format!("{} {}", artist_name.trim(), track.title.trim());
        let tr_url = format!(
            "https://api.deezer.com/search?q={}&limit=15",
            urlencoding::encode(fallback_q.trim())
        );
        if let Ok(Ok(resp)) =
            tokio::time::timeout(Duration::from_secs(5), client.get(&tr_url).send()).await
        {
            if let Ok(val) = resp.json::<serde_json::Value>().await {
                if let Some(arr) = val.get("data").and_then(|v| v.as_array()) {
                    raw_items.extend(arr.iter().cloned());
                }
            }
        }
    }

    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for item in raw_items {
        let Some(id_num) = item.get("id").and_then(|v| v.as_u64()) else {
            continue;
        };
        let title = item
            .get("title")
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .trim()
            .to_string();
        if title.is_empty() {
            continue;
        }
        let artist = item
            .pointer("/artist/name")
            .and_then(|v| v.as_str())
            .unwrap_or(&track.artist)
            .trim()
            .to_string();
        let dz_id = format!("dz:{id_num}");
        if !seen.insert(dz_id.clone()) {
            continue;
        }
        let album_name = item
            .pointer("/album/title")
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_string();
        let album_id = item
            .pointer("/album/id")
            .and_then(|v| v.as_u64())
            .map(|n| format!("dz:{n}"))
            .unwrap_or_default();
        let cover_url = item
            .pointer("/album/cover_big")
            .or_else(|| item.pointer("/album/cover_medium"))
            .or_else(|| item.pointer("/artist/picture_medium"))
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_string();
        let dur_sec = item.get("duration").and_then(|v| v.as_u64()).unwrap_or(180);
        out.push(Track {
            id: dz_id,
            title,
            artist,
            artist_id: String::new(),
            album_id,
            album_name,
            duration_ms: dur_sec.saturating_mul(1000),
            cover_url,
        });
        if out.len() >= 20 {
            break;
        }
    }
    out
}

/// Единый подбор похожих треков для «Радио по треку» (Autoplay):
/// сначала активный провайдер (Spotify / Яндекс Музыка), затем фолбэк Deezer related tracks.
pub async fn get_autoplay_recommendations(
    seed: &Track,
    sess_opt: Option<&Session>,
    is_wave_pl: bool,
    existing: &[Track],
) -> Vec<Track> {
    if let Some(tok) = sess_opt {
        let fetched = match tok {
            Session::Yandex(ys) if is_wave_pl => yandex::generate_my_wave_next(ys, existing).await,
            _ => get_radio_for_track(seed, tok).await,
        };
        if let Ok(list) = fetched {
            let unique = yandex::dedup_tracks_against(list, existing);
            if !unique.is_empty() {
                return unique;
            }
        }
    }
    let dz = get_deezer_related_tracks(seed).await;
    yandex::dedup_tracks_against(dz, existing)
}

pub async fn generate_my_wave(seed_pool: &[Track], sess: &Session) -> Result<Vec<Track>, String> {
    if let Some(y) = sess.yandex() {
        return yandex::generate_my_wave(y, seed_pool).await;
    }
    if sess.web().is_some() {
        return my_wave_web(seed_pool, sess).await;
    }
    if let Some(s) = sess.oauth() {
        return spotify::generate_my_wave(seed_pool, s).await;
    }
    Err("Нет активной сессии.".into())
}

async fn my_wave_web(seed_pool: &[Track], sess: &Session) -> Result<Vec<Track>, String> {
    use rand::seq::SliceRandom;
    let mut seeds = seed_pool.to_vec();
    if seeds.is_empty() {
        return Err("Сначала подключи аккаунт или найди любой трек.".into());
    }
    let (picked_liked, query_seeds) = {
        let mut rng = rand::thread_rng();
        seeds.shuffle(&mut rng);
        let liked_part: Vec<Track> = seeds.iter().take(12).cloned().collect();
        let mut q_seeds: Vec<Track> = seeds.iter().take(3).cloned().collect();
        if let Some(foreign_seed) = seeds.iter().find(|t| yandex::is_foreign_track(t)) {
            if !q_seeds.iter().any(|x| x.id == foreign_seed.id) {
                q_seeds.push(foreign_seed.clone());
            }
        }
        (liked_part, q_seeds)
    };

    let mut wave: Vec<Track> = picked_liked;
    for seed in query_seeds {
        if let Ok(batch) = get_radio_for_track(&seed, sess).await {
            let unique = yandex::dedup_tracks_against(batch, &wave);
            for t in unique {
                if wave.len() >= 40 {
                    break;
                }
                wave.push(t);
            }
        }
        if wave.len() >= 40 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    if wave.is_empty() {
        return Err("Не удалось собрать «Мою волну».".into());
    }
    wave.truncate(40);
    Ok(yandex::shuffle_spread_artists(wave))
}

pub async fn get_all_liked_tracks<F>(sess: &Session, on_progress: F) -> Result<Vec<Track>, String>
where
    F: FnMut(usize, u64),
{
    match sess {
        Session::Web(s) => webapi::liked_tracks(s, on_progress).await,
        Session::OAuth(s) => spotify::get_all_liked_tracks(s, on_progress).await,
        Session::Yandex(s) => yandex::get_all_liked_tracks(s, on_progress).await,
    }
}

pub async fn get_all_user_playlists(sess: &Session) -> Result<Vec<Playlist>, String> {
    match sess {
        Session::Web(s) => webapi::user_playlists(s).await,
        Session::OAuth(s) => spotify::get_all_user_playlists(s).await,
        Session::Yandex(s) => yandex::get_all_user_playlists(s).await,
    }
}

pub async fn get_all_playlist_tracks<F>(
    playlist_id: &str,
    sess: &Session,
    on_progress: F,
) -> Result<Vec<Track>, String>
where
    F: FnMut(usize, u64),
{
    match sess {
        Session::Web(s) => webapi::playlist_tracks(s, playlist_id, on_progress).await,
        Session::OAuth(s) => spotify::get_all_playlist_tracks(playlist_id, s, on_progress).await,
        Session::Yandex(s) => yandex::get_all_playlist_tracks(playlist_id, s, on_progress).await,
    }
}

/// Собирает официальные треки артиста из активного провайдера (Spotify или Яндекс Музыка).
pub async fn fetch_artist_official_tracks(artist_name: &str, sess: &Session) -> Vec<Track> {
    match sess {
        Session::OAuth(s) => spotify::search_artist_official_tracks(artist_name, s).await,
        Session::Yandex(s) => yandex::fetch_artist_official_tracks(artist_name, s).await,
        Session::Web(s) => {
            let q1 = format!("artist:\"{}\"", artist_name.trim());
            let q2 = artist_name.trim().to_string();
            let (r1, r2) = tokio::join!(
                tokio::time::timeout(Duration::from_secs(5), webapi::search_tracks(s, &q1)),
                tokio::time::timeout(Duration::from_secs(5), webapi::search_tracks(s, &q2)),
            );
            let mut out = Vec::new();
            let mut seen = HashSet::new();
            for list in [
                r1.ok().and_then(|x| x.ok()).unwrap_or_default(),
                r2.ok().and_then(|x| x.ok()).unwrap_or_default(),
            ] {
                for t in list {
                    if seen.insert(t.id.clone()) {
                        out.push(t);
                    }
                }
            }
            out
        }
    }
}

/// Точная проверка наличия трека в официальном каталоге Spotify (`track:"..." artist:"..."`).
pub async fn search_exact_spotify_release(
    artist_name: &str,
    clean_title: &str,
    sess: &Session,
) -> Vec<Track> {
    match sess {
        Session::OAuth(s) => spotify::search_exact_track_release(artist_name, clean_title, s).await,
        Session::Yandex(s) => {
            let q = format!("{} {}", artist_name.trim(), clean_title.trim());
            yandex::search_all(&q, s)
                .await
                .map(|r| r.tracks)
                .unwrap_or_default()
        }
        Session::Web(s) => {
            let q = format!("{} {}", artist_name.trim(), clean_title.trim());
            tokio::time::timeout(Duration::from_secs(4), webapi::search_tracks(s, &q))
                .await
                .ok()
                .and_then(|r| r.ok())
                .unwrap_or_default()
        }
    }
}
