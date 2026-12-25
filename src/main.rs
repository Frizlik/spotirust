mod artist;
mod auth;
mod cookies;
mod library;
mod lyrics;
mod spotify;
mod updater;
mod webapi;
mod youtube;

use artist::{ArtistProfile, ArtistSummary};
use dioxus::prelude::*;
use lyrics::LyricsData;
use rand::seq::SliceRandom;
use spotify::{Album, Playlist, Track};
use std::collections::{HashMap, HashSet};
use updater::UpdateInfo;

#[cfg(feature = "desktop")]
fn main() {
    // Разрешаем WebView2 автозапуск звука в iframe при переключении и кроссфейде
    std::env::set_var(
        "WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS",
        "--autoplay-policy=no-user-gesture-required",
    );
    use dioxus::desktop::{Config, LogicalSize, WindowBuilder};
    let cfg = Config::new().with_menu(None).with_window(
        WindowBuilder::new()
            .with_title("Spotify")
            .with_inner_size(LogicalSize::new(1360.0, 860.0)),
    );
    dioxus::LaunchBuilder::desktop().with_cfg(cfg).launch(App);
}

#[cfg(not(feature = "desktop"))]
fn main() {
    dioxus::launch(App);
}

#[derive(Clone, Copy, PartialEq)]
enum Tab {
    Home,
    Library,
    Queue,
    Artist,
    Lyrics,
}

#[derive(Clone, Copy, PartialEq)]
enum LeftFilter {
    Playlists,
    Artists,
}

#[derive(Clone, Copy, PartialEq)]
enum RightView {
    NowPlaying,
    UpNext,
}

fn format_total_duration(tracks: &[Track]) -> String {
    let total_sec: u64 = tracks.iter().map(|t| t.duration_ms / 1000).sum();
    let hours = total_sec / 3600;
    let mins = (total_sec % 3600) / 60;
    if hours > 0 {
        format!("{hours} ч {mins} мин")
    } else {
        format!("{mins} мин")
    }
}

fn extract_library_artists(liked: &[Track], queue: &[Track]) -> Vec<(String, Option<String>)> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for tr in liked.iter().chain(queue.iter()) {
        let name = artist::primary_artist_name(&tr.artist);
        if !name.is_empty() && seen.insert(name.to_lowercase()) {
            let sp_id = if artist::is_valid_spotify_id(&tr.artist_id) {
                Some(tr.artist_id.clone())
            } else {
                None
            };
            out.push((name, sp_id));
            if out.len() >= 30 {
                break;
            }
        }
    }
    out
}

fn build_artist_id_map(liked: &[Track], queue: &[Track]) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for tr in liked.iter().chain(queue.iter()) {
        if artist::is_valid_spotify_id(&tr.artist_id) {
            let key = artist::primary_artist_name(&tr.artist).to_lowercase();
            if !key.is_empty() {
                map.entry(key).or_insert_with(|| tr.artist_id.clone());
            }
        }
    }
    map
}

