//! Единая точка доступа к медиатеке: автоматически выбирает бэкенд —
//! внутренний API веб-плеера (бесплатный аккаунт, без 403) или
//! официальный Spotify Web API (OAuth PKCE, для Premium/dev-приложений).

use crate::auth::SpotifySession;
use crate::spotify::{self, Album, Playlist, Track};
use crate::webapi::{self, WebSession};
use std::collections::HashSet;
use std::time::Duration;

#[derive(Clone, Debug)]
pub enum Session {
    /// Бесплатный аккаунт через open.spotify.com web-player API
    Web(WebSession),
    /// Официальный OAuth PKCE (требует Premium для dev-режима с февраля 2026)
    OAuth(SpotifySession),
}

impl Session {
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
}

pub async fn get_profile_name(sess: &Session) -> Option<String> {
    match sess {
        Session::Web(s) => webapi::profile_name(s).await,
        Session::OAuth(s) => spotify::get_profile_name(s).await,
    }
}

pub async fn search_tracks(query: &str, sess: &Session) -> Result<Vec<Track>, String> {
    match sess {
        Session::Web(s) => webapi::search_tracks(s, query).await,
        Session::OAuth(s) => spotify::search_tracks(query, s).await,
    }
}

pub async fn get_new_releases(sess: &Session) -> Result<Vec<Album>, String> {
    match sess {
        Session::Web(s) => webapi::new_releases(s).await,
        Session::OAuth(s) => spotify::get_new_releases(s).await,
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
    }
}

pub async fn get_made_for_you_mixes(sess: &Session) -> Vec<Playlist> {
    match sess {
        Session::Web(s) => webapi::made_for_you(s).await,
        Session::OAuth(s) => spotify::get_made_for_you_mixes(s).await,
    }
}

pub async fn get_radio_for_track(track: &Track, sess: &Session) -> Result<Vec<Track>, String> {
    match sess {
        Session::Web(s) => webapi::radio_for_track(s, track).await,
        Session::OAuth(s) => spotify::get_radio_for_track(track, s).await,
    }
}

pub async fn generate_my_wave(seed_pool: &[Track], sess: &Session) -> Result<Vec<Track>, String> {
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

pub async fn get_all_liked_tracks<F>(sess: &Session, on_progress: F) -> Result<Vec<Track>, String>
where
    F: FnMut(usize, u64),
{
    match sess {
        Session::Web(s) => webapi::liked_tracks(s, on_progress).await,
        Session::OAuth(s) => spotify::get_all_liked_tracks(s, on_progress).await,
    }
}

pub async fn get_all_user_playlists(sess: &Session) -> Result<Vec<Playlist>, String> {
    match sess {
        Session::Web(s) => webapi::user_playlists(s).await,
        Session::OAuth(s) => spotify::get_all_user_playlists(s).await,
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
    }
}