const STYLE: &str = r#"
* { box-sizing: border-box; margin: 0; padding: 0; font-family: 'Circular', -apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, sans-serif; }
body { background: #000000; color: #FFFFFF; user-select: none; -webkit-tap-highlight-color: transparent; overflow: hidden; }
.shell { display: flex; flex-direction: column; height: 100vh; width: 100vw; background: #000000; }

/* Тёмные тонкие скроллбары как в оригинальном Spotify */
::-webkit-scrollbar { width: 8px; height: 8px; }
::-webkit-scrollbar-track { background: transparent; }
::-webkit-scrollbar-thumb { background: rgba(255,255,255,0.22); border-radius: 4px; }
::-webkit-scrollbar-thumb:hover { background: rgba(255,255,255,0.38); }

/* === 1. ВЕРХНЯЯ ПАНЕЛЬ SPOTIFY === */
.topbar { height: 60px; padding: 8px 16px; display: flex; align-items: center; justify-content: space-between; gap: 12px; background: #000000; flex-shrink: 0; }
.topbar-left { display: flex; align-items: center; gap: 8px; min-width: 140px; }
.nav-arrow { width: 32px; height: 32px; border-radius: 50%; background: #121212; border: none; color: #b3b3b3; display: flex; align-items: center; justify-content: center; cursor: pointer; }
.nav-arrow:hover { background: #1f1f1f; color: #fff; }
.topbar-center { flex: 1; max-width: 540px; display: flex; align-items: center; gap: 8px; }
.home-circle { width: 44px; height: 44px; border-radius: 50%; background: #1f1f1f; border: none; color: #fff; display: flex; align-items: center; justify-content: center; cursor: pointer; flex-shrink: 0; transition: transform 0.12s, background 0.15s; }
.home-circle:hover { background: #2a2a2a; transform: scale(1.04); }
.top-search-wrap { flex: 1; display: flex; align-items: center; background: #1f1f1f; border-radius: 999px; padding: 0 14px; height: 44px; gap: 10px; border: 1.5px solid transparent; transition: border-color 0.15s, background 0.15s; }
.top-search-wrap:focus-within { border-color: #fff; background: #262626; }
.top-search-input { flex: 1; background: transparent; border: none; color: #fff; font-size: 14px; outline: none; }
.top-search-input::placeholder { color: #b3b3b3; }
.topbar-right { display: flex; align-items: center; gap: 10px; justify-content: flex-end; min-width: 140px; }
.avatar-btn { background: #1DB954; color: #000; border: none; border-radius: 999px; padding: 8px 18px; font-weight: 700; font-size: 13px; cursor: pointer; transition: transform 0.1s, background 0.15s; }
.avatar-btn:hover { background: #1ed760; transform: scale(1.03); }
.avatar-circle { width: 36px; height: 36px; border-radius: 50%; background: #b49bc8; color: #000; border: 4px solid #1f1f1f; font-weight: 800; font-size: 14px; cursor: pointer; display: flex; align-items: center; justify-content: center; }

/* === 2. 3-КОЛОНОЧНОЕ РАБОЧЕЕ ПРОСТРАНСТВО === */
.workspace { display: flex; flex: 1; min-height: 0; gap: 8px; padding: 0 8px; }
.left-col { display: none; width: 290px; flex-shrink: 0; background: #121212; border-radius: 8px; flex-direction: column; overflow: hidden; }
.left-header { padding: 14px 16px 8px; display: flex; align-items: center; justify-content: space-between; font-size: 15px; font-weight: 700; color: #b3b3b3; }
.left-pills { display: flex; gap: 6px; padding: 4px 12px 8px; overflow-x: auto; flex-shrink: 0; }
.left-filter-box { padding: 0 12px 8px; flex-shrink: 0; }
.left-filter-input { width: 100%; background: #222; border: none; border-radius: 6px; padding: 7px 10px; color: #fff; font-size: 12px; outline: none; }
.left-filter-input::placeholder { color: #888; }
.left-list { flex: 1; overflow-y: auto; padding: 0 8px 12px; }

.center-col { flex: 1; min-width: 0; background: linear-gradient(180deg, #222222 0%, #121212 260px, #121212 100%); border-radius: 8px; display: flex; flex-direction: column; overflow: hidden; }
.center-pills { display: flex; gap: 8px; padding: 14px 24px 8px; flex-shrink: 0; }
.pill { background: rgba(255,255,255,0.08); color: #fff; border: none; border-radius: 999px; padding: 6px 14px; font-size: 13px; font-weight: 600; cursor: pointer; white-space: nowrap; transition: background 0.14s; }
.pill:hover { background: rgba(255,255,255,0.16); }
.pill.active { background: #fff; color: #000; font-weight: 700; }
.center-scroll { flex: 1; overflow-y: auto; padding: 0 0 28px; }
.center-pad { padding: 8px 24px 0; }

/* === ПРАВАЯ КОЛОНКА (СЕЙЧАС ИГРАЕТ / ОЧЕРЕДЬ) === */
.right-col { display: none; width: 300px; flex-shrink: 0; background: #121212; border-radius: 8px; flex-direction: column; padding: 14px 16px; overflow-y: auto; gap: 14px; }
.right-top { display: flex; align-items: center; justify-content: space-between; gap: 8px; }
.right-heading { font-size: 14px; font-weight: 700; color: #fff; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.right-cover { width: 100%; aspect-ratio: 1 / 1; border-radius: 8px; object-fit: cover; background: #282828; box-shadow: 0 10px 26px rgba(0,0,0,0.55); }
.right-track-title { font-size: 21px; font-weight: 800; line-height: 1.2; }
.right-track-artist { font-size: 14px; color: #b3b3b3; margin-top: 4px; cursor: pointer; display: inline-block; }
.right-track-artist:hover { color: #fff; text-decoration: underline; }

.about-artist-card { background: #1f1f1f; border-radius: 10px; overflow: hidden; cursor: pointer; transition: background 0.15s; }
.about-artist-card:hover { background: #262626; }
.about-artist-banner { position: relative; height: 165px; background: #282828; overflow: hidden; }
.about-artist-banner img { width: 100%; height: 100%; object-fit: cover; }
.about-artist-banner::after { content: ''; position: absolute; inset: 0; background: linear-gradient(180deg, rgba(0,0,0,0.45) 0%, rgba(0,0,0,0.05) 55%, rgba(18,18,18,0.85) 100%); }
.about-artist-tag { position: absolute; top: 12px; left: 12px; z-index: 2; font-size: 13px; font-weight: 700; color: #fff; text-shadow: 0 1px 4px rgba(0,0,0,0.7); }
.about-artist-body { padding: 14px; display: flex; flex-direction: column; gap: 6px; }
.about-artist-name { font-size: 16px; font-weight: 800; color: #fff; }
.about-artist-stat { font-size: 13px; color: #b3b3b3; }

.upnext-card { background: #1f1f1f; border-radius: 10px; padding: 12px; display: flex; flex-direction: column; gap: 8px; }
.upnext-head { display: flex; justify-content: space-between; align-items: center; font-size: 13px; font-weight: 700; }

/* === ГЛАВНАЯ: СЕТКА БЫСТРОГО ДОСТУПА (6 ПЛИТОК КАК В SPOTIFY) === */
.quick-grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(220px, 1fr)); gap: 10px; margin: 12px 0 22px; }
.quick-tile { display: flex; align-items: center; gap: 12px; background: rgba(255,255,255,0.07); border-radius: 6px; overflow: hidden; cursor: pointer; position: relative; height: 56px; padding-right: 44px; transition: background 0.16s; }
.quick-tile:hover { background: rgba(255,255,255,0.16); }
.quick-tile img, .quick-tile-liked { width: 56px; height: 56px; object-fit: cover; flex-shrink: 0; }
.quick-tile-liked { background: linear-gradient(135deg, #450af5, #8e8ee5 60%, #c4efd9); display: flex; align-items: center; justify-content: center; }
.quick-tile-name { font-size: 14px; font-weight: 700; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.quick-play { position: absolute; right: 10px; width: 34px; height: 34px; border-radius: 50%; background: #1DB954; color: #000; display: flex; align-items: center; justify-content: center; opacity: 0; box-shadow: 0 4px 12px rgba(0,0,0,0.5); transition: opacity 0.15s; }
.quick-tile:hover .quick-play { opacity: 1; }

/* === КАРТОЧКИ И КАРУСЕЛИ === */
.section-head { display: flex; align-items: center; justify-content: space-between; margin: 22px 0 12px; }
.section-title { font-size: 22px; font-weight: 800; letter-spacing: -0.4px; }
.show-all { font-size: 13px; font-weight: 700; color: #b3b3b3; cursor: pointer; }
.show-all:hover { color: #fff; text-decoration: underline; }
.h-scroll { display: flex; gap: 14px; overflow-x: auto; padding-bottom: 10px; }
.card { width: 166px; flex-shrink: 0; cursor: pointer; background: #181818; padding: 12px; border-radius: 8px; transition: background 0.16s; position: relative; }
.card:hover { background: #282828; }
.card img { width: 142px; height: 142px; border-radius: 6px; object-fit: cover; background: #282828; box-shadow: 0 8px 20px rgba(0,0,0,0.45); }
.card.artist-card img { border-radius: 50%; }
.card-play { position: absolute; right: 18px; bottom: 64px; width: 44px; height: 44px; border-radius: 50%; background: #1DB954; color: #000; display: flex; align-items: center; justify-content: center; box-shadow: 0 8px 18px rgba(0,0,0,0.6); opacity: 0; transform: translateY(6px); transition: opacity 0.16s, transform 0.16s; }
.card:hover .card-play { opacity: 1; transform: translateY(0); }
.card-name { font-size: 14px; font-weight: 700; margin-top: 10px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.card-sub { font-size: 12px; color: #a7a7a7; margin-top: 4px; display: -webkit-box; -webkit-line-clamp: 2; -webkit-box-orient: vertical; overflow: hidden; line-height: 1.35; }

/* === ШАПКА ПЛЕЙЛИСТА / АЛЬБОМА (КАК В SPOTIFY) === */
.pl-hero { display: flex; align-items: flex-end; gap: 22px; padding: 26px 24px 22px; background: linear-gradient(180deg, #3c3a6e 0%, #1d1c30 70%, #121212 100%); }
.pl-hero-cover { width: 184px; height: 184px; border-radius: 6px; object-fit: cover; box-shadow: 0 12px 36px rgba(0,0,0,0.6); flex-shrink: 0; background: #282828; }
.pl-hero-liked { width: 184px; height: 184px; border-radius: 6px; background: linear-gradient(135deg, #450af5, #8e8ee5 60%, #c4efd9); display: flex; align-items: center; justify-content: center; box-shadow: 0 12px 36px rgba(0,0,0,0.6); flex-shrink: 0; }
.pl-hero-meta { display: flex; flex-direction: column; gap: 8px; min-width: 0; }
.pl-hero-type { font-size: 12px; font-weight: 700; text-transform: uppercase; letter-spacing: 0.8px; color: #e5e5e5; }
.pl-hero-title { font-size: 42px; font-weight: 900; letter-spacing: -1.2px; line-height: 1.08; overflow: hidden; text-overflow: ellipsis; display: -webkit-box; -webkit-line-clamp: 2; -webkit-box-orient: vertical; }
.pl-hero-sub { font-size: 13px; color: #d0d0d0; font-weight: 500; }

.action-bar { display: flex; align-items: center; gap: 16px; padding: 18px 24px 12px; flex-wrap: wrap; }
.big-play-btn { width: 54px; height: 54px; border-radius: 50%; background: #1DB954; color: #000; border: none; display: flex; align-items: center; justify-content: center; cursor: pointer; box-shadow: 0 8px 20px rgba(0,0,0,0.45); transition: transform 0.12s, background 0.15s; flex-shrink: 0; }
.big-play-btn:hover { background: #1ed760; transform: scale(1.05); }
.follow-btn { background: transparent; color: #fff; border: 1px solid rgba(255,255,255,0.45); border-radius: 999px; padding: 8px 20px; font-size: 13px; font-weight: 700; cursor: pointer; }
.follow-btn:hover { border-color: #fff; transform: scale(1.02); }
.follow-btn.on { border-color: #1DB954; color: #1DB954; }
.pl-filter-input { margin-left: auto; background: rgba(255,255,255,0.08); border: 1px solid transparent; border-radius: 6px; padding: 7px 12px; color: #fff; font-size: 13px; outline: none; width: 220px; }
.pl-filter-input:focus { border-color: rgba(255,255,255,0.35); background: rgba(255,255,255,0.12); }

/* === ПРОФИЛЬ АРТИСТА (HERO BANNER + ВЕРИФИКАЦИЯ + СЛУШАТЕЛИ) === */
.artist-hero { position: relative; min-height: 280px; padding: 28px 28px 24px; display: flex; flex-direction: column; justify-content: flex-end; background: #242424; overflow: hidden; }
.artist-hero-bg { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: cover; object-position: center 25%; filter: brightness(0.62); }
.artist-hero::after { content: ''; position: absolute; inset: 0; background: linear-gradient(180deg, rgba(0,0,0,0.15) 0%, rgba(18,18,18,0.65) 65%, #121212 100%); }
.artist-hero-content { position: relative; z-index: 2; display: flex; flex-direction: column; gap: 8px; }
.verified-row { display: flex; align-items: center; gap: 7px; font-size: 13px; font-weight: 600; color: #fff; }
.artist-hero-name { font-size: 56px; font-weight: 900; letter-spacing: -1.8px; line-height: 1.04; text-shadow: 0 4px 24px rgba(0,0,0,0.65); }
.artist-hero-stats { font-size: 15px; font-weight: 500; color: #e8e8e8; margin-top: 4px; }
.artist-bio-card { background: #1f1f1f; border-radius: 10px; padding: 18px 20px; margin-top: 10px; max-width: 760px; color: #d6d6d6; font-size: 14px; line-height: 1.6; }

/* === ЭКРАН ТЕКСТА ПЕСНИ (КАК В SPOTIFY) === */
.lyrics-stage { min-height: 100%; padding: 32px 40px 120px; background: linear-gradient(180deg, #214e5f 0%, #173440 42%, #121212 100%); }
.lyrics-header { display: flex; align-items: center; gap: 16px; margin-bottom: 28px; }
.lyrics-header img { width: 64px; height: 64px; border-radius: 6px; object-fit: cover; box-shadow: 0 8px 24px rgba(0,0,0,0.45); }
.lyrics-badge { display: inline-block; font-size: 11px; font-weight: 700; text-transform: uppercase; letter-spacing: 0.7px; background: rgba(255,255,255,0.14); color: #fff; padding: 3px 9px; border-radius: 999px; margin-top: 6px; }
.lyrics-body { max-width: 780px; display: flex; flex-direction: column; gap: 14px; }
.lyric-line { font-size: 27px; font-weight: 800; line-height: 1.38; color: rgba(255,255,255,0.42); cursor: pointer; transition: color 0.18s ease, transform 0.18s ease; transform-origin: left center; }
.lyric-line:hover { color: rgba(255,255,255,0.86); }
.lyric-line.past { color: rgba(255,255,255,0.72); }
.lyric-line.active { color: #ffffff; transform: scale(1.02); }
.lyric-plain { max-width: 760px; font-size: 21px; font-weight: 700; line-height: 1.65; color: rgba(255,255,255,0.92); white-space: pre-wrap; }
.lyrics-card-mini { background: linear-gradient(135deg, #24576b, #1a3744); border-radius: 10px; padding: 14px; display: flex; flex-direction: column; gap: 8px; cursor: pointer; transition: filter 0.15s; }
.lyrics-card-mini:hover { filter: brightness(1.1); }
.lyrics-card-mini-text { font-size: 13px; font-weight: 700; line-height: 1.45; color: rgba(255,255,255,0.9); display: -webkit-box; -webkit-line-clamp: 4; -webkit-box-orient: vertical; overflow: hidden; white-space: pre-wrap; }

/* === ТАБЛИЦА ТРЕКОВ КАК В SPOTIFY === */
.track-table-head { display: grid; grid-template-columns: 36px minmax(200px, 2.2fr) minmax(110px, 1.2fr) 62px; gap: 12px; padding: 8px 16px; border-bottom: 1px solid rgba(255,255,255,0.1); color: #a7a7a7; font-size: 12px; font-weight: 600; text-transform: uppercase; letter-spacing: 0.6px; margin: 0 12px 6px; }
.track-row { display: grid; grid-template-columns: 36px minmax(200px, 2.2fr) minmax(110px, 1.2fr) 62px; gap: 12px; align-items: center; padding: 7px 16px; margin: 0 12px; border-radius: 6px; cursor: pointer; }
.track-row:hover { background: rgba(255,255,255,0.09); }
.track-row.playing { background: rgba(29,185,84,0.12); }
.track-num { font-size: 14px; color: #a7a7a7; text-align: center; font-variant-numeric: tabular-nums; }
.track-row.playing .track-num { color: #1DB954; font-weight: 800; }
.track-main { display: flex; align-items: center; gap: 12px; min-width: 0; }
.track-album, .track-plays { font-size: 13px; color: #a7a7a7; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; font-variant-numeric: tabular-nums; }
.track-plays { text-align: right; }
.artist-link { color: #a7a7a7; cursor: pointer; }
.artist-link:hover { color: #fff; text-decoration: underline; }

.row { display: flex; align-items: center; gap: 12px; padding: 7px 8px; border-radius: 6px; cursor: pointer; }
.row:hover { background: rgba(255,255,255,0.08); }
.row.selected { background: rgba(255,255,255,0.14); }
.cover { width: 44px; height: 44px; border-radius: 4px; object-fit: cover; background: #282828; flex-shrink: 0; }
.cover.round { border-radius: 50%; }
.liked-box { width: 44px; height: 44px; border-radius: 4px; background: linear-gradient(135deg, #450af5, #8e8ee5 60%, #c4efd9); display: flex; align-items: center; justify-content: center; flex-shrink: 0; }
.meta { flex: 1; min-width: 0; }
.title { font-size: 14px; font-weight: 600; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.title.active { color: #1DB954; }
.sub { font-size: 12px; color: #a7a7a7; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; margin-top: 2px; }
.dur { font-size: 13px; color: #a7a7a7; text-align: right; font-variant-numeric: tabular-nums; }

/* === 3. НИЖНЯЯ ПАНЕЛЬ ПЛЕЕРА === */
.player-bar { height: 82px; background: #000000; padding: 0 16px; display: flex; align-items: center; justify-content: space-between; gap: 16px; flex-shrink: 0; border-top: 1px solid #161616; }
.pb-left { width: 29%; min-width: 170px; display: flex; align-items: center; gap: 12px; }
.pb-center { flex: 1; max-width: 600px; display: flex; flex-direction: column; align-items: center; gap: 6px; }
.pb-btns { display: flex; align-items: center; gap: 18px; }
.pb-play { width: 36px; height: 36px; border-radius: 50%; background: #fff; color: #000; border: none; display: flex; align-items: center; justify-content: center; cursor: pointer; transition: transform 0.1s; }
.pb-play:hover { transform: scale(1.07); }
.pb-scrub-row { width: 100%; display: flex; align-items: center; gap: 8px; font-size: 11px; color: #a7a7a7; font-variant-numeric: tabular-nums; }
.pb-scrub { flex: 1; accent-color: #1DB954; height: 4px; cursor: pointer; }
.pb-right { width: 29%; display: flex; align-items: center; justify-content: flex-end; gap: 10px; }
.vol-slider { width: 96px; accent-color: #1DB954; height: 4px; cursor: pointer; }
.ctrl-btn { background: none; border: none; color: #b3b3b3; cursor: pointer; display: flex; align-items: center; justify-content: center; padding: 4px; }
.ctrl-btn:hover { color: #fff; }
.ctrl-btn.on { color: #1DB954; }

.status-bar { padding: 8px 14px; font-size: 12px; color: #1DB954; background: rgba(29,185,84,0.12); margin: 10px 20px 0; border-radius: 6px; flex-shrink: 0; }
.status-bar.err { color: #ff6b6b; background: rgba(255,107,107,0.16); }
.mobile-nav { display: flex; height: 54px; background: #000; border-top: 1px solid #1f1f1f; justify-content: space-around; align-items: center; flex-shrink: 0; }
.nav-item { display: flex; flex-direction: column; align-items: center; gap: 3px; font-size: 11px; color: #a7a7a7; cursor: pointer; }
.nav-item.active { color: #fff; font-weight: 700; }

.modal-bg { position: fixed; inset: 0; background: rgba(0,0,0,0.85); display: flex; align-items: center; justify-content: center; z-index: 100; padding: 16px; }
.modal { background: #181818; border: 1px solid #2a2a2a; border-radius: 12px; padding: 22px; width: 100%; max-width: 480px; display: flex; flex-direction: column; gap: 12px; max-height: 90vh; overflow-y: auto; }
.modal h3 { font-size: 18px; font-weight: 800; }
.modal p { font-size: 13px; color: #b3b3b3; line-height: 1.5; }
.modal-input { width: 100%; padding: 11px 14px; border-radius: 8px; border: 1px solid #333; background: #242424; color: #fff; font-size: 13px; outline: none; }
.modal-actions { display: flex; gap: 10px; justify-content: flex-end; margin-top: 4px; flex-wrap: wrap; }

@media (min-width: 960px) {
  .left-col { display: flex; }
  .right-col { display: flex; }
  .mobile-nav { display: none; }
}
@media (max-width: 959px) {
  .topbar-left, .topbar-right { min-width: auto; }
  .pb-right { display: none; }
  .pb-left { width: 42%; min-width: 0; }
  .pl-hero { flex-direction: column; align-items: flex-start; }
  .pl-hero-cover, .pl-hero-liked { width: 130px; height: 130px; }
  .pl-hero-title { font-size: 28px; }
  .artist-hero-name { font-size: 36px; }
  .track-table-head, .track-row { grid-template-columns: 28px 1fr 52px; }
  .track-album, .track-plays { display: none; }
}
"#;

#[component]
fn App() -> Element {
    let mut tab = use_signal(|| Tab::Home);
    let mut nav_back = use_signal(|| Vec::<Tab>::new());
    let mut left_filter = use_signal(|| LeftFilter::Playlists);
    let mut left_search = use_signal(|| String::new());
    let mut right_view = use_signal(|| RightView::NowPlaying);
    let mut playlist_filter = use_signal(|| String::new());

    let mut token = use_signal(|| Option::<library::Session>::None);
    let mut user_name = use_signal(|| Option::<String>::None);
    let mut show_login_modal = use_signal(|| false);
    let mut show_update_modal = use_signal(|| false);
    let initial_cfg = auth::load_config();
    let mut client_id_input = use_signal(move || initial_cfg.spotify_client_id.clone());
    let mut spdc_input = use_signal(|| String::new());
    let mut update_repo_input = use_signal(|| auth::load_config().update_repo);
    let mut auto_check_updates = use_signal(|| auth::load_config().auto_check_updates);
    let available_update = use_signal(|| Option::<UpdateInfo>::None);
    let update_status = use_signal(|| String::new());
    let is_downloading_update = use_signal(|| false);

    let mut crossfade_secs = use_signal(|| 5u32);
    let mut volume_pct = use_signal(|| 85u32);
    let mut is_muted = use_signal(|| false);
    let yt_player_url = use_signal(|| String::new());

    let made_for_you = use_signal(|| Vec::<Playlist>::new());
    let new_releases = use_signal(|| Vec::<Album>::new());
    let liked_cache = use_signal(|| Vec::<Track>::new());
    let playlists = use_signal(|| Vec::<Playlist>::new());

    let mut search_query = use_signal(|| String::new());
    let queue_title = use_signal(|| String::from("Моя волна"));
    let queue_subtitle = use_signal(|| String::from("ПЛЕЙЛИСТ"));
    let queue_cover = use_signal(|| String::new());
    let queue_is_liked = use_signal(|| false);
    let active_playlist_id = use_signal(|| String::new());
    let queue = use_signal(|| Vec::<Track>::new());

    // Профиль артиста + карточка текущего артиста в правой колонке + текст песни
    let artist_profile = use_signal(|| Option::<ArtistProfile>::None);
    let artist_loading = use_signal(|| false);
    let mut followed_artists = use_signal(|| HashSet::<String>::new());
    let current_artist_summary = use_signal(|| Option::<ArtistSummary>::None);
    let current_lyrics = use_signal(|| Option::<LyricsData>::None);
    let lyrics_loading = use_signal(|| false);

    let current_track = use_signal(|| Option::<Track>::None);
    let current_idx = use_signal(|| Option::<usize>::None);
    let play_gen = use_signal(|| 0u64);
    let is_playing = use_signal(|| false);
    let mut autoplay_wave = use_signal(|| true);
    let mut status = use_signal(|| {
        String::from("Нажми «Войти» справа сверху, чтобы подключить свою медиатеку Spotify")
    });
    let mut is_err = use_signal(|| false);

    let go_tab = move |next: Tab| {
        let mut tab = tab;
        let mut nav_back = nav_back;
        let cur = *tab.read();
        if cur != next {
            let mut h = nav_back.read().clone();
            h.push(cur);
            if h.len() > 20 {
                h.remove(0);
            }
            nav_back.set(h);
            tab.set(next);
        }
    };

    let sync_all = move |tok: library::Session| {
        let mut is_err = is_err;
        let mut status = status;
        let mut user_name = user_name;
        let mut playlists = playlists;
        let mut new_releases = new_releases;
        let mut made_for_you = made_for_you;
        let mut liked_cache = liked_cache;
        spawn(async move {
            is_err.set(false);
            status.set("Подключаю медиатеку Spotify...".into());
            user_name.set(library::get_profile_name(&tok).await);

            if let Ok(pls) = library::get_all_user_playlists(&tok).await {
                playlists.set(pls);
            }
            if let Ok(rel) = library::get_new_releases(&tok).await {
                new_releases.set(rel);
            }
            let mixes = library::get_made_for_you_mixes(&tok).await;
            made_for_you.set(mixes);

            match library::get_all_liked_tracks(&tok, |loaded, total| {
                status.set(format!(
                    "Синхронизация «Любимых треков»: {loaded} / {total}..."
                ));
            })
            .await
            {
                Ok(all_liked) => {
                    let count = all_liked.len();
                    liked_cache.set(all_liked);
                    is_err.set(false);
                    status.set(format!(
                        "Медиатека подключена • {count} любимых треков"
                    ));
                }
                Err(e) => {
                    is_err.set(true);
                    status.set(format!("Ошибка загрузки треков: {e}"));
                }
            }
        });
    };

    // Инициализация моста YouTube IFrame Dual-Deck + восстановление сессии + автообновление
    use_effect(move || {
        let _ = document::eval(r#"
window.__spDeck = window.__spDeck || (function() {
    let iframeReady = false;
    let pendingCmds = [];

    function frameWin() {
        const f = document.getElementById('sp-yt-frame');
        return f && f.contentWindow ? f.contentWindow : null;
    }

    function send(payload) {
        const msg = Object.assign({ type: 'spCmd' }, payload);
        const w = frameWin();
        if (w && iframeReady) {
            w.postMessage(msg, '*');
        } else {
            pendingCmds.push(msg);
        }
    }

    function flush() {
        const w = frameWin();
        if (!w) return;
        while (pendingCmds.length > 0) {
            w.postMessage(pendingCmds.shift(), '*');
        }
    }

    function fmt(sec) {
        if (!isFinite(sec) || sec < 0) return '0:00';
        const m = Math.floor(sec / 60);
        const s = Math.floor(sec % 60);
        return m + ':' + (s < 10 ? '0' : '') + s;
    }

    let lastActiveLyricIdx = -1;

    function updateSyncedLyrics(curSec) {
        const nodes = document.querySelectorAll('.lyric-line[data-ts]');
        if (!nodes.length) { lastActiveLyricIdx = -1; return; }
        let activeIdx = -1;
        for (let i = 0; i < nodes.length; i++) {
            const ts = parseFloat(nodes[i].dataset.ts || '0');
            if (curSec + 0.25 >= ts) activeIdx = i;
            else break;
        }
        if (activeIdx === lastActiveLyricIdx) return;
        lastActiveLyricIdx = activeIdx;
        for (let i = 0; i < nodes.length; i++) {
            nodes[i].classList.toggle('active', i === activeIdx);
            nodes[i].classList.toggle('past', i < activeIdx);
        }
        if (activeIdx >= 0) {
            try { nodes[activeIdx].scrollIntoView({ behavior: 'smooth', block: 'center' }); } catch (_) {}
        }
    }

    window.addEventListener('message', function(ev) {
        const d = ev.data;
        if (!d || d.type !== 'spDeck') return;
        if (d.event === 'ready') {
            iframeReady = true;
            flush();
        } else if (d.event === 'timeupdate') {
            const s = document.getElementById('pb-scrub');
            const c = document.getElementById('pb-cur');
            const durEl = document.getElementById('pb-dur');
            if (s && d.duration > 0) s.value = (d.current / d.duration) * 100;
            if (c) c.textContent = fmt(d.current);
            if (durEl && d.duration > 0) durEl.textContent = fmt(d.duration);
            updateSyncedLyrics(d.current);
        } else if (d.event === 'state') {
            const btn = document.getElementById(d.playing ? 'sp-state-playing' : 'sp-state-paused');
            if (btn) btn.click();
        } else if (d.event === 'crossfade_advance') {
            lastActiveLyricIdx = -1;
            const btn = document.getElementById('sp-crossfade-advance');
            if (btn) btn.click();
        } else if (d.event === 'ended') {
            lastActiveLyricIdx = -1;
            const btn = document.getElementById('sp-ended-trigger');
            if (btn) btn.click();
        } else if (d.event === 'error') {
            const btn = document.getElementById('sp-audio-error');
            if (btn) btn.click();
        }
    });

    return {
        playNow(ids) {
            lastActiveLyricIdx = -1;
            const s = document.getElementById('pb-scrub');
            const c = document.getElementById('pb-cur');
            if (s) s.value = 0;
            if (c) c.textContent = '0:00';
            send({ cmd: 'playNow', ids });
        },
        preloadNext(ids) {
            send({ cmd: 'preloadNext', ids });
        },
        toggle() {
            send({ cmd: 'toggle' });
        },
        seek(pct) {
            send({ cmd: 'seek', pct: Number(pct) });
        },
        seekToSec(sec) {
            send({ cmd: 'seekToSec', sec: Number(sec) });
        },
        setVolume(vol) {
            send({ cmd: 'setVolume', vol: Number(vol) });
        },
        setCrossfade(sec) {
            send({ cmd: 'setCrossfade', sec: Number(sec) });
        }
    };
})();
"#);

        let mut yt_player_url = yt_player_url;
        spawn(async move {
            if let Ok(url) = youtube::ensure_yt_player_url().await {
                yt_player_url.set(url);
            }
        });

        let mut token = token;
        let mut status = status;
        let mut is_err = is_err;
        let mut user_name = user_name;
        let mut available_update = available_update;
        let mut update_status = update_status;
        spawn(async move {
            if let Some(saved_web) = webapi::load_saved_web_session() {
                status.set("Восстанавливаю сессию Spotify...".into());
                match webapi::profile_name(&saved_web).await {
                    Some(name) => {
                        let sess = library::Session::Web(saved_web);
                        user_name.set(Some(name));
                        token.set(Some(sess.clone()));
                        sync_all(sess);
                        return;
                    }
                    None => {
                        webapi::clear_web_session();
                    }
                }
            }
            if let Some(saved) = auth::load_saved_session() {
                status.set("Восстанавливаю сессию Spotify...".into());
                match auth::ensure_valid_session(saved).await {
                    Ok(valid) => {
                        let sess = library::Session::OAuth(valid);
                        token.set(Some(sess.clone()));
                        sync_all(sess);
                    }
                    Err(e) => {
                        is_err.set(true);
                        status.set(e);
                    }
                }
            }
        });
        spawn(async move {
            let cfg = auth::load_config();
            if cfg.auto_check_updates && !cfg.update_repo.trim().is_empty() {
                if let Ok(Some(info)) = updater::check_for_updates(&cfg.update_repo).await {
                    update_status.set(format!("Доступно обновление v{}!", info.version));
                    available_update.set(Some(info));
                }
            }
        });
    });

    let open_artist = move |artist_name: String, sp_id_hint: Option<String>| {
        let mut artist_loading = artist_loading;
        let mut artist_profile = artist_profile;
        let mut is_err = is_err;
        let mut status = status;
        let clean = artist::primary_artist_name(&artist_name);
        if clean.is_empty() {
            return;
        }
        let mut resolved_sp_id = sp_id_hint.filter(|id| artist::is_valid_spotify_id(id));
        if resolved_sp_id.is_none() {
            let map = build_artist_id_map(&liked_cache.read(), &queue.read());
            resolved_sp_id = map.get(&clean.to_lowercase()).cloned();
        }
        let tok_opt = token.read().clone();
        go_tab(Tab::Artist);
        artist_loading.set(true);
        is_err.set(false);
        status.set(format!("Открываю профиль артиста «{clean}»..."));
        spawn(async move {
            // Если Spotify artist_id ещё неизвестен, но пользователь вошёл — находим его через поиск Spotify
            let mut sp_id = resolved_sp_id;
            if sp_id.is_none() {
                if let Some(tok) = tok_opt {
                    if let Ok(found) = library::search_tracks(&clean, &tok).await {
                        let clean_lc = clean.to_lowercase();
                        sp_id = found
                            .iter()
                            .find(|t| {
                                artist::is_valid_spotify_id(&t.artist_id)
                                    && artist::primary_artist_name(&t.artist).to_lowercase()
                                        == clean_lc
                            })
                            .or_else(|| found.iter().find(|t| artist::is_valid_spotify_id(&t.artist_id)))
                            .map(|t| t.artist_id.clone());
                    }
                }
            }

            match artist::fetch_artist_profile(&clean, sp_id.as_deref()).await {
                Ok(prof) => {
                    artist_profile.set(Some(prof));
                    artist_loading.set(false);
                    status.set(String::new());
                }
                Err(e) => {
                    artist_loading.set(false);
                    is_err.set(true);
                    status.set(e);
                }
            }
        });
    };

    let play_from_queue = move |idx: usize| {
        let mut current_idx = current_idx;
        let mut current_track = current_track;
        let mut current_artist_summary = current_artist_summary;
        let mut current_lyrics = current_lyrics;
        let mut lyrics_loading = lyrics_loading;
        let mut play_gen = play_gen;
        let mut is_playing = is_playing;
        let mut is_err = is_err;
        let mut status = status;

        let list = queue.read().clone();
        if let Some(track) = list.get(idx).cloned() {
            let gen = play_gen.read().wrapping_add(1);
            play_gen.set(gen);
            current_idx.set(Some(idx));
            current_track.set(Some(track.clone()));
            current_lyrics.set(None);
            lyrics_loading.set(true);
            is_err.set(false);
            status.set(format!("Загружаю: {} — {}...", track.artist, track.title));

            // Подгружаем карточку «Об исполнителе» (с настоящими слушателями Spotify)
            let artist_for_card = track.artist.clone();
            let artist_id_for_card = if artist::is_valid_spotify_id(&track.artist_id) {
                Some(track.artist_id.clone())
            } else {
                build_artist_id_map(&liked_cache.read(), &queue.read())
                    .get(&artist::primary_artist_name(&track.artist).to_lowercase())
                    .cloned()
            };
            spawn(async move {
                let summary =
                    artist::fetch_artist_summary(&artist_for_card, artist_id_for_card.as_deref())
                        .await;
                if *play_gen.read() == gen {
                    current_artist_summary.set(summary);
                }
            });

            // Подгружаем текст песни (синхронизированный LRC или обычный)
            let lyr_art = track.artist.clone();
            let lyr_title = track.title.clone();
            let lyr_dur = track.duration_ms / 1000;
            spawn(async move {
                let lyr = lyrics::fetch_lyrics(&lyr_art, &lyr_title, lyr_dur).await;
                if *play_gen.read() == gen {
                    current_lyrics.set(lyr);
                    lyrics_loading.set(false);
                }
            });

            let expected_dur_sec = track.duration_ms / 1000;
            spawn(async move {
                match youtube::resolve_video_ids(&track.artist, &track.title, expected_dur_sec)
                    .await
                {
                    Ok(ids) => {
                        if *play_gen.read() != gen {
                            return;
                        }
                        if let Ok(ids_json) = serde_json::to_string(&ids) {
                            let _ = document::eval(&format!("window.__spDeck?.playNow({ids_json})"));
                            is_playing.set(true);
                            status.set(String::new());
                        }

                        // Фоновая предзагрузка следующего трека для кроссфейда и Gapless
                        let next_list = queue.read().clone();
                        if let Some(next_tr) = next_list.get(idx + 1).cloned() {
                            spawn(async move {
                                if let Ok(next_ids) = youtube::resolve_video_ids(
                                    &next_tr.artist,
                                    &next_tr.title,
                                    next_tr.duration_ms / 1000,
                                )
                                .await
                                {
                                    if *play_gen.read() != gen {
                                        return;
                                    }
                                    if let Ok(njson) = serde_json::to_string(&next_ids) {
                                        let _ = document::eval(&format!(
                                            "window.__spDeck?.preloadNext({njson})"
                                        ));
                                    }
                                }
                            });
                        }
                    }
                    Err(e) => {
                        if *play_gen.read() != gen {
                            return;
                        }
                        is_playing.set(false);
                        is_err.set(true);
                        status.set(e);
                    }
                }
            });
        }
    };

    let open_queue_view = move |title: String,
                                subtitle: String,
                                cover: String,
                                is_liked: bool,
                                pl_id: String,
                                tracks: Vec<Track>,
                                autoplay_first: bool| {
        let mut queue = queue;
        let mut queue_title = queue_title;
        let mut queue_subtitle = queue_subtitle;
        let mut queue_cover = queue_cover;
        let mut queue_is_liked = queue_is_liked;
        let mut active_playlist_id = active_playlist_id;
        let mut playlist_filter = playlist_filter;

        queue.set(tracks);
        queue_title.set(title);
        queue_subtitle.set(subtitle);
        queue_cover.set(cover);
        queue_is_liked.set(is_liked);
        active_playlist_id.set(pl_id);
        playlist_filter.set(String::new());
        go_tab(Tab::Queue);
        if autoplay_first {
            play_from_queue(0);
        }
    };

    let start_pkce_login = move |_| {
        let mut show_login_modal = show_login_modal;
        let mut is_err = is_err;
        let mut status = status;
        let mut token = token;
        let cid = client_id_input.read().clone();
        if cid.trim().len() < 16 {
            is_err.set(true);
            status.set("Вставь свой Spotify Client ID из developer.spotify.com/dashboard".into());
            return;
        }
        show_login_modal.set(false);
        is_err.set(false);
        status.set("Открываю официальный вход Spotify (OAuth 2.0 PKCE)...".into());
        spawn(async move {
            match auth::login_with_pkce(&cid, |msg| status.set(msg)).await {
                Ok(sess) => {
                    let sess = library::Session::OAuth(sess);
                    token.set(Some(sess.clone()));
                    sync_all(sess);
                }
                Err(e) => {
                    is_err.set(true);
                    status.set(e);
                }
            }
        });
    };

    let start_web_auto_login = move |_| {
        let mut show_login_modal = show_login_modal;
        let mut is_err = is_err;
        let mut status = status;
        let mut token = token;
        let mut user_name = user_name;
        show_login_modal.set(false);
        is_err.set(false);
        status.set("Ищу сессию Spotify в браузере...".into());
        spawn(async move {
            match webapi::connect_auto().await {
                Ok((sess, name)) => {
                    user_name.set(Some(name));
                    let sess = library::Session::Web(sess);
                    token.set(Some(sess.clone()));
                    sync_all(sess);
                }
                Err(e) => {
                    is_err.set(true);
                    status.set(e);
                    show_login_modal.set(true);
                }
            }
        });
    };

    let connect_spdc = move |_| {
        let mut show_login_modal = show_login_modal;
        let mut is_err = is_err;
        let mut status = status;
        let mut token = token;
        let mut user_name = user_name;
        let raw = spdc_input.read().clone();
        if raw.trim().is_empty() {
            is_err.set(true);
            status.set("Вставь значение cookie sp_dc (или нажми «Подключить автоматически»).".into());
            return;
        }
        show_login_modal.set(false);
        is_err.set(false);
        status.set("Проверяю сессию Spotify...".into());
        spawn(async move {
            match webapi::connect_with_sp_dc(&raw).await {
                Ok((sess, name)) => {
                    user_name.set(Some(name));
                    let sess = library::Session::Web(sess);
                    token.set(Some(sess.clone()));
                    sync_all(sess);
                }
                Err(e) => {
                    is_err.set(true);
                    status.set(e);
                    show_login_modal.set(true);
                }
            }
        });
    };

    let check_updates_now = move |_| {
        let mut available_update = available_update;
        let mut update_status = update_status;
        let repo = update_repo_input.read().clone();
        let auto = *auto_check_updates.read();
        let mut cfg = auth::load_config();
        cfg.update_repo = repo.trim().to_string();
        cfg.auto_check_updates = auto;
        auth::save_config(&cfg);

        update_status.set("Проверяю обновления на GitHub Releases...".into());
        spawn(async move {
            match updater::check_for_updates(&repo).await {
                Ok(Some(info)) => {
                    update_status.set(format!("Найдена новая версия v{}!", info.version));
                    available_update.set(Some(info));
                }
                Ok(None) => {
                    available_update.set(None);
                    update_status.set(format!(
                        "Установлена актуальная версия v{}.",
                        updater::CURRENT_VERSION
                    ));
                }
                Err(e) => {
                    update_status.set(e);
                }
            }
        });
    };

    let install_update_now = move |_| {
        let mut update_status = update_status;
        let mut is_downloading_update = is_downloading_update;
        if *is_downloading_update.read() {
            return;
        }
        let Some(info) = available_update.read().clone() else {
            return;
        };
        is_downloading_update.set(true);
        update_status.set(format!("Скачиваю v{}...", info.version));
        spawn(async move {
            let res = updater::download_and_install_update(&info, |done, total| {
                if let Some(t) = total.filter(|&x| x > 0) {
                    let pct = (done * 100) / t;
                    update_status.set(format!(
                        "Скачивание v{}: {pct}% ({:.1} / {:.1} МБ)...",
                        info.version,
                        done as f64 / 1_048_576.0,
                        t as f64 / 1_048_576.0
                    ));
                } else {
                    update_status.set(format!(
                        "Скачивание v{}: {:.1} МБ...",
                        info.version,
                        done as f64 / 1_048_576.0
                    ));
                }
            })
            .await;

            is_downloading_update.set(false);
            if let Err(e) = res {
                update_status.set(e);
            } else {
                update_status.set("Обновление загружено — запускаю установщик...".into());
            }
        });
    };

    let start_my_wave = move |_| {
        let mut show_login_modal = show_login_modal;
        let mut is_err = is_err;
        let mut status = status;
        let Some(tok) = token.read().clone() else {
            show_login_modal.set(true);
            return;
        };
        let pool = liked_cache.read().clone();
        is_err.set(false);
        status.set("Настраиваю «Мою волну» из Spotify...".into());
        spawn(async move {
            match library::generate_my_wave(&pool, &tok).await {
                Ok(wave) => {
                    let cov = wave.first().map(|t| t.cover_url.clone()).unwrap_or_default();
                    status.set(String::new());
                    open_queue_view(
                        "Моя волна".into(),
                        "ПЕРСОНАЛЬНЫЙ МИКС".into(),
                        cov,
                        false,
                        "wave".into(),
                        wave,
                        true,
                    );
                }
                Err(e) => {
                    is_err.set(true);
                    status.set(e);
                }
            }
        });
    };

    let on_track_ended = move |_| {
        let mut queue = queue;
        let cur = *current_idx.read();
        let len = queue.read().len();
        if let Some(idx) = cur {
            if idx + 1 < len {
                play_from_queue(idx + 1);
            } else if *autoplay_wave.read() {
                if let (Some(last), Some(tok)) = (current_track.read().clone(), token.read().clone()) {
                    spawn(async move {
                        if let Ok(more) = library::get_radio_for_track(&last, &tok).await {
                            if !more.is_empty() {
                                let next_start = queue.read().len();
                                let mut q = queue.read().clone();
                                q.extend(more);
                                queue.set(q);
                                play_from_queue(next_start);
                            }
                        }
                    });
                }
            }
        }
    };

    let toggle_play = move |_| {
        let _ = document::eval("window.__spDeck?.toggle()");
    };

    let open_liked = move || {
        let mut show_login_modal = show_login_modal;
        let cached = liked_cache.read().clone();
        if !cached.is_empty() {
            open_queue_view(
                "Любимые треки".into(),
                "ПЛЕЙЛИСТ".into(),
                String::new(),
                true,
                "liked".into(),
                cached,
                false,
            );
        } else {
            show_login_modal.set(true);
        }
    };

    let open_playlist = move |pl: Playlist, autoplay: bool| {
        let mut status = status;
        let mut is_err = is_err;
        if let Some(t) = token.read().clone() {
            let pid = pl.id.clone();
            let pname = pl.name.clone();
            let powner = pl.owner.clone();
            let pcover = pl.cover_url.clone();
            is_err.set(false);
            status.set(format!("Загружаю «{pname}»..."));
            spawn(async move {
                match library::get_all_playlist_tracks(&pid, &t, |loaded, total| {
                    status.set(format!("Загружаю «{pname}»: {loaded} / {total}..."));
                })
                .await
                {
                    Ok(res) => {
                        status.set(String::new());
                        open_queue_view(
                            pname,
                            format!("ПЛЕЙЛИСТ • {powner}"),
                            pcover,
                            false,
                            pid,
                            res,
                            autoplay,
                        );
                    }
                    Err(e) => {
                        is_err.set(true);
                        status.set(e);
                    }
                }
            });
        }
    };

    let open_album = move |alb: Album, autoplay: bool| {
        let mut status = status;
        let mut is_err = is_err;
        let aid = alb.id.clone();
        let aname = alb.name.clone();
        let aart = alb.artist.clone();
        let acov = alb.cover_url.clone();
        is_err.set(false);
        status.set(format!("Загружаю альбом «{aname}»..."));
        let tok_opt = token.read().clone();
        spawn(async move {
            let res = if aid.starts_with("dz:") {
                artist::fetch_deezer_album_tracks(&aid, &aname, &acov).await
            } else if let Some(t) = tok_opt {
                library::get_album_tracks(&aid, &aname, &acov, &t).await
            } else {
                Err("Войди в аккаунт Spotify, чтобы открыть этот альбом.".into())
            };
            match res {
                Ok(tracks) => {
                    status.set(String::new());
                    open_queue_view(
                        aname,
                        format!("АЛЬБОМ • {aart}"),
                        acov,
                        false,
                        aid,
                        tracks,
                        autoplay,
                    );
                }
                Err(e) => {
                    is_err.set(true);
                    status.set(e);
                }
            }
        });
    };

    let avatar_letter = user_name
        .read()
        .as_ref()
        .and_then(|n| n.chars().next())
        .map(|c| c.to_uppercase().to_string())
        .unwrap_or_else(|| "S".to_string());

    let lib_artists = extract_library_artists(&liked_cache.read(), &queue.read());
    let lf_q = left_search.read().trim().to_lowercase();
    let pf_q = playlist_filter.read().trim().to_lowercase();
    let queue_snapshot = queue.read().clone();
    let queue_dur_text = format_total_duration(&queue_snapshot);
    let upcoming_tracks: Vec<(usize, Track)> = {
        let cur = current_idx.read().unwrap_or(0);
        queue_snapshot
            .iter()
            .enumerate()
            .skip(cur.saturating_add(1))
            .take(15)
            .map(|(i, t)| (i, t.clone()))
            .collect()
    };

    rsx! {
        style { "{STYLE}" }
        div { class: "shell",
            // === 1. ВЕРХНЯЯ ПАНЕЛЬ SPOTIFY ===
            div { class: "topbar",
                div { class: "topbar-left",
                    svg { width: "32", height: "32", view_box: "0 0 24 24", style: "cursor:pointer;", onclick: move |_| go_tab(Tab::Home),
                        circle { cx: "12", cy: "12", r: "12", fill: "#1DB954" }
                        path {
                            d: "M17.5 10.6c-3.2-1.9-8.5-2.1-11.5-1.1-.5.1-1-.1-1.1-.6-.1-.5.1-1 .6-1.1 3.5-1.1 9.3-.9 13 1.3.4.3.6.8.3 1.3-.3.4-.9.5-1.3.2zm-.1 2.9c-.2.4-.7.5-1.1.3-2.7-1.6-6.8-2.1-10-1.1-.4.1-.9-.1-1-.5-.1-.4.1-.9.5-1 3.6-1.1 8.1-.6 11.2 1.3.4.2.5.7.4 1zm-1.2 2.8c-.2.3-.6.4-.9.2-2.3-1.4-5.2-1.7-8.6-.9-.3.1-.7-.1-.8-.5-.1-.3.1-.7.5-.8 3.7-.8 6.9-.5 9.5 1.1.3.2.4.6.3.9z",
                            fill: "#121212"
                        }
                    }
                    button {
                        class: "nav-arrow",
                        title: "Назад",
                        onclick: move |_| {
                            let mut h = nav_back.read().clone();
                            if let Some(prev) = h.pop() {
                                nav_back.set(h);
                                tab.set(prev);
                            }
                        },
                        svg { width: "16", height: "16", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "2.4",
                            path { d: "M15 18l-6-6 6-6" }
                        }
                    }
                }
                div { class: "topbar-center",
                    button { class: "home-circle", title: "Главная", onclick: move |_| go_tab(Tab::Home),
                        svg { width: "20", height: "20", view_box: "0 0 24 24", fill: "currentColor",
                            path { d: "M12 3L4 9v12h5v-7h6v7h5V9z" }
                        }
                    }
                    div { class: "top-search-wrap",
                        svg { width: "18", height: "18", view_box: "0 0 24 24", fill: "none", stroke: "#b3b3b3", stroke_width: "2",
                            circle { cx: "11", cy: "11", r: "7" }
                            path { d: "M21 21l-4.35-4.35" }
                        }
                        input {
                            class: "top-search-input",
                            placeholder: "Что хочешь включить? (трек или исполнитель)",
                            value: "{search_query}",
                            oninput: move |e| search_query.set(e.value()),
                            onkeydown: move |e| {
                                if e.key() == Key::Enter {
                                    let q = search_query.read().clone();
                                    if q.trim().is_empty() { return; }
                                    if let Some(t) = token.read().clone() {
                                        is_err.set(false);
                                        status.set("Ищу в Spotify...".into());
                                        spawn(async move {
                                            match library::search_tracks(&q, &t).await {
                                                Ok(res) => {
                                                    let cov = res.first().map(|tr| tr.cover_url.clone()).unwrap_or_default();
                                                    status.set(String::new());
                                                    open_queue_view(
                                                        format!("Поиск: {q}"),
                                                        "РЕЗУЛЬТАТЫ ПОИСКА".into(),
                                                        cov,
                                                        false,
                                                        String::new(),
                                                        res,
                                                        false,
                                                    );
                                                }
                                                Err(err) => {
                                                    is_err.set(true);
                                                    status.set(err);
                                                }
                                            }
                                        });
                                    } else {
                                        open_artist(q, None);
                                    }
                                }
                            }
                        }
                    }
                }
                div { class: "topbar-right",
                    if let Some(upd) = available_update.read().clone() {
                        button {
                            class: "avatar-btn",
                            style: "background:#2e77d0;color:#fff;",
                            title: "Доступна новая версия",
                            onclick: move |_| show_update_modal.set(true),
                            "⬆ v{upd.version}"
                        }
                    } else {
                        button {
                            class: "pill",
                            title: "Автообновление и версия лаунчера",
                            onclick: move |_| show_update_modal.set(true),
                            "v{updater::CURRENT_VERSION}"
                        }
                    }
                    if token.read().is_none() {
                        button { class: "avatar-btn", onclick: move |_| show_login_modal.set(true), "Войти" }
                    } else {
                        button {
                            class: "avatar-circle",
                            title: "Аккаунт Spotify",
                            onclick: move |_| show_login_modal.set(true),
                            "{avatar_letter}"
                        }
                    }
                }
            }

            // === 2. 3-КОЛОНОЧНЫЙ ИНТЕРФЕЙС SPOTIFY ===
            div { class: "workspace",
                // ЛЕВАЯ КОЛОНКА: МОЯ МЕДИАТЕКА
                div { class: "left-col",
                    div { class: "left-header",
                        span { "Моя медиатека" }
                        span { style: "cursor:pointer;font-size:20px;", title: "Запустить Мою волну", onclick: start_my_wave, "+" }
                    }
                    div { class: "left-pills",
                        button {
                            class: if *left_filter.read() == LeftFilter::Playlists { "pill active" } else { "pill" },
                            onclick: move |_| left_filter.set(LeftFilter::Playlists),
                            "Плейлисты"
                        }
                        button {
                            class: if *left_filter.read() == LeftFilter::Artists { "pill active" } else { "pill" },
                            onclick: move |_| left_filter.set(LeftFilter::Artists),
                            "Исполнители"
                        }
                        button { class: "pill", onclick: start_my_wave, "Волна" }
                    }
                    div { class: "left-filter-box",
                        input {
                            class: "left-filter-input",
                            placeholder: "Поиск в медиатеке...",
                            value: "{left_search}",
                            oninput: move |e| left_search.set(e.value()),
                        }
                    }
                    div { class: "left-list",
                        if *left_filter.read() == LeftFilter::Playlists {
                            div {
                                class: if active_playlist_id.read().as_str() == "liked" && *tab.read() == Tab::Queue { "row selected" } else { "row" },
                                onclick: move |_| open_liked(),
                                div { class: "liked-box",
                                    svg { width: "18", height: "18", view_box: "0 0 24 24", fill: "#fff",
                                        path { d: "M12 21.35l-1.45-1.32C5.4 15.36 2 12.28 2 8.5 2 5.42 4.42 3 7.5 3c1.74 0 3.41.81 4.5 2.09C13.09 3.81 14.76 3 16.5 3 19.58 3 22 5.42 22 8.5c0 3.78-3.4 6.86-8.55 11.54L12 21.35z" }
                                    }
                                }
                                div { class: "meta",
                                    div { class: "title", "Любимые треки" }
                                    div { class: "sub", "Плейлист • {liked_cache.read().len()} треков" }
                                }
                            }
                            for (pl, pl_click) in playlists.read().iter().filter(|p| lf_q.is_empty() || p.name.to_lowercase().contains(&lf_q)).map(|p| (p.clone(), p.clone())) {
                                div {
                                    key: "l-{pl.id}",
                                    class: if active_playlist_id.read().as_str() == pl.id.as_str() && *tab.read() == Tab::Queue { "row selected" } else { "row" },
                                    onclick: move |_| open_playlist(pl_click.clone(), false),
                                    img { class: "cover", src: "{pl.cover_url}" }
                                    div { class: "meta",
                                        div { class: "title", "{pl.name}" }
                                        div { class: "sub", "Плейлист • {pl.owner}" }
                                    }
                                }
                            }
                        } else {
                            for (aname, aname_click, sp_id_click) in lib_artists.iter().filter(|(a, _)| lf_q.is_empty() || a.to_lowercase().contains(&lf_q)).map(|(a, id)| (a.clone(), a.clone(), id.clone())) {
                                div {
                                    key: "la-{aname}",
                                    class: "row",
                                    onclick: move |_| open_artist(aname_click.clone(), sp_id_click.clone()),
                                    div { class: "cover round", style: "display:flex;align-items:center;justify-content:center;font-weight:800;color:#1DB954;background:#262626;",
                                        "{aname.chars().next().unwrap_or('A')}"
                                    }
                                    div { class: "meta",
                                        div { class: "title", "{aname}" }
                                        div { class: "sub", "Исполнитель" }
                                    }
                                }
                            }
                        }
                    }
                }

                // ЦЕНТРАЛЬНАЯ КОЛОНКА: ГЛАВНАЯ / ПЛЕЙЛИСТ / ПРОФИЛЬ АРТИСТА / МЕДИАТЕКА
                div { class: "center-col",
                    if !status.read().is_empty() {
                        div {
                            class: if *is_err.read() { "status-bar err" } else { "status-bar" },
                            "{status}"
                        }
                    }

                    if *tab.read() == Tab::Home {
                        div { class: "center-pills",
                            button { class: "pill active", "Все" }
                            button { class: "pill", onclick: start_my_wave, "Музыка и Волна" }
                            button { class: "pill", onclick: move |_| open_liked(), "Любимые" }
                        }
                        div { class: "center-scroll",
                            div { class: "center-pad",
                                // 6 быстрых плиток как в Spotify Desktop
                                div { class: "quick-grid",
                                    div { class: "quick-tile", onclick: move |_| open_liked(),
                                        div { class: "quick-tile-liked",
                                            svg { width: "22", height: "22", view_box: "0 0 24 24", fill: "#fff",
                                                path { d: "M12 21.35l-1.45-1.32C5.4 15.36 2 12.28 2 8.5 2 5.42 4.42 3 7.5 3c1.74 0 3.41.81 4.5 2.09C13.09 3.81 14.76 3 16.5 3 19.58 3 22 5.42 22 8.5c0 3.78-3.4 6.86-8.55 11.54L12 21.35z" }
                                            }
                                        }
                                        div { class: "quick-tile-name", "Любимые треки" }
                                        div { class: "quick-play",
                                            svg { width: "16", height: "16", view_box: "0 0 24 24", fill: "#000", path { d: "M8 5v14l11-7z" } }
                                        }
                                    }
                                    for (pl, pl_click) in playlists.read().iter().take(5).map(|p| (p.clone(), p.clone())) {
                                        div {
                                            key: "qt-{pl.id}",
                                            class: "quick-tile",
                                            onclick: move |_| open_playlist(pl_click.clone(), true),
                                            img { src: "{pl.cover_url}" }
                                            div { class: "quick-tile-name", "{pl.name}" }
                                            div { class: "quick-play",
                                                svg { width: "16", height: "16", view_box: "0 0 24 24", fill: "#000", path { d: "M8 5v14l11-7z" } }
                                            }
                                        }
                                    }
                                }

                                if !made_for_you.read().is_empty() {
                                    div { class: "section-head",
                                        div { class: "section-title", "Популярные радиостанции и миксы" }
                                        div { class: "show-all", onclick: start_my_wave, "Моя волна" }
                                    }
                                    div { class: "h-scroll",
                                        for (pl, pl_click) in made_for_you.read().iter().map(|p| (p.clone(), p.clone())) {
                                            div {
                                                key: "m-{pl.id}",
                                                class: "card",
                                                onclick: move |_| open_playlist(pl_click.clone(), true),
                                                img { src: "{pl.cover_url}" }
                                                div { class: "card-play",
                                                    svg { width: "18", height: "18", view_box: "0 0 24 24", fill: "#000",
                                                        path { d: "M8 5v14l11-7z" }
                                                    }
                                                }
                                                div { class: "card-name", "{pl.name}" }
                                                div { class: "card-sub", "{pl.owner}" }
                                            }
                                        }
                                    }
                                }

                                if !lib_artists.is_empty() {
                                    div { class: "section-head",
                                        div { class: "section-title", "Твои исполнители" }
                                    }
                                    div { class: "h-scroll",
                                        for (aname, aname_click, sp_id_click) in lib_artists.iter().take(12).map(|(a, id)| (a.clone(), a.clone(), id.clone())) {
                                            div {
                                                key: "ha-{aname}",
                                                class: "card artist-card",
                                                onclick: move |_| open_artist(aname_click.clone(), sp_id_click.clone()),
                                                div { style: "width:142px;height:142px;border-radius:50%;background:linear-gradient(135deg,#1DB954,#1e3264);display:flex;align-items:center;justify-content:center;font-size:48px;font-weight:900;color:#fff;",
                                                    "{aname.chars().next().unwrap_or('A')}"
                                                }
                                                div { class: "card-name", "{aname}" }
                                                div { class: "card-sub", "Исполнитель • Профиль" }
                                            }
                                        }
                                    }
                                }

                                if !new_releases.read().is_empty() {
                                    div { class: "section-head",
                                        div { class: "section-title", "Новые релизы" }
                                    }
                                    div { class: "h-scroll",
                                        for (alb, alb_click) in new_releases.read().iter().map(|a| (a.clone(), a.clone())) {
                                            div {
                                                key: "a-{alb.id}",
                                                class: "card",
                                                onclick: move |_| open_album(alb_click.clone(), true),
                                                img { src: "{alb.cover_url}" }
                                                div { class: "card-play",
                                                    svg { width: "18", height: "18", view_box: "0 0 24 24", fill: "#000",
                                                        path { d: "M8 5v14l11-7z" }
                                                    }
                                                }
                                                div { class: "card-name", "{alb.name}" }
                                                div { class: "card-sub", "{alb.artist}" }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    } else if *tab.read() == Tab::Artist {
                        div { class: "center-scroll",
                            if *artist_loading.read() {
                                div { class: "center-pad", style: "padding-top:40px;color:#b3b3b3;", "Загружаю профиль артиста..." }
                            } else {
                                {
                                    if let Some(prof) = artist_profile.read().clone() {
                                        let prof_name_follow = prof.name.clone();
                                        let prof_name_key = prof.name.to_lowercase();
                                        let is_following = followed_artists.read().contains(&prof_name_key);
                                        let top_tracks_for_play: Vec<Track> = prof.top_tracks.iter().map(|t| t.track.clone()).collect();
                                        let top_tracks_play_btn = top_tracks_for_play.clone();
                                        let top_tracks_shuf_btn = top_tracks_for_play.clone();
                                        let prof_name_play = prof.name.clone();
                                        let prof_cov_play = prof.image_url.clone();
                                        let prof_name_shuf = prof.name.clone();
                                        let prof_cov_shuf = prof.image_url.clone();
                                        let top_rows: Vec<(usize, artist::ArtistTrack, bool, Vec<Track>, String, String)> = prof
                                            .top_tracks
                                            .iter()
                                            .cloned()
                                            .enumerate()
                                            .map(|(i, item)| {
                                                let is_cur = current_track.read().as_ref().map(|t| t.title.as_str()) == Some(item.track.title.as_str());
                                                (i, item, is_cur, top_tracks_for_play.clone(), prof.name.clone(), prof.image_url.clone())
                                            })
                                            .collect();
                                        rsx! {
                                            // HERO BANNER АРТИСТА
                                            div { class: "artist-hero",
                                                if !prof.image_url.is_empty() {
                                                    img { class: "artist-hero-bg", src: "{prof.image_url}" }
                                                }
                                                div { class: "artist-hero-content",
                                                    if prof.verified {
                                                        div { class: "verified-row",
                                                            svg { width: "22", height: "22", view_box: "0 0 24 24",
                                                                circle { cx: "12", cy: "12", r: "11", fill: "#3d91f4" }
                                                                path { d: "M9.5 16.2L5.8 12.5l1.4-1.4 2.3 2.3 7.3-7.3 1.4 1.4z", fill: "#fff" }
                                                            }
                                                            span { "Подтверждённый исполнитель" }
                                                        }
                                                    }
                                                    div { class: "artist-hero-name", "{prof.name}" }
                                                    div { class: "artist-hero-stats",
                                                        if prof.albums_count > 0 {
                                                            "{artist::format_count(prof.fans_count)} {prof.listeners_label} • {prof.albums_count} релизов"
                                                        } else {
                                                            "{artist::format_count(prof.fans_count)} {prof.listeners_label}"
                                                        }
                                                    }
                                                }
                                            }

                                            // ПАНЕЛЬ ДЕЙСТВИЙ АРТИСТА
                                            div { class: "action-bar",
                                                button {
                                                    class: "big-play-btn",
                                                    title: "Слушать популярные треки",
                                                    onclick: move |_| {
                                                        if !top_tracks_play_btn.is_empty() {
                                                            open_queue_view(
                                                                prof_name_play.clone(),
                                                                "ПОПУЛЯРНЫЕ ТРЕКИ".into(),
                                                                prof_cov_play.clone(),
                                                                false,
                                                                String::new(),
                                                                top_tracks_play_btn.clone(),
                                                                true,
                                                            );
                                                        }
                                                    },
                                                    svg { width: "24", height: "24", view_box: "0 0 24 24", fill: "#000", path { d: "M8 5v14l11-7z" } }
                                                }
                                                button {
                                                    class: "pill",
                                                    onclick: move |_| {
                                                        let mut list = top_tracks_shuf_btn.clone();
                                                        if !list.is_empty() {
                                                            let mut rng = rand::thread_rng();
                                                            list.shuffle(&mut rng);
                                                            open_queue_view(
                                                                prof_name_shuf.clone(),
                                                                "МИКС ПО АРТИСТУ".into(),
                                                                prof_cov_shuf.clone(),
                                                                false,
                                                                String::new(),
                                                                list,
                                                                true,
                                                            );
                                                        }
                                                    },
                                                    "Перемешать"
                                                }
                                                button {
                                                    class: if is_following { "follow-btn on" } else { "follow-btn" },
                                                    onclick: move |_| {
                                                        let mut set = followed_artists.read().clone();
                                                        let k = prof_name_follow.to_lowercase();
                                                        if !set.remove(&k) {
                                                            set.insert(k);
                                                        }
                                                        followed_artists.set(set);
                                                    },
                                                    if is_following { "Вы подписаны" } else { "Подписаться" }
                                                }
                                            }

                                            // ПОПУЛЯРНЫЕ ТРЕКИ С КОЛ-ВОМ ПРОСЛУШИВАНИЙ
                                            div { class: "center-pad",
                                                div { class: "section-head", style: "margin-top:6px;",
                                                    div { class: "section-title", "Популярные треки" }
                                                }
                                            }
                                            div { class: "track-table-head",
                                                div { style: "text-align:center;", "#" }
                                                div { "Название" }
                                                div { style: "text-align:right;", "Прослушивания" }
                                                div { style: "text-align:right;", "⏱" }
                                            }
                                            for (i, item, is_cur, all_top, pname_row, pcov_row) in top_rows {
                                                div {
                                                    key: "at-{item.track.id}-{i}",
                                                    class: if is_cur { "track-row playing" } else { "track-row" },
                                                    onclick: move |_| {
                                                        let mut q = queue;
                                                        let mut qt = queue_title;
                                                        let mut qs = queue_subtitle;
                                                        let mut qc = queue_cover;
                                                        q.set(all_top.clone());
                                                        qt.set(pname_row.clone());
                                                        qs.set("ПОПУЛЯРНЫЕ ТРЕКИ".into());
                                                        qc.set(pcov_row.clone());
                                                        play_from_queue(i);
                                                    },
                                                    div { class: "track-num", if is_cur { "▶" } else { "{i + 1}" } }
                                                    div { class: "track-main",
                                                        img { class: "cover", src: "{item.track.cover_url}" }
                                                        div { class: "meta",
                                                            div { class: if is_cur { "title active" } else { "title" }, "{item.track.title}" }
                                                            div { class: "sub", "{item.track.artist}" }
                                                        }
                                                    }
                                                    div { class: "track-plays", "{artist::format_count(item.play_count)}" }
                                                    div { class: "dur", "{item.track.duration_str()}" }
                                                }
                                            }

                                            // ДИСКОГРАФИЯ
                                            if !prof.discography.is_empty() {
                                                div { class: "center-pad",
                                                    div { class: "section-head",
                                                        div { class: "section-title", "Дискография" }
                                                    }
                                                    div { class: "h-scroll",
                                                        for (da, da_click) in prof.discography.iter().map(|d| (d.clone(), d.album.clone())) {
                                                            div {
                                                                key: "da-{da.album.id}",
                                                                class: "card",
                                                                onclick: move |_| open_album(da_click.clone(), true),
                                                                img { src: "{da.album.cover_url}" }
                                                                div { class: "card-play",
                                                                    svg { width: "18", height: "18", view_box: "0 0 24 24", fill: "#000", path { d: "M8 5v14l11-7z" } }
                                                                }
                                                                div { class: "card-name", "{da.album.name}" }
                                                                div { class: "card-sub", "{da.release_year} • {da.record_type}" }
                                                            }
                                                        }
                                                    }
                                                }
                                            }

                                            // ПОКЛОННИКАМ ТАКЖЕ НРАВИТСЯ
                                            if !prof.related.is_empty() {
                                                div { class: "center-pad",
                                                    div { class: "section-head",
                                                        div { class: "section-title", "Поклонникам также нравится" }
                                                    }
                                                    div { class: "h-scroll",
                                                        for (rel, rel_name) in prof.related.iter().map(|r| (r.clone(), r.name.clone())) {
                                                            div {
                                                                key: "rel-{rel.name}",
                                                                class: "card artist-card",
                                                                onclick: move |_| open_artist(rel_name.clone(), None),
                                                                img { src: "{rel.image_url}" }
                                                                div { class: "card-name", "{rel.name}" }
                                                                div { class: "card-sub", "Исполнитель" }
                                                            }
                                                        }
                                                    }
                                                }
                                            }

                                            // БИОГРАФИЯ АРТИСТА (ОБ ИСПОЛНИТЕЛЕ)
                                            if !prof.bio.is_empty() {
                                                div { class: "center-pad",
                                                    div { class: "section-head",
                                                        div { class: "section-title", "Об исполнителе" }
                                                    }
                                                    div { class: "artist-bio-card", "{prof.bio}" }
                                                }
                                            }
                                        }
                                    } else {
                                        rsx! {}
                                    }
                                }
                            }
                        }
                    } else if *tab.read() == Tab::Lyrics {
                        div { class: "center-scroll",
                            div { class: "lyrics-stage",
                                {
                                    if let Some(tr) = current_track.read().clone() {
                                        let tr_art_click = tr.artist.clone();
                                        let tr_art_id = Some(tr.artist_id.clone());
                                        let lyr_opt = current_lyrics.read().clone();
                                        let is_loading = *lyrics_loading.read();
                                        rsx! {
                                            div { class: "lyrics-header",
                                                if !tr.cover_url.is_empty() {
                                                    img { src: "{tr.cover_url}" }
                                                }
                                                div {
                                                    div { style: "font-size:24px;font-weight:900;", "{tr.title}" }
                                                    div {
                                                        class: "right-track-artist",
                                                        onclick: move |_| open_artist(tr_art_click.clone(), tr_art_id.clone()),
                                                        "{tr.artist}"
                                                    }
                                                    div {
                                                        if let Some(ref l) = lyr_opt {
                                                            if !l.synced.is_empty() {
                                                                span { class: "lyrics-badge", "Синхронизированный текст • Клик по строке перематывает" }
                                                            } else if l.instrumental {
                                                                span { class: "lyrics-badge", "Инструментальный трек" }
                                                            } else {
                                                                span { class: "lyrics-badge", "Текст песни • {l.source}" }
                                                            }
                                                        }
                                                    }
                                                }
                                            }

                                            if is_loading {
                                                div { style: "color:rgba(255,255,255,0.75);font-size:16px;font-weight:600;", "Ищу текст песни..." }
                                            } else if let Some(lyr) = lyr_opt {
                                                if lyr.instrumental {
                                                    div { style: "color:rgba(255,255,255,0.85);font-size:20px;font-weight:700;", "♪ Это инструментальная композиция без вокала." }
                                                } else if !lyr.synced.is_empty() {
                                                    div { class: "lyrics-body",
                                                        for (idx_l, (ts, text)) in lyr.synced.into_iter().enumerate() {
                                                            div {
                                                                key: "lyr-{idx_l}",
                                                                class: "lyric-line",
                                                                "data-ts": "{ts:.2}",
                                                                onclick: move |_| {
                                                                    let _ = document::eval(&format!("window.__spDeck?.seekToSec({ts:.2})"));
                                                                },
                                                                "{text}"
                                                            }
                                                        }
                                                    }
                                                } else {
                                                    div { class: "lyric-plain", "{lyr.plain}" }
                                                }
                                            } else {
                                                div { style: "color:rgba(255,255,255,0.7);font-size:17px;line-height:1.5;max-width:540px;",
                                                    "Текст для этого трека пока не найден в базе LRCLIB."
                                                }
                                            }
                                        }
                                    } else {
                                        rsx! {
                                            div { style: "color:rgba(255,255,255,0.75);font-size:18px;font-weight:700;padding-top:24px;",
                                                "Включи любой трек, чтобы увидеть текст песни."
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    } else if *tab.read() == Tab::Library {
                        div { class: "center-scroll",
                            div { class: "center-pad",
                                div { class: "section-title", style: "margin:14px 0 12px;", "Моя медиатека" }
                                div { class: "row", onclick: move |_| open_liked(),
                                    div { class: "liked-box", "♥" }
                                    div { class: "meta",
                                        div { class: "title", "Любимые треки" }
                                        div { class: "sub", "{liked_cache.read().len()} треков" }
                                    }
                                }
                                for (pl, pl_click) in playlists.read().iter().map(|p| (p.clone(), p.clone())) {
                                    div {
                                        key: "mob-{pl.id}",
                                        class: "row",
                                        onclick: move |_| open_playlist(pl_click.clone(), false),
                                        img { class: "cover", src: "{pl.cover_url}" }
                                        div { class: "meta",
                                            div { class: "title", "{pl.name}" }
                                            div { class: "sub", "Плейлист • {pl.tracks_total}" }
                                        }
                                    }
                                }
                            }
                        }
                    } else {
                        // ПЛЕЙЛИСТ / АЛЬБОМ / ПОИСК С ШАПКОЙ SPOTIFY И ТАБЛИЦЕЙ ТРЕКОВ
                        div { class: "center-scroll",
                            div { class: "pl-hero",
                                if *queue_is_liked.read() {
                                    div { class: "pl-hero-liked",
                                        svg { width: "68", height: "68", view_box: "0 0 24 24", fill: "#fff",
                                            path { d: "M12 21.35l-1.45-1.32C5.4 15.36 2 12.28 2 8.5 2 5.42 4.42 3 7.5 3c1.74 0 3.41.81 4.5 2.09C13.09 3.81 14.76 3 16.5 3 19.58 3 22 5.42 22 8.5c0 3.78-3.4 6.86-8.55 11.54L12 21.35z" }
                                        }
                                    }
                                } else if !queue_cover.read().is_empty() {
                                    img { class: "pl-hero-cover", src: "{queue_cover}" }
                                }
                                div { class: "pl-hero-meta",
                                    div { class: "pl-hero-type", "{queue_subtitle}" }
                                    div { class: "pl-hero-title", "{queue_title}" }
                                    div { class: "pl-hero-sub", "{queue_snapshot.len()} треков • {queue_dur_text}" }
                                }
                            }

                            div { class: "action-bar",
                                button {
                                    class: "big-play-btn",
                                    title: "Воспроизвести с начала",
                                    onclick: move |_| if !queue.read().is_empty() { play_from_queue(0); },
                                    svg { width: "24", height: "24", view_box: "0 0 24 24", fill: "#000", path { d: "M8 5v14l11-7z" } }
                                }
                                button {
                                    class: "pill",
                                    onclick: move |_| {
                                        let mut q_sig = queue;
                                        let mut list = q_sig.read().clone();
                                        if !list.is_empty() {
                                            let mut rng = rand::thread_rng();
                                            list.shuffle(&mut rng);
                                            q_sig.set(list);
                                            play_from_queue(0);
                                        }
                                    },
                                    "Перемешать"
                                }
                                input {
                                    class: "pl-filter-input",
                                    placeholder: "Фильтр по треку или артисту...",
                                    value: "{playlist_filter}",
                                    oninput: move |e| playlist_filter.set(e.value()),
                                }
                            }

                            div { class: "track-table-head",
                                div { style: "text-align:center;", "#" }
                                div { "Название" }
                                div { "Альбом" }
                                div { style: "text-align:right;", "⏱" }
                            }

                            for (i, tr, is_cur, tr_artist_click, tr_artist_id_click) in queue_snapshot.iter().cloned().enumerate().filter(|(_, t)| pf_q.is_empty() || t.title.to_lowercase().contains(&pf_q) || t.artist.to_lowercase().contains(&pf_q)).map(|(i, t)| {
                                let cur = current_track.read().as_ref().map(|c| c.id.as_str()) == Some(t.id.as_str());
                                let ac = t.artist.clone();
                                let aid = t.artist_id.clone();
                                (i, t, cur, ac, aid)
                            }) {
                                div {
                                    key: "q-{tr.id}-{i}",
                                    class: if is_cur { "track-row playing" } else { "track-row" },
                                    onclick: move |_| play_from_queue(i),
                                    div { class: "track-num", if is_cur { "▶" } else { "{i + 1}" } }
                                    div { class: "track-main",
                                        img { class: "cover", src: "{tr.cover_url}" }
                                        div { class: "meta",
                                            div { class: if is_cur { "title active" } else { "title" }, "{tr.title}" }
                                            div { class: "sub",
                                                span {
                                                    class: "artist-link",
                                                    onclick: move |ev| {
                                                        ev.stop_propagation();
                                                        open_artist(tr_artist_click.clone(), Some(tr_artist_id_click.clone()));
                                                    },
                                                    "{tr.artist}"
                                                }
                                            }
                                        }
                                    }
                                    div { class: "track-album", "{tr.album_name}" }
                                    div { class: "dur", "{tr.duration_str()}" }
                                }
                            }
                        }
                    }
                }

                // ПРАВАЯ КОЛОНКА: СЕЙЧАС ИГРАЕТ / ОЧЕРЕДЬ (КАК В SPOTIFY DESKTOP)
                div { class: "right-col",
                    div { class: "right-top",
                        div { class: "right-heading",
                            if *right_view.read() == RightView::NowPlaying { "{queue_title}" } else { "Очередь воспроизведения" }
                        }
                        button {
                            class: "pill",
                            style: "font-size:11px;padding:4px 10px;",
                            onclick: move |_| {
                                let next = if *right_view.read() == RightView::NowPlaying {
                                    RightView::UpNext
                                } else {
                                    RightView::NowPlaying
                                };
                                right_view.set(next);
                            },
                            if *right_view.read() == RightView::NowPlaying { "Очередь" } else { "Сейчас" }
                        }
                    }

                    if *right_view.read() == RightView::UpNext {
                        if let Some(tr) = current_track.read().clone() {
                            div { style: "font-size:12px;font-weight:700;color:#b3b3b3;", "Сейчас играет" }
                            div { class: "row selected",
                                img { class: "cover", src: "{tr.cover_url}" }
                                div { class: "meta",
                                    div { class: "title active", "{tr.title}" }
                                    div { class: "sub", "{tr.artist}" }
                                }
                            }
                        }
                        div { style: "font-size:12px;font-weight:700;color:#b3b3b3;margin-top:6px;", "Далее в очереди" }
                        for (idx_next, tr_next) in upcoming_tracks.iter().cloned() {
                            div {
                                key: "up-{tr_next.id}-{idx_next}",
                                class: "row",
                                onclick: move |_| play_from_queue(idx_next),
                                img { class: "cover", src: "{tr_next.cover_url}" }
                                div { class: "meta",
                                    div { class: "title", "{tr_next.title}" }
                                    div { class: "sub", "{tr_next.artist}" }
                                }
                            }
                        }
                    } else {
                        {
                            if let Some(tr) = current_track.read().clone() {
                                let art_for_click = tr.artist.clone();
                                let art_id_for_click = Some(tr.artist_id.clone());
                                let art_for_card_click = tr.artist.clone();
                                let art_id_for_card = Some(tr.artist_id.clone());
                                let lyr_preview = current_lyrics.read().as_ref().map(|l| {
                                    if l.instrumental {
                                        "♪ Инструментальный трек".to_string()
                                    } else if !l.synced.is_empty() {
                                        l.synced
                                            .iter()
                                            .take(4)
                                            .map(|(_, line)| line.as_str())
                                            .collect::<Vec<_>>()
                                            .join("\n")
                                    } else {
                                        l.plain.lines().take(4).collect::<Vec<_>>().join("\n")
                                    }
                                });
                                rsx! {
                                    img { class: "right-cover", src: "{tr.cover_url}" }
                                    div {
                                        div { class: "right-track-title", "{tr.title}" }
                                        div {
                                            class: "right-track-artist",
                                            onclick: move |_| open_artist(art_for_click.clone(), art_id_for_click.clone()),
                                            "{tr.artist}"
                                        }
                                    }

                                    // Карточка «Текст песни» в правой колонке
                                    div {
                                        class: "lyrics-card-mini",
                                        onclick: move |_| go_tab(Tab::Lyrics),
                                        div { style: "display:flex;justify-content:space-between;align-items:center;",
                                            span { style: "font-size:13px;font-weight:800;", "Текст песни" }
                                            span { style: "font-size:11px;font-weight:700;color:rgba(255,255,255,0.85);", "Открыть →" }
                                        }
                                        if *lyrics_loading.read() {
                                            div { class: "lyrics-card-mini-text", style: "opacity:0.7;", "Загружаю текст..." }
                                        } else if let Some(prev) = lyr_preview {
                                            div { class: "lyrics-card-mini-text", "{prev}" }
                                        } else {
                                            div { class: "lyrics-card-mini-text", style: "opacity:0.65;", "Текст не найден — нажми, чтобы проверить" }
                                        }
                                    }

                                    if let Some(summary) = current_artist_summary.read().clone() {
                                        div {
                                            class: "about-artist-card",
                                            onclick: move |_| open_artist(art_for_card_click.clone(), art_id_for_card.clone()),
                                            div { class: "about-artist-banner",
                                                if !summary.image_url.is_empty() {
                                                    img { src: "{summary.image_url}" }
                                                }
                                                div { class: "about-artist-tag", "Об исполнителе" }
                                            }
                                            div { class: "about-artist-body",
                                                div { class: "about-artist-name", "{summary.name}" }
                                                div { class: "about-artist-stat",
                                                    "{artist::format_count(summary.fans_count)} {summary.listeners_label}"
                                                }
                                                if !summary.bio.is_empty() {
                                                    div { style: "font-size:12px;color:#b3b3b3;line-height:1.4;display:-webkit-box;-webkit-line-clamp:3;-webkit-box-orient:vertical;overflow:hidden;",
                                                        "{summary.bio}"
                                                    }
                                                }
                                                div { style: "font-size:12px;color:#1DB954;font-weight:700;margin-top:4px;", "Открыть профиль артиста →" }
                                            }
                                        }
                                    }

                                    if let Some((next_idx, next_tr)) = upcoming_tracks.first().cloned() {
                                        div { class: "upnext-card",
                                            div { class: "upnext-head",
                                                span { "Далее в очереди" }
                                                span { style: "color:#b3b3b3;font-size:12px;cursor:pointer;", onclick: move |_| right_view.set(RightView::UpNext), "Открыть" }
                                            }
                                            div { class: "row", style: "padding:4px 0;", onclick: move |_| play_from_queue(next_idx),
                                                img { class: "cover", src: "{next_tr.cover_url}" }
                                                div { class: "meta",
                                                    div { class: "title", "{next_tr.title}" }
                                                    div { class: "sub", "{next_tr.artist}" }
                                                }
                                            }
                                        }
                                    }
                                }
                            } else {
                                rsx! {
                                    div { style: "color:#a7a7a7;font-size:13px;margin-top:20px;line-height:1.5;", "Выбери любой трек, открой профиль артиста или нажми «Моя волна»." }
                                }
                            }
                        }
                    }
                }
            }

            // === 3. НИЖНЯЯ ПАНЕЛЬ ПЛЕЕРА ===
            div { class: "player-bar",
                div { class: "pb-left",
                    {
                        if let Some(tr) = current_track.read().clone() {
                            let pb_art_click = tr.artist.clone();
                            let pb_art_id = Some(tr.artist_id.clone());
                            rsx! {
                                img { class: "cover", style: "width:56px;height:56px;", src: "{tr.cover_url}" }
                                div { class: "meta",
                                    div { class: "title", "{tr.title}" }
                                    div {
                                        class: "sub artist-link",
                                        onclick: move |_| open_artist(pb_art_click.clone(), pb_art_id.clone()),
                                        "{tr.artist}"
                                    }
                                }
                            }
                        } else {
                            rsx! {}
                        }
                    }
                }
                div { class: "pb-center",
                    div { class: "pb-btns",
                        button {
                            class: "ctrl-btn",
                            title: "Перемешать очередь",
                            onclick: move |_| {
                                let mut q_sig = queue;
                                let mut list = q_sig.read().clone();
                                if list.len() > 1 {
                                    let mut rng = rand::thread_rng();
                                    list.shuffle(&mut rng);
                                    q_sig.set(list);
                                    play_from_queue(0);
                                }
                            },
                            svg { width: "17", height: "17", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "2",
                                path { d: "M16 3h5v5M4 20L21 3M21 16v5h-5M15 15l6 6M4 4l5 5" }
                            }
                        }
                        button {
                            class: "ctrl-btn",
                            title: "Предыдущий трек",
                            onclick: move |_| if let Some(idx) = *current_idx.read() { if idx > 0 { play_from_queue(idx - 1); } },
                            svg { width: "20", height: "20", view_box: "0 0 24 24", fill: "currentColor",
                                path { d: "M6 6h2v12H6zm3.5 6l8.5 6V6z" }
                            }
                        }
                        button { class: "pb-play", onclick: toggle_play,
                            if *is_playing.read() {
                                svg { width: "16", height: "16", view_box: "0 0 24 24", fill: "#000",
                                    path { d: "M6 19h4V5H6v14zm8-14v14h4V5h-4z" }
                                }
                            } else {
                                svg { width: "16", height: "16", view_box: "0 0 24 24", fill: "#000",
                                    path { d: "M8 5v14l11-7z" }
                                }
                            }
                        }
                        button {
                            class: "ctrl-btn",
                            title: "Следующий трек",
                            onclick: move |_| if let Some(idx) = *current_idx.read() {
                                if idx + 1 < queue.read().len() { play_from_queue(idx + 1); } else { on_track_ended(()); }
                            },
                            svg { width: "20", height: "20", view_box: "0 0 24 24", fill: "currentColor",
                                path { d: "M6 18l8.5-6L6 6v12zM16 6v12h2V6h-2z" }
                            }
                        }
                        button {
                            class: if *autoplay_wave.read() { "ctrl-btn on" } else { "ctrl-btn" },
                            title: "Бесконечная волна",
                            onclick: move |_| {
                                let cur = *autoplay_wave.read();
                                autoplay_wave.set(!cur);
                            },
                            svg { width: "18", height: "18", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "2",
                                path { d: "M18.178 8c5.096 0 5.096 8 0 8-5.095 0-7.133-8-12.739-8-4.585 0-4.585 8 0 8 5.606 0 7.644-8 12.74-8z" }
                            }
                        }
                    }
                    div { class: "pb-scrub-row",
                        span { id: "pb-cur", "0:00" }
                        input {
                            id: "pb-scrub",
                            class: "pb-scrub",
                            r#type: "range",
                            min: "0",
                            max: "100",
                            value: "0",
                            oninput: move |e| {
                                let val = e.value();
                                let js = format!("window.__spDeck?.seek({val})");
                                let _ = document::eval(&js);
                            }
                        }
                        span { id: "pb-dur", { current_track.read().as_ref().map(|t| t.duration_str()).unwrap_or_else(|| "0:00".into()) } }
                    }
                }
                div { class: "pb-right",
                    button {
                        class: if *tab.read() == Tab::Lyrics { "ctrl-btn on" } else { "ctrl-btn" },
                        title: "Текст песни",
                        onclick: move |_| {
                            if *tab.read() == Tab::Lyrics {
                                let mut h = nav_back.read().clone();
                                let prev = h.pop().unwrap_or(Tab::Queue);
                                nav_back.set(h);
                                tab.set(prev);
                            } else {
                                go_tab(Tab::Lyrics);
                            }
                        },
                        svg { width: "18", height: "18", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "2",
                            path { d: "M12 2a3 3 0 0 0-3 3v7a3 3 0 0 0 6 0V5a3 3 0 0 0-3-3z" }
                            path { d: "M19 10v2a7 7 0 0 1-14 0v-2M12 19v3M8 22h8" }
                        }
                    }
                    button {
                        class: "pill",
                        style: "font-size:11px;padding:4px 10px;",
                        title: "Плавный переход (Crossfade) между треками",
                        onclick: move |_| {
                            let next_cf = match *crossfade_secs.read() {
                                0 => 3,
                                3 => 5,
                                5 => 8,
                                8 => 12,
                                _ => 0,
                            };
                            crossfade_secs.set(next_cf);
                            let _ = document::eval(&format!("window.__spDeck?.setCrossfade({next_cf})"));
                        },
                        "Переход: {crossfade_secs}с"
                    }
                    button {
                        class: if *right_view.read() == RightView::UpNext { "ctrl-btn on" } else { "ctrl-btn" },
                        title: "Очередь воспроизведения",
                        onclick: move |_| {
                            let next = if *right_view.read() == RightView::NowPlaying {
                                RightView::UpNext
                            } else {
                                RightView::NowPlaying
                            };
                            right_view.set(next);
                        },
                        svg { width: "18", height: "18", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "2",
                            path { d: "M4 6h16M4 12h16M4 18h10" }
                        }
                    }
                    button {
                        class: "ctrl-btn",
                        title: "Выключить / включить звук",
                        onclick: move |_| {
                            let m = !*is_muted.read();
                            is_muted.set(m);
                            let v = if m { 0.0 } else { (*volume_pct.read() as f64) / 100.0 };
                            let _ = document::eval(&format!("window.__spDeck?.setVolume({v})"));
                        },
                        svg { width: "18", height: "18", view_box: "0 0 24 24", fill: "currentColor",
                            if *is_muted.read() || *volume_pct.read() == 0 {
                                path { d: "M16.5 12A4.5 4.5 0 0 0 14 7.97v2.21l2.45 2.45c.03-.2.05-.41.05-.63zm2.5 0c0 .94-.2 1.82-.54 2.64l1.51 1.51A8.796 8.796 0 0 0 21 12c0-4.28-2.99-7.86-7-8.77v2.06c2.89.86 5 3.54 5 6.71zM4.27 3L3 4.27 7.73 9H3v6h4l5 5v-6.73l4.25 4.25c-.67.52-1.42.93-2.25 1.18v2.06a8.99 8.99 0 0 0 3.69-1.81L19.73 21 21 19.73l-9-9L4.27 3zM12 4L9.91 6.09 12 8.18V4z" }
                            } else {
                                path { d: "M3 9v6h4l5 5V4L7 9H3zm13.5 3A4.5 4.5 0 0 0 14 7.97v8.05c1.48-.73 2.5-2.25 2.5-4.02z" }
                            }
                        }
                    }
                    input {
                        class: "vol-slider",
                        r#type: "range",
                        min: "0",
                        max: "100",
                        value: "{volume_pct}",
                        oninput: move |e| {
                            if let Ok(v) = e.value().parse::<u32>() {
                                volume_pct.set(v);
                                is_muted.set(v == 0);
                                let _ = document::eval(&format!("window.__spDeck?.setVolume(({v})/100)"));
                            }
                        }
                    }
                }
            }

            // Мобильная нижняя навигация
            div { class: "mobile-nav",
                div { class: if *tab.read() == Tab::Home { "nav-item active" } else { "nav-item" }, onclick: move |_| go_tab(Tab::Home), "Главная" }
                div { class: if *tab.read() == Tab::Library { "nav-item active" } else { "nav-item" }, onclick: move |_| go_tab(Tab::Library), "Медиатека" }
                div { class: if *tab.read() == Tab::Queue { "nav-item active" } else { "nav-item" }, onclick: move |_| go_tab(Tab::Queue), "Очередь" }
                div { class: if *tab.read() == Tab::Lyrics { "nav-item active" } else { "nav-item" }, onclick: move |_| go_tab(Tab::Lyrics), "Текст" }
            }

            // Скрытый официальный двухдековый YouTube IFrame плеер (>=200x200px, чтобы YouTube не дросселировал буфер!)
            if !yt_player_url.read().is_empty() {
                iframe {
                    id: "sp-yt-frame",
                    src: "{yt_player_url}",
                    allow: "autoplay; encrypted-media",
                    style: "position:fixed;left:-238px;bottom:0;width:240px;height:240px;opacity:0.001;pointer-events:none;border:0;z-index:-1;",
                }
            }

            // Скрытые триггеры синхронизации UI с двухдековым движком
            button {
                id: "sp-state-playing",
                style: "display:none;",
                onclick: move |_| {
                    let mut p = is_playing;
                    p.set(true);
                }
            }
            button {
                id: "sp-state-paused",
                style: "display:none;",
                onclick: move |_| {
                    let mut p = is_playing;
                    p.set(false);
                }
            }
            button {
                id: "sp-crossfade-advance",
                style: "display:none;",
                onclick: move |_| {
                    let mut current_idx = current_idx;
                    let mut current_track = current_track;
                    let mut current_artist_summary = current_artist_summary;
                    let mut current_lyrics = current_lyrics;
                    let mut lyrics_loading = lyrics_loading;
                    let mut queue = queue;
                    let cur_opt = *current_idx.read();
                    if let Some(idx) = cur_opt {
                        let gen = *play_gen.read();
                        let list = queue.read().clone();
                        if let Some(next_tr) = list.get(idx + 1).cloned() {
                            current_idx.set(Some(idx + 1));
                            current_track.set(Some(next_tr.clone()));
                            current_lyrics.set(None);
                            lyrics_loading.set(true);

                            let next_art = next_tr.artist.clone();
                            let next_art_id = if artist::is_valid_spotify_id(&next_tr.artist_id) {
                                Some(next_tr.artist_id.clone())
                            } else {
                                build_artist_id_map(&liked_cache.read(), &queue.read())
                                    .get(&artist::primary_artist_name(&next_tr.artist).to_lowercase())
                                    .cloned()
                            };
                            spawn(async move {
                                let sum =
                                    artist::fetch_artist_summary(&next_art, next_art_id.as_deref())
                                        .await;
                                if *play_gen.read() == gen {
                                    current_artist_summary.set(sum);
                                }
                            });

                            let lyr_art = next_tr.artist.clone();
                            let lyr_title = next_tr.title.clone();
                            let lyr_dur = next_tr.duration_ms / 1000;
                            spawn(async move {
                                let lyr = lyrics::fetch_lyrics(&lyr_art, &lyr_title, lyr_dur).await;
                                if *play_gen.read() == gen {
                                    current_lyrics.set(lyr);
                                    lyrics_loading.set(false);
                                }
                            });

                            if let Some(after_tr) = list.get(idx + 2).cloned() {
                                spawn(async move {
                                    if let Ok(ids) = youtube::resolve_video_ids(
                                        &after_tr.artist,
                                        &after_tr.title,
                                        after_tr.duration_ms / 1000,
                                    )
                                    .await
                                    {
                                        if *play_gen.read() != gen {
                                            return;
                                        }
                                        if let Ok(j) = serde_json::to_string(&ids) {
                                            let _ = document::eval(&format!("window.__spDeck?.preloadNext({j})"));
                                        }
                                    }
                                });
                            } else if *autoplay_wave.read() {
                                if let Some(tok) = token.read().clone() {
                                    spawn(async move {
                                        if let Ok(more) = library::get_radio_for_track(&next_tr, &tok).await {
                                            if *play_gen.read() != gen || more.is_empty() {
                                                return;
                                            }
                                            let first_more = more[0].clone();
                                            let mut q = queue.read().clone();
                                            q.extend(more);
                                            queue.set(q);
                                            if let Ok(ids) = youtube::resolve_video_ids(
                                                &first_more.artist,
                                                &first_more.title,
                                                first_more.duration_ms / 1000,
                                            )
                                            .await
                                            {
                                                if *play_gen.read() != gen {
                                                    return;
                                                }
                                                if let Ok(j) = serde_json::to_string(&ids) {
                                                    let _ = document::eval(&format!("window.__spDeck?.preloadNext({j})"));
                                                }
                                            }
                                        }
                                    });
                                }
                            }
                        }
                    }
                }
            }
            button {
                id: "sp-audio-error",
                style: "display:none;",
                onclick: move |_| {
                    let mut is_playing = is_playing;
                    let mut is_err = is_err;
                    let mut status = status;
                    is_playing.set(false);
                    is_err.set(true);
                    status.set("Ошибка воспроизведения видео на YouTube — попробуй следующий трек или проверь VPN.".into());
                }
            }
            button {
                id: "sp-ended-trigger",
                style: "display:none;",
                onclick: move |_| on_track_ended(()),
            }

            if *show_login_modal.read() {
                div { class: "modal-bg",
                    div { class: "modal",
                        h3 { "Вход в Spotify" }
                        p { "Медиатека (плейлисты, любимые треки, поиск) загружается из твоего аккаунта Spotify." }
                        button {
                            class: "avatar-btn",
                            style: "padding:12px 18px;font-size:14px;",
                            onclick: start_web_auto_login,
                            "Подключить автоматически"
                        }
                        p { "Или вставь cookie sp_dc вручную:" }
                        input {
                            class: "modal-input",
                            placeholder: "Вставь sp_dc сюда",
                            value: "{spdc_input}",
                            oninput: move |e| spdc_input.set(e.value()),
                        }
                        button {
                            class: "pill",
                            onclick: connect_spdc,
                            "Подключить по sp_dc"
                        }
                        p { style: "font-size:12px;color:#a7a7a7;margin-top:8px;", "Официальный OAuth 2.0 PKCE (свой Client ID из Developer Dashboard):" }
                        input {
                            class: "modal-input",
                            placeholder: "Spotify Client ID (32 символа, опционально)",
                            value: "{client_id_input}",
                            oninput: move |e| client_id_input.set(e.value()),
                        }
                        button {
                            class: "pill",
                            onclick: start_pkce_login,
                            "Войти через OAuth PKCE"
                        }
                        div { class: "modal-actions",
                            button { class: "pill", onclick: move |_| auth::open_developer_dashboard(), "Developer Dashboard" }
                            button { class: "pill", onclick: move |_| { auth::clear_session(); webapi::clear_web_session(); token.set(None); user_name.set(None); show_login_modal.set(false); }, "Выйти" }
                            button { class: "pill", onclick: move |_| show_login_modal.set(false), "Закрыть" }
                        }
                    }
                }
            }

            if *show_update_modal.read() {
                div { class: "modal-bg",
                    div { class: "modal",
                        h3 { "Автообновление лаунчера (v{updater::CURRENT_VERSION})" }
                        p { "Укажи свой GitHub-репозиторий (owner/repo), куда GitHub Actions публикует релизы Spotify-PC-Setup.exe и Spotify-Android16-Signed.apk." }
                        input {
                            class: "modal-input",
                            placeholder: "owner/repo (например: myuser/spotirust)",
                            value: "{update_repo_input}",
                            oninput: move |e| update_repo_input.set(e.value()),
                        }
                        label { style: "display:flex;align-items:center;gap:8px;font-size:13px;color:#d0d0d0;cursor:pointer;",
                            input {
                                r#type: "checkbox",
                                checked: *auto_check_updates.read(),
                                onchange: move |e| {
                                    let val = e.checked();
                                    auto_check_updates.set(val);
                                    let mut cfg = auth::load_config();
                                    cfg.auto_check_updates = val;
                                    cfg.update_repo = update_repo_input.read().trim().to_string();
                                    auth::save_config(&cfg);
                                }
                            }
                            "Проверять обновления автоматически при запуске"
                        }
                        if !update_status.read().is_empty() {
                            div { class: "status-bar", style: "margin:0;", "{update_status}" }
                        }
                        if let Some(upd) = available_update.read().clone() {
                            if !upd.release_notes.trim().is_empty() {
                                p { style: "max-height:110px;overflow-y:auto;background:#121212;padding:10px;border-radius:6px;white-space:pre-wrap;", "{upd.release_notes}" }
                            }
                            button {
                                class: "avatar-btn",
                                style: "padding:12px 18px;font-size:14px;",
                                disabled: *is_downloading_update.read(),
                                onclick: install_update_now,
                                if *is_downloading_update.read() {
                                    "Загрузка обновления..."
                                } else {
                                    "⬇ Скачать и установить v{upd.version}"
                                }
                            }
                        }
                        div { class: "modal-actions",
                            button { class: "pill", onclick: check_updates_now, "Сохранить и проверить" }
                            button { class: "pill", onclick: move |_| show_update_modal.set(false), "Закрыть" }
                        }
                    }
                }
            }
        }
    }
}
