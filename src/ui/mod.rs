pub mod album;
pub mod artist;
pub mod cinema;
pub mod home;
pub mod icons;
pub mod lyrics;
pub mod mobile_player;
pub mod player_bar;
pub mod playlist;
pub mod right_panel;
pub mod search;
pub mod settings;
pub mod sidebar;
pub mod stats;
pub mod styles;
pub mod topbar;

use crate::artist::{self as artist_api, ArtistAlbum, ArtistProfile, ArtistSummary, PublicSearchCatalog};
use crate::audio_source;
use crate::auth::{self, ActiveProvider};
use crate::desktop_tray;
use crate::discord_rpc;
use crate::ios_widget;
use crate::library;
use crate::local_files;
use crate::lyrics::{self as lyrics_api, LyricsData};
use crate::media_controls;
use crate::share_card;
use crate::spotify::{Album, Playlist, Track};
use crate::stats as stats_api;
use crate::updater::UpdateInfo;
use crate::webapi;
use crate::yandex;
use dioxus::prelude::*;
use rand::seq::SliceRandom;
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Home,
    Search,
    Library,
    Cinema,
    Playlist,
    Artist,
    Album,
    Lyrics,
    Settings,
    Stats,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RepeatMode {
    Off,
    All,
    One,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SleepTimerMode {
    Off,
    UntilUnix(u64),
    EndOfTrack,
}

pub const EQ_BAND_LABELS: [&str; 10] = ["32", "64", "125", "250", "500", "1K", "2K", "4K", "8K", "16K"];
pub const EQ_PRESET_NAMES: [&str; 5] = [
    "По умолчанию (Flat)",
    "Авто",
    "Бас",
    "Вокал",
    "Свой пресет",
];

pub fn eq_preset_gains(name: &str) -> [f32; 10] {
    match name {
        "Авто" => [2.5, 2.0, 1.0, 0.0, 0.5, 1.0, 1.5, 2.0, 2.0, 1.5],
        "Бас" | "Bass Boost" => [6.5, 5.5, 4.0, 2.0, 0.0, 0.0, 0.5, 1.0, 1.5, 2.0],
        "Вокал" | "Vocal" => [-2.0, -1.5, 0.0, 2.5, 4.0, 4.5, 3.0, 1.5, 0.0, -1.0],
        "Rock" => [4.5, 3.0, 1.5, 0.0, -1.0, 0.5, 2.5, 3.5, 4.0, 3.5],
        "Electronic" => [5.0, 4.0, 1.5, 0.0, -1.5, 1.0, 2.0, 3.5, 4.5, 5.0],
        _ => [0.0; 10],
    }
}

pub fn now_unix_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Подбирает облегчённую миниатюру обложки для списков (40–56px, `small=true`) и карточек (`small=false`),
/// чтобы WebView на iOS/Android/Desktop не декодировал десятки `640x640` JPEG-файлов.
pub fn thumb_cover_url(url: &str, small: bool) -> String {
    let u = url.trim();
    if u.is_empty() {
        return String::new();
    }
    if u.contains("i.scdn.co/image/") {
        if u.contains("ab67616d0000b273") {
            return u.replace(
                "ab67616d0000b273",
                if small { "ab67616d00004851" } else { "ab67616d00001e02" },
            );
        }
        if u.contains("ab6761610000e5eb") {
            return u.replace(
                "ab6761610000e5eb",
                if small { "ab6761610000f178" } else { "ab67616100005174" },
            );
        }
    }
    if u.contains("avatars.yandex.net") || u.contains("music.yandex") {
        let target = if small { "/100x100" } else { "/200x200" };
        for big in ["/1000x1000", "/600x600", "/400x400", "/300x300"] {
            if u.ends_with(big) {
                return format!("{}{}", &u[..u.len() - big.len()], target);
            }
        }
    }
    if u.contains("sndcdn.com") && u.contains("-t500x500.") {
        return u.replace(
            "-t500x500.",
            if small { "-large." } else { "-t200x200." },
        );
    }
    u.to_string()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LeftFilter {
    Playlists,
    Artists,
    Albums,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LeftSort {
    Recent,
    Alphabetical,
    Author,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RightView {
    NowPlaying,
    UpNext,
}

#[derive(Clone, Debug, PartialEq)]
pub enum LoadState<T> {
    Idle,
    Loading,
    Ready(T),
    Error(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct AlbumViewData {
    pub album: Album,
    pub release_year: String,
    pub record_type: String,
    pub tracks: Vec<Track>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AlbumLoadRequest {
    pub album: Album,
    pub release_year: String,
    pub record_type: String,
    pub fallback_track_title: String,
    pub autoplay: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TrackMenuState {
    pub track: Track,
    pub x: f64,
    pub y: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub enum RecentItem {
    Playlist(Playlist),
    Artist {
        name: String,
        sp_id: Option<String>,
        image_url: String,
    },
    Album(Album),
    Track(Track),
}

impl RecentItem {
    pub fn dedup_key(&self) -> String {
        match self {
            RecentItem::Playlist(p) => format!("pl:{}", p.id),
            RecentItem::Artist { name, .. } => format!("ar:{}", name.to_lowercase()),
            RecentItem::Album(a) => format!("al:{}", a.id),
            RecentItem::Track(t) => format!("tr:{}", t.id),
        }
    }
}

#[derive(Clone, Copy)]
pub struct AppState {
    // Навигация с историей < и >
    pub nav_history: Signal<Vec<Page>>,
    pub nav_pos: Signal<usize>,

    // Состояние панелей
    pub sidebar_collapsed: Signal<bool>,
    pub left_filter: Signal<LeftFilter>,
    pub left_sort: Signal<LeftSort>,
    pub left_search: Signal<String>,
    pub right_panel_open: Signal<bool>,
    pub right_view: Signal<RightView>,
    pub show_profile_menu: Signal<bool>,
    pub show_search_dropdown: Signal<bool>,
    pub show_mobile_now_playing: Signal<bool>,
    pub context_menu: Signal<Option<TrackMenuState>>,

    // Провайдер, авторизация и обновления
    pub active_provider: Signal<ActiveProvider>,
    pub provider_gen: Signal<u64>,
    pub token: Signal<Option<library::Session>>,
    pub user_name: Signal<Option<String>>,
    pub show_login_modal: Signal<bool>,
    pub show_update_modal: Signal<bool>,
    pub client_id_input: Signal<String>,
    pub spdc_input: Signal<String>,
    pub yandex_token_input: Signal<String>,
    pub update_repo_input: Signal<String>,
    pub auto_check_updates: Signal<bool>,
    pub available_update: Signal<Option<UpdateInfo>>,
    pub update_status: Signal<String>,
    pub is_downloading_update: Signal<bool>,

    // Аудиодвижок и честный Shuffle / Repeat
    pub crossfade_secs: Signal<u32>,
    pub automix_enabled: Signal<bool>,
    pub gapless_enabled: Signal<bool>,
    pub volume_pct: Signal<u32>,
    pub is_muted: Signal<bool>,
    pub current_track: Signal<Option<Track>>,
    pub current_idx: Signal<Option<usize>>,
    pub play_gen: Signal<u64>,
    pub is_playing: Signal<bool>,
    pub is_loading_track: Signal<bool>,
    pub autoplay_wave: Signal<bool>,
    pub shuffle_enabled: Signal<bool>,
    pub original_queue: Signal<Vec<Track>>,
    pub repeat_mode: Signal<RepeatMode>,

    // 8 фич: «Только музыка», темы оформления, фон-клип + прозрачность, Discord RPC
    pub music_only_mode: Signal<bool>,
    pub dynamic_theme_enabled: Signal<bool>,
    pub ui_theme: Signal<String>,
    pub bg_clip_ui_enabled: Signal<bool>,
    pub ui_transparency_pct: Signal<u32>,
    pub lyrics_fullscreen: Signal<bool>,
    pub discord_rpc_enabled: Signal<bool>,

    // Звуковой комбайн (10-полосный EQ, нормализация, скорость/pitch, A-B повтор, таймер сна)
    pub show_dsp_panel: Signal<bool>,
    pub audio_normalization_enabled: Signal<bool>,
    pub eq_enabled: Signal<bool>,
    pub eq_preset: Signal<String>,
    pub eq_gains: Signal<[f32; 10]>,
    pub playback_rate: Signal<f32>,
    pub preserves_pitch: Signal<bool>,
    pub reverb_pct: Signal<u32>,
    pub audio_8d_enabled: Signal<bool>,
    pub loop_a_sec: Signal<Option<f64>>,
    pub loop_b_sec: Signal<Option<f64>>,
    pub sleep_timer: Signal<SleepTimerMode>,
    pub sleep_remaining_secs: Signal<u64>,

    // Вкладка «Кино» (TMDB каталог Netflix + настраиваемый провайдер видеопотоков)
    pub tmdb_api_key: Signal<String>,
    pub cinema_provider_url: Signal<String>,
    pub cinema_providers_url: Signal<String>,
    pub cinema_region: Signal<String>,
    pub cinema_ru_only: Signal<bool>,
    pub cinema_player_open: Signal<bool>,

    // 7 продвинутых фич: трей, глобальные хоткеи, визуализатор, перевод текста, локальные файлы
    pub minimize_to_tray: Signal<bool>,
    pub global_hotkeys_enabled: Signal<bool>,
    pub hotkey_play_pause: Signal<String>,
    pub hotkey_next: Signal<String>,
    pub hotkey_prev: Signal<String>,
    pub hotkey_like: Signal<String>,
    pub hotkey_vol_up: Signal<String>,
    pub hotkey_vol_down: Signal<String>,
    pub visualizer_mode: Signal<String>,
    pub translated_lyrics: Signal<Option<Vec<String>>>,
    pub show_translated_lyrics: Signal<bool>,
    pub translation_loading: Signal<bool>,
    pub lyrics_offset_sec: Signal<f64>,
    pub local_files_enabled: Signal<bool>,
    pub local_files_dirs: Signal<Vec<String>>,
    pub local_tracks: Signal<Vec<Track>>,
    pub local_scanning: Signal<bool>,

    // Ручной выбор источника (JioSaavn / YouTube / Офлайн) и офлайн-кэш
    pub current_audio_badge: Signal<String>,
    pub show_source_modal: Signal<bool>,
    pub source_candidates: Signal<Vec<audio_source::AudioCandidate>>,
    pub source_candidates_loading: Signal<bool>,
    pub cached_track_ids: Signal<HashSet<String>>,
    pub downloading_track_ids: Signal<HashSet<String>>,
    pub audio_cache_limit_mb: Signal<u64>,
    pub auto_cache_audio: Signal<bool>,

    // Всплывающее уведомление (тост вместо зелёного баннера) и отменяемые фоновые задачи
    pub toast_gen: Signal<u64>,
    pub resolve_task: Signal<Option<Task>>,
    pub preload_task: Signal<Option<Task>>,
    pub hover_preload_task: Signal<Option<Task>>,
    pub metadata_task: Signal<Option<Task>>,
    pub sync_task: Signal<Option<Task>>,
    pub next_preloaded_badge: Signal<String>,
    pub preloaded_next_track_id: Signal<String>,
    pub prev_preloaded_badge: Signal<String>,
    pub preloaded_prev_track_id: Signal<String>,
    pub audio_retry_count: Signal<u8>,
    pub audio_failed_providers: Signal<Vec<String>>,
    pub audio_failed_ids: Signal<Vec<String>>,
    pub current_matched_id: Signal<String>,

    // Медиатека и экраны
    pub made_for_you: Signal<Vec<Playlist>>,
    pub new_releases: Signal<Vec<Album>>,
    pub liked_cache: Signal<Vec<Track>>,
    pub liked_ids: Signal<HashSet<String>>,
    pub playlists: Signal<Vec<Playlist>>,
    pub saved_albums: Signal<Vec<Album>>,
    pub recent_tracks: Signal<Vec<Track>>,
    pub recent_items: Signal<Vec<RecentItem>>,

    // Поиск
    pub search_query: Signal<String>,
    pub search_loading: Signal<bool>,
    pub search_tracks: Signal<Vec<Track>>,
    pub search_catalog: Signal<PublicSearchCatalog>,
    pub search_unreleased: Signal<Vec<Track>>,
    pub search_unreleased_loading: Signal<bool>,

    // Активный плейлист / очередь
    pub queue_title: Signal<String>,
    pub queue_subtitle: Signal<String>,
    pub queue_description: Signal<String>,
    pub queue_cover: Signal<String>,
    pub queue_is_liked: Signal<bool>,
    pub active_playlist_id: Signal<String>,
    pub playlist_filter: Signal<String>,
    pub queue: Signal<Vec<Track>>,

    // Страница артиста (типобезопасное состояние LoadState — бесконечный Loading невозможен)
    pub artist_state: Signal<LoadState<ArtistProfile>>,
    pub artist_gen: Signal<u64>,
    pub last_artist_req: Signal<(String, Option<String>)>,
    pub artist_unreleased: Signal<LoadState<Vec<Track>>>,
    pub artist_unreleased_for: Signal<String>,
    pub followed_artists: Signal<HashSet<String>>,
    pub current_artist_summary: Signal<Option<ArtistSummary>>,

    // Страница альбома (типобезопасное состояние LoadState)
    pub album_state: Signal<LoadState<AlbumViewData>>,
    pub album_gen: Signal<u64>,
    pub last_album_req: Signal<Option<AlbumLoadRequest>>,

    // Текст песни, визуализатор и режим клипа
    pub current_audio_source: Signal<String>,
    pub current_lyrics: Signal<Option<LyricsData>>,
    pub lyrics_loading: Signal<bool>,
    pub current_clip: Signal<Option<audio_source::MusicVideoInfo>>,
    pub clip_loading: Signal<bool>,
    pub clip_mode_bg: Signal<bool>,
    pub lyrics_tab: Signal<u8>,
    pub viz_intensity: Signal<u32>,

    // Статус-бар
    pub status: Signal<String>,
    pub is_err: Signal<bool>,
}

pub fn accent_color_for(seed: &str) -> &'static str {
    const PALETTE: &[&str] = &[
        "#2d46b9",
        "#1f6f50",
        "#7a283b",
        "#4d3480",
        "#1d5f7a",
        "#7d4c1d",
        "#2b5876",
        "#5b2c6f",
    ];
    let hash: usize = seed
        .bytes()
        .fold(0usize, |acc, b| acc.wrapping_mul(31).wrapping_add(b as usize));
    PALETTE[hash % PALETTE.len()]
}

pub fn format_total_duration(tracks: &[Track]) -> String {
    let total_sec: u64 = tracks.iter().map(|t| t.duration_ms / 1000).sum();
    let hours = total_sec / 3600;
    let mins = (total_sec % 3600) / 60;
    if hours > 0 {
        format!("{hours} ч {mins} мин")
    } else {
        format!("{mins} мин")
    }
}

pub fn build_artist_id_map(liked: &[Track], queue: &[Track]) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for tr in liked.iter().chain(queue.iter()) {
        if artist_api::is_valid_spotify_id(&tr.artist_id) {
            let key = artist_api::primary_artist_name(&tr.artist).to_lowercase();
            if !key.is_empty() {
                map.entry(key).or_insert_with(|| tr.artist_id.clone());
            }
        }
    }
    map
}

pub fn extract_library_artists(liked: &[Track], queue: &[Track]) -> Vec<(String, Option<String>, String)> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for tr in liked.iter().chain(queue.iter()) {
        let name = artist_api::primary_artist_name(&tr.artist);
        if !name.is_empty() && seen.insert(name.to_lowercase()) {
            let sp_id = if artist_api::is_valid_spotify_id(&tr.artist_id) {
                Some(tr.artist_id.clone())
            } else {
                None
            };
            out.push((name, sp_id, tr.cover_url.clone()));
            if out.len() >= 36 {
                break;
            }
        }
    }
    out
}

impl AppState {
    pub fn current_page(&self) -> Page {
        let hist = self.nav_history.read();
        let pos = *self.nav_pos.read();
        hist.get(pos).copied().unwrap_or(Page::Home)
    }

    pub fn can_go_back(&self) -> bool {
        *self.nav_pos.read() > 0
    }

    pub fn can_go_forward(&self) -> bool {
        let hist = self.nav_history.read();
        let pos = *self.nav_pos.read();
        pos + 1 < hist.len()
    }

    pub fn navigate(&self, next: Page) {
        let mut hist_sig = self.nav_history;
        let mut pos_sig = self.nav_pos;
        let mut menu_sig = self.show_profile_menu;
        let mut dd_sig = self.show_search_dropdown;
        let mut ctx_sig = self.context_menu;
        let mut lfs_sig = self.lyrics_fullscreen;
        menu_sig.set(false);
        dd_sig.set(false);
        ctx_sig.set(None);
        if next != Page::Lyrics && { *lfs_sig.read() } {
            lfs_sig.set(false);
        }

        if self.current_page() == next {
            return;
        }
        let mut hist = hist_sig.read().clone();
        let pos = *pos_sig.read();
        if pos + 1 < hist.len() {
            hist.truncate(pos + 1);
        }
        hist.push(next);
        if hist.len() > 30 {
            hist.remove(0);
        }
        let new_pos = hist.len().saturating_sub(1);
        hist_sig.set(hist);
        pos_sig.set(new_pos);
        Self::notify_js_active_tab(next);
    }

    fn notify_js_active_tab(page: Page) {
        let name = match page {
            Page::Home => "Home",
            Page::Search => "Search",
            Page::Library => "Library",
            Page::Cinema => "Cinema",
            Page::Playlist => "Playlist",
            Page::Artist => "Artist",
            Page::Album => "Album",
            Page::Lyrics => "Lyrics",
            Page::Settings => "Settings",
            Page::Stats => "Stats",
        };
        let _ = document::eval(&format!("window.__spDeck?.setActiveTab('{name}')"));
    }

    pub fn go_back(&self) {
        let mut pos_sig = self.nav_pos;
        let pos = *pos_sig.read();
        if pos > 0 {
            let next_pos = pos - 1;
            pos_sig.set(next_pos);
            let page = self.nav_history.read().get(next_pos).copied().unwrap_or(Page::Home);
            Self::notify_js_active_tab(page);
        }
    }

    pub fn go_forward(&self) {
        let mut pos_sig = self.nav_pos;
        let pos = *pos_sig.read();
        let len = self.nav_history.read().len();
        if pos + 1 < len {
            let next_pos = pos + 1;
            pos_sig.set(next_pos);
            let page = self.nav_history.read().get(next_pos).copied().unwrap_or(Page::Home);
            Self::notify_js_active_tab(page);
        }
    }

    pub fn is_liked(&self, track_id: &str) -> bool {
        self.liked_ids.read().contains(track_id)
    }

    pub fn toggle_like(&self, track: Track) {
        let mut ids_sig = self.liked_ids;
        let mut cache_sig = self.liked_cache;
        let prov = *self.active_provider.read();
        let tok_opt = { self.token.read().clone() };
        let mut ids = ids_sig.read().clone();
        let mut list = cache_sig.read().clone();
        let added = if ids.remove(&track.id) {
            list.retain(|t| t.id != track.id);
            false
        } else {
            ids.insert(track.id.clone());
            list.insert(0, track.clone());
            true
        };
        ids_sig.set(ids);
        cache_sig.set(list);
        media_controls::trigger_haptic(1);

        // Сохраняем локальные лайки строго в подпапку активного провайдера (`spotify/` или `yandex/`)
        let track_for_save = track.clone();
        spawn_forever(async move {
            let _ = tokio::task::spawn_blocking(move || {
                let mut local = auth::load_provider_local_likes(prov);
                if added {
                    local.retain(|t| t.id != track_for_save.id);
                    local.insert(0, track_for_save);
                } else {
                    local.retain(|t| t.id != track_for_save.id);
                }
                auth::save_provider_local_likes(prov, &local);
            })
            .await;
        });

        // В режиме Яндекс Музыки синхронизируем лайк напрямую с аккаунтом Яндекса
        if prov == ActiveProvider::Yandex {
            if let Some(library::Session::Yandex(ys)) = tok_opt {
                let tid = track.id.clone();
                spawn_forever(async move {
                    let _ = yandex::set_track_liked(&ys, &tid, added).await;
                });
            }
        }
    }

    pub fn show_toast(&self, msg: impl Into<String>, err: bool) {
        let mut status_sig = self.status;
        let mut err_sig = self.is_err;
        let mut tgen_sig = self.toast_gen;
        let text = msg.into();
        let next_gen = tgen_sig.read().wrapping_add(1);
        tgen_sig.set(next_gen);
        err_sig.set(err);
        status_sig.set(text.clone());
        if !text.is_empty() {
            let delay_ms = if err { 5200 } else { 3000 };
            spawn_forever(async move {
                tokio::time::sleep(std::time::Duration::from_millis(delay_ms)).await;
                if *tgen_sig.read() == next_gen {
                    status_sig.set(String::new());
                    err_sig.set(false);
                }
            });
        }
    }

    pub fn persist_config(&self) {
        let mut cfg = auth::load_config();
        cfg.active_provider = *self.active_provider.read();
        cfg.provider_selected = true;
        cfg.viz_intensity = (*self.viz_intensity.read()).min(100);
        cfg.crossfade_secs = (*self.crossfade_secs.read()).min(12);
        cfg.automix_enabled = *self.automix_enabled.read();
        cfg.gapless_enabled = *self.gapless_enabled.read();
        cfg.volume_pct = (*self.volume_pct.read()).min(100);
        cfg.autoplay_wave = *self.autoplay_wave.read();
        cfg.music_only_mode = *self.music_only_mode.read();
        cfg.dynamic_theme_enabled = *self.dynamic_theme_enabled.read();
        cfg.ui_theme = self.ui_theme.read().clone();
        cfg.bg_clip_ui_enabled = *self.bg_clip_ui_enabled.read();
        cfg.ui_transparency_pct = (*self.ui_transparency_pct.read()).min(85);
        cfg.discord_rpc_enabled = *self.discord_rpc_enabled.read();
        cfg.audio_normalization_enabled = *self.audio_normalization_enabled.read();
        cfg.audio_cache_limit_mb = *self.audio_cache_limit_mb.read();
        cfg.auto_cache_audio = *self.auto_cache_audio.read();
        cfg.eq_enabled = *self.eq_enabled.read();
        cfg.eq_preset = self.eq_preset.read().clone();
        cfg.eq_gains = *self.eq_gains.read();
        cfg.playback_rate = *self.playback_rate.read();
        cfg.preserves_pitch = *self.preserves_pitch.read();
        cfg.reverb_pct = (*self.reverb_pct.read()).min(100);
        cfg.audio_8d_enabled = *self.audio_8d_enabled.read();
        cfg.minimize_to_tray = *self.minimize_to_tray.read();
        cfg.global_hotkeys_enabled = *self.global_hotkeys_enabled.read();
        cfg.hotkey_play_pause = self.hotkey_play_pause.read().clone();
        cfg.hotkey_next = self.hotkey_next.read().clone();
        cfg.hotkey_prev = self.hotkey_prev.read().clone();
        cfg.hotkey_like = self.hotkey_like.read().clone();
        cfg.hotkey_vol_up = self.hotkey_vol_up.read().clone();
        cfg.hotkey_vol_down = self.hotkey_vol_down.read().clone();
        cfg.visualizer_mode = self.visualizer_mode.read().clone();
        cfg.local_files_enabled = *self.local_files_enabled.read();
        cfg.local_files_dirs = self.local_files_dirs.read().clone();
        cfg.tmdb_api_key = self.tmdb_api_key.read().clone();
        cfg.cinema_provider_url = self.cinema_provider_url.read().clone();
        cfg.cinema_providers_url = self.cinema_providers_url.read().clone();
        cfg.cinema_region = self.cinema_region.read().clone();
        cfg.cinema_ru_only = *self.cinema_ru_only.read();
        auth::save_config(&cfg);
    }

    pub fn add_to_queue(&self, track: Track) {
        let mut q_sig = self.queue;
        let mut q = q_sig.read().clone();
        q.push(track.clone());
        q_sig.set(q);
        self.show_toast(
            format!("Добавлено в очередь: {} — {}", track.artist, track.title),
            false,
        );
    }

    fn cancel_task_slot(mut sig: Signal<Option<Task>>) {
        let prev = { *sig.read() };
        sig.set(None);
        if let Some(t) = prev {
            t.cancel();
        }
    }

    pub fn cancel_playback_tasks(&self) {
        Self::cancel_task_slot(self.resolve_task);
        Self::cancel_task_slot(self.preload_task);
        Self::cancel_task_slot(self.hover_preload_task);
        Self::cancel_task_slot(self.metadata_task);
    }

    /// Тихий десктопный pre-resolve по `onmouseenter` (debounce 150 мс) — греет кэш (TTL 45 мин)
    /// и первые 64 KB прокси, чтобы клик по строке стартовал мгновенно.
    pub fn schedule_hover_preresolve(&self, track: Track) {
        #[cfg(not(any(target_os = "ios", target_os = "android")))]
        {
            if track.id.trim().is_empty() {
                return;
            }
            if self
                .current_track
                .read()
                .as_ref()
                .map(|c| c.id == track.id)
                .unwrap_or(false)
            {
                return;
            }
            Self::cancel_task_slot(self.hover_preload_task);
            let mut slot = self.hover_preload_task;
            let task = spawn_forever(async move {
                tokio::time::sleep(std::time::Duration::from_millis(150)).await;
                let _ = audio_source::pre_resolve_track(
                    &track.id,
                    &track.artist,
                    &track.title,
                    track.duration_ms,
                )
                .await;
            });
            slot.set(task);
        }
        #[cfg(any(target_os = "ios", target_os = "android"))]
        {
            let _ = track;
        }
    }

    /// Положить в очередь весь список целиком и запустить воспроизведение с точного `idx`
    pub fn play_list_at(
        &self,
        tracks: Vec<Track>,
        idx: usize,
        title: String,
        subtitle: String,
        cover: String,
        is_liked: bool,
    ) {
        if tracks.is_empty() {
            return;
        }
        let target_idx = idx.min(tracks.len().saturating_sub(1));
        let target_id = tracks
            .get(target_idx)
            .map(|t| t.id.clone())
            .unwrap_or_default();
        let mut q_sig = self.queue;
        let mut qt = self.queue_title;
        let mut qs = self.queue_subtitle;
        let mut qc = self.queue_cover;
        let mut ql = self.queue_is_liked;
        let mut shuf_sig = self.shuffle_enabled;
        let mut orig_sig = self.original_queue;
        let mut pre_id_sig = self.preloaded_next_track_id;
        let mut pre_badge_sig = self.next_preloaded_badge;

        shuf_sig.set(false);
        orig_sig.set(Vec::new());
        pre_id_sig.set(String::new());
        pre_badge_sig.set(String::new());
        self.clear_audio_preload();
        q_sig.set(tracks);
        qt.set(title);
        if !subtitle.is_empty() {
            qs.set(subtitle);
        }
        if !cover.is_empty() {
            qc.set(cover);
        }
        ql.set(is_liked);
        self.play_from_queue_verified(
            target_idx,
            if target_id.is_empty() {
                None
            } else {
                Some(target_id.as_str())
            },
        );
    }

    /// Положить список в очередь и запустить строго трек с указанным `target_track_id` (поиск по `track.id`, а не по `idx`)
    pub fn play_list_for_track(
        &self,
        tracks: Vec<Track>,
        target_track_id: &str,
        title: String,
        subtitle: String,
        cover: String,
        is_liked: bool,
    ) {
        if tracks.is_empty() {
            return;
        }
        let clean_tid = target_track_id.trim();
        let target_idx = if !clean_tid.is_empty() {
            tracks.iter().position(|t| t.id == clean_tid).unwrap_or(0)
        } else {
            0
        };
        self.play_list_at(tracks, target_idx, title, subtitle, cover, is_liked);
    }

    /// Запустить конкретный трек из текущей очереди строго по его `track.id` (никогда не полагаясь на stale `idx` из UI).
    pub fn play_track_in_queue(&self, track: Track) {
        let pos_opt = {
            let q = self.queue.read();
            find_track_index_by_id(&q, &track)
        };
        if let Some(pos) = pos_opt {
            self.play_from_queue_verified(
                pos,
                if track.id.is_empty() {
                    None
                } else {
                    Some(track.id.as_str())
                },
            );
        } else {
            let cover = track.cover_url.clone();
            let title = track.title.clone();
            let artist = track.artist.clone();
            let tid = track.id.clone();
            self.play_list_for_track(vec![track], &tid, title, artist, cover, false);
        }
    }

    /// Скип вперёд с экрана блокировки / Пункта управления: всегда читает актуальную очередь/индекс
    /// и логирует `[LockSkip]` для диагностики мгновенного фонового переключения на iOS.
    pub fn play_next_from_lock_screen(&self) {
        let cur_opt = { *self.current_idx.read() };
        let q_snap = { self.queue.read().clone() };
        let q_len = q_snap.len();
        if q_len == 0 {
            eprintln!("[LockSkip] dir=next track=<empty_queue> cached=false result=empty");
            return;
        }
        if let Some(idx) = cur_opt {
            if idx + 1 < q_len {
                let target = &q_snap[idx + 1];
                let cached = self.is_track_cached(&target.id);
                let preloaded = {
                    let pid = self.preloaded_next_track_id.read();
                    !pid.is_empty() && *pid == target.id
                };
                eprintln!(
                    "[LockSkip] dir=next track=\"{} - {}\" id={} idx={}/{} cached={} preloaded={} result=dispatch",
                    target.artist, target.title, target.id, idx + 1, q_len, cached, preloaded
                );
                self.play_from_queue_verified(idx + 1, Some(target.id.as_str()));
            } else {
                eprintln!("[LockSkip] dir=next track=<end_of_queue> idx={}/{} cached=false result=on_track_ended", idx, q_len);
                self.on_track_ended();
            }
        } else {
            let target = &q_snap[0];
            let cached = self.is_track_cached(&target.id);
            eprintln!(
                "[LockSkip] dir=next track=\"{} - {}\" id={} idx=0/{} cached={} preloaded=false result=dispatch_first",
                target.artist, target.title, target.id, q_len, cached
            );
            self.play_from_queue_verified(0, Some(target.id.as_str()));
        }
    }

    /// Скип назад с экрана блокировки / Пункта управления (использует предзагруженный `prev` при наличии).
    pub fn play_prev_from_lock_screen(&self) {
        let cur_opt = { *self.current_idx.read() };
        let q_snap = { self.queue.read().clone() };
        let q_len = q_snap.len();
        if q_len == 0 {
            eprintln!("[LockSkip] dir=prev track=<empty_queue> cached=false result=empty");
            return;
        }
        if let Some(idx) = cur_opt {
            if idx > 0 && idx - 1 < q_len {
                let target = &q_snap[idx - 1];
                let cached = self.is_track_cached(&target.id);
                let preloaded = {
                    let pid = self.preloaded_prev_track_id.read();
                    !pid.is_empty() && *pid == target.id
                };
                eprintln!(
                    "[LockSkip] dir=prev track=\"{} - {}\" id={} idx={}/{} cached={} preloaded={} result=dispatch",
                    target.artist, target.title, target.id, idx - 1, q_len, cached, preloaded
                );
                self.play_from_queue_verified(idx - 1, Some(target.id.as_str()));
            } else {
                eprintln!("[LockSkip] dir=prev idx=0/{} result=seek_0", q_len);
                self.seek_to_sec(0.0, None);
            }
        }
    }

    /// Безопасный переход на следующий трек без удержания Signal guard
    pub fn play_next_track(&self) {
        let cur_opt = { *self.current_idx.read() };
        let q_len = { self.queue.read().len() };
        if q_len == 0 {
            return;
        }
        if let Some(idx) = cur_opt {
            if idx + 1 < q_len {
                self.play_from_queue(idx + 1);
            } else {
                self.on_track_ended();
            }
        } else {
            self.play_from_queue(0);
        }
    }

    /// Безопасный переход на предыдущий трек без удержания Signal guard
    pub fn play_prev_track(&self) {
        let cur_opt = { *self.current_idx.read() };
        let q_len = { self.queue.read().len() };
        if q_len == 0 {
            return;
        }
        if let Some(idx) = cur_opt {
            if idx > 0 && idx - 1 < q_len {
                self.play_from_queue(idx - 1);
            } else {
                self.seek_to_sec(0.0, None);
            }
        }
    }

    /// Фича 1: «Включить следующим» — вставка строго в `current_idx + 1` + мгновенный предзагруз
    pub fn play_next(&self, track: Track) {
        let mut q_sig = self.queue;
        let mut q = { q_sig.read().clone() };
        if q.is_empty() {
            q.push(track.clone());
            q_sig.set(q);
            self.play_from_queue(0);
            return;
        }
        let cur_opt = { *self.current_idx.read() };
        let insert_at = cur_opt.map(|i| (i + 1).min(q.len())).unwrap_or(0);
        q.insert(insert_at, track.clone());
        q_sig.set(q);
        self.preload_upcoming_track();
        self.show_toast(
            format!("Следующим: {} — {}", track.artist, track.title),
            false,
        );
    }

    /// Предпоиск и предзагрузка следующих 2 треков в очереди (`idx + 1` в неактивную деку `preload="auto"`,
    /// `idx + 2` — в кэш 45 мин + первые 64 KB прокси), чтобы скип/свайп стартовал за 0 мс.
    pub fn preload_upcoming_track(&self) {
        Self::cancel_task_slot(self.preload_task);
        let cur_opt = { *self.current_idx.read() };
        let Some(idx) = cur_opt else {
            return;
        };
        let gen = { *self.play_gen.read() };
        let state = *self;
        let (prev_tr, next_tr, next_tr_2) = {
            let q = self.queue.read();
            let prev = if idx > 0 { q.get(idx - 1).cloned() } else { None };
            (prev, q.get(idx + 1).cloned(), q.get(idx + 2).cloned())
        };
        // Заранее передаём в нативный слой iOS метаданные + обложку следующего и предыдущего трека,
        // чтобы в момент нажатия Next/Prev на экране блокировки MPNowPlayingInfoCenter обновился за 0 мс!
        if let Some(ref nt) = next_tr {
            media_controls::set_upcoming_metadata(
                true,
                &nt.title,
                &nt.artist,
                &nt.album_name,
                &nt.cover_url,
                nt.duration_ms / 1000,
            );
        } else {
            media_controls::set_upcoming_metadata(true, "", "", "", "", 0);
        }
        if let Some(ref pt) = prev_tr {
            media_controls::set_upcoming_metadata(
                false,
                &pt.title,
                &pt.artist,
                &pt.album_name,
                &pt.cover_url,
                pt.duration_ms / 1000,
            );
        } else {
            media_controls::set_upcoming_metadata(false, "", "", "", "", 0);
        }
        let play_gen = self.play_gen;
        let mut next_badge_sig = self.next_preloaded_badge;
        let mut preloaded_id_sig = self.preloaded_next_track_id;
        let mut prev_badge_sig = self.prev_preloaded_badge;
        let mut preloaded_prev_id_sig = self.preloaded_prev_track_id;
        let mut preload_slot = self.preload_task;
        next_badge_sig.set(String::new());
        preloaded_id_sig.set(String::new());
        prev_badge_sig.set(String::new());
        preloaded_prev_id_sig.set(String::new());
        self.clear_audio_preload();

        // Объединяем предзагрузку `prev` и `next` в единый отменяемый `preload_task`,
        // чтобы при переключении трека `cancel_playback_tasks()` мгновенно отменял обе задачи.
        let need_autoplay_tail = next_tr.is_some() && next_tr_2.is_none() && *self.autoplay_wave.read();
        let cur_for_tail = if need_autoplay_tail {
            next_tr.clone()
        } else {
            None
        };
        let tok_for_tail = { self.token.read().clone() };
        let is_wave_tail = { self.active_playlist_id.read().as_str() == "wave" };
        let provider_gen_tail = self.provider_gen;
        let pgen_tail = { *provider_gen_tail.read() };
        let mut queue_sig_tail = self.queue;

        if prev_tr.is_some() || next_tr.is_some() {
            let task = spawn_forever(async move {
                let prev_fut = async move {
                    if let Some(ptr) = prev_tr {
                        if let Some(prev_sourced) = audio_source::pre_resolve_track(
                            &ptr.id,
                            &ptr.artist,
                            &ptr.title,
                            ptr.duration_ms,
                        )
                        .await
                        {
                            if { *play_gen.read() } != gen {
                                return;
                            }
                            let badge = audio_source::AudioProvider::badge_label_from_str(
                                &prev_sourced.provider,
                            );
                            prev_badge_sig.set(badge.to_string());
                            preloaded_prev_id_sig.set(ptr.id.clone());
                            eprintln!(
                                "[Preload] ready track=\"{} - {}\" id={} dir=prev provider={}",
                                ptr.artist, ptr.title, ptr.id, prev_sourced.provider
                            );
                            if let (Ok(pjson), Ok(ptid_json)) = (
                                serde_json::to_string(&prev_sourced),
                                serde_json::to_string(&ptr.id),
                            ) {
                                let _ = document::eval(&format!(
                                    "window.__spDeck?.preloadPrev({pjson}, {gen}, {ptid_json})"
                                ));
                            }
                        }
                    }
                };

                let next_fut = async move {
                    if let Some(tr) = next_tr {
                        if let Some(tr2) = next_tr_2 {
                            tokio::spawn(async move {
                                if let Some(s2) = audio_source::pre_resolve_track(
                                    &tr2.id,
                                    &tr2.artist,
                                    &tr2.title,
                                    tr2.duration_ms,
                                )
                                .await
                                {
                                    eprintln!(
                                        "[Preload] ready track=\"{} - {}\" id={} dir=next2 provider={}",
                                        tr2.artist, tr2.title, tr2.id, s2.provider
                                    );
                                }
                            });
                        }

                        if let Some(next_sourced) = audio_source::pre_resolve_track(
                            &tr.id,
                            &tr.artist,
                            &tr.title,
                            tr.duration_ms,
                        )
                        .await
                        {
                            if { *play_gen.read() } != gen {
                                return;
                            }
                            let badge = audio_source::AudioProvider::badge_label_from_str(
                                &next_sourced.provider,
                            );
                            next_badge_sig.set(badge.to_string());
                            preloaded_id_sig.set(tr.id.clone());
                            eprintln!(
                                "[Preload] ready track=\"{} - {}\" id={} dir=next provider={}",
                                tr.artist, tr.title, tr.id, next_sourced.provider
                            );
                            state.preload_next_audio(&next_sourced, gen, &tr.id, &tr.album_name);
                        }

                        if let Some(seed_tr) = cur_for_tail {
                            let existing_snap = { queue_sig_tail.read().clone() };
                            let more = library::get_autoplay_recommendations(
                                &seed_tr,
                                tok_for_tail.as_ref(),
                                is_wave_tail,
                                &existing_snap,
                            )
                            .await;
                            if { *play_gen.read() } == gen
                                && { *provider_gen_tail.read() } == pgen_tail
                                && !more.is_empty()
                            {
                                let mut q = { queue_sig_tail.read().clone() };
                                let unique_more = yandex::dedup_tracks_against(more, &q);
                                if !unique_more.is_empty() {
                                    q.extend(unique_more);
                                    queue_sig_tail.set(q);
                                }
                            }
                        }
                    }
                };

                tokio::join!(prev_fut, next_fut);
            });
            preload_slot.set(task);
        } else if *self.autoplay_wave.read() {
            let cur_tr_opt = { self.current_track.read().clone() };
            let tok_opt = { self.token.read().clone() };
            let is_wave_pl = { self.active_playlist_id.read().as_str() == "wave" };
            let provider_gen = self.provider_gen;
            let pgen = { *provider_gen.read() };
            if let Some(cur_tr) = cur_tr_opt {
                let mut queue_sig = self.queue;
                let existing_snap = { queue_sig.read().clone() };
                let task = spawn_forever(async move {
                    let more = library::get_autoplay_recommendations(
                        &cur_tr,
                        tok_opt.as_ref(),
                        is_wave_pl,
                        &existing_snap,
                    )
                    .await;
                    if { *play_gen.read() } != gen
                        || { *provider_gen.read() } != pgen
                        || more.is_empty()
                    {
                        return;
                    }
                    let mut q = { queue_sig.read().clone() };
                    let unique_more = yandex::dedup_tracks_against(more, &q);
                    let Some(first_more) = unique_more.first().cloned() else {
                        return;
                    };
                    let second_more = unique_more.get(1).cloned();
                    q.extend(unique_more);
                    queue_sig.set(q);
                    if let Some(tr2) = second_more {
                        tokio::spawn(async move {
                            let _ = audio_source::pre_resolve_track(
                                &tr2.id,
                                &tr2.artist,
                                &tr2.title,
                                tr2.duration_ms,
                            )
                            .await;
                        });
                    }
                    if let Some(next_sourced) = audio_source::pre_resolve_track(
                        &first_more.id,
                        &first_more.artist,
                        &first_more.title,
                        first_more.duration_ms,
                    )
                    .await
                    {
                        if { *play_gen.read() } != gen || { *provider_gen.read() } != pgen {
                            return;
                        }
                        let badge = audio_source::AudioProvider::badge_label_from_str(
                            &next_sourced.provider,
                        );
                        next_badge_sig.set(badge.to_string());
                        preloaded_id_sig.set(first_more.id.clone());
                        state.preload_next_audio(&next_sourced, gen, &first_more.id, &first_more.album_name);
                    }
                });
                preload_slot.set(task);
            }
        }
    }

    /// Гарантированная фоновая проверка предзагрузки через 2 секунды после старта (работает прямо в Rust Tokio,
    /// не зависит от троттлинга JS `setTimeout` в фоне на iOS и НИКОГДА не затирает уже готовый `next`/`prev` кэш!).
    pub fn schedule_post_play_preload_check(&self, expected_gen: u64) {
        let state = *self;
        let play_gen = self.play_gen;
        spawn_forever(async move {
            tokio::time::sleep(std::time::Duration::from_secs(2)).await;
            if { *play_gen.read() } != expected_gen {
                return;
            }
            let cur_opt = { *state.current_idx.read() };
            let Some(idx) = cur_opt else {
                return;
            };
            let (expected_prev_id, expected_next_id) = {
                let q = state.queue.read();
                let p = if idx > 0 {
                    q.get(idx - 1).map(|t| t.id.clone())
                } else {
                    None
                };
                let n = q.get(idx + 1).map(|t| t.id.clone());
                (p, n)
            };
            let cur_next_ready = { state.preloaded_next_track_id.read().clone() };
            let cur_prev_ready = { state.preloaded_prev_track_id.read().clone() };
            let next_missing = expected_next_id
                .as_deref()
                .map(|id| !id.is_empty() && cur_next_ready != id)
                .unwrap_or(false);
            let prev_missing = expected_prev_id
                .as_deref()
                .map(|id| !id.is_empty() && cur_prev_ready != id)
                .unwrap_or(false);
            if next_missing || prev_missing {
                eprintln!(
                    "[Preload] 2s tokio check triggering preload (gen={expected_gen}, next_missing={next_missing}, prev_missing={prev_missing})"
                );
                state.preload_upcoming_track();
            }
        });
    }

    /// Фича 1: Честный Fisher-Yates Shuffle без повторов до конца очереди (с сохранением и восстановлением порядка)
    pub fn toggle_shuffle(&self) {
        let mut shuf_sig = self.shuffle_enabled;
        let mut q_sig = self.queue;
        let mut orig_sig = self.original_queue;
        let mut cur_sig = self.current_idx;

        let next_state = !{ *shuf_sig.read() };
        shuf_sig.set(next_state);

        let cur_list = { q_sig.read().clone() };
        if cur_list.len() <= 1 {
            return;
        }

        if next_state {
            orig_sig.set(cur_list.clone());
            let cur_idx_opt = { *cur_sig.read() };
            let mut rng = rand::thread_rng();
            if let Some(ci) = cur_idx_opt.filter(|&i| i < cur_list.len()) {
                if let Some(active) = cur_list.get(ci).cloned() {
                    let mut rest: Vec<Track> = cur_list
                        .into_iter()
                        .enumerate()
                        .filter_map(|(i, t)| if i != ci { Some(t) } else { None })
                        .collect();
                    rest.shuffle(&mut rng);
                    let mut new_q = Vec::with_capacity(rest.len() + 1);
                    new_q.push(active);
                    new_q.extend(rest);
                    q_sig.set(new_q);
                    cur_sig.set(Some(0));
                }
            } else {
                let mut shuffled = cur_list;
                shuffled.shuffle(&mut rng);
                q_sig.set(shuffled);
            }
            self.preload_upcoming_track();
            self.show_toast("Перемешивание включено (Fisher-Yates)", false);
        } else {
            let saved = { orig_sig.read().clone() };
            if !saved.is_empty() {
                let cur_track_id = { self.current_track.read().as_ref().map(|t| t.id.clone()) };
                let new_pos = cur_track_id
                    .as_deref()
                    .and_then(|id| saved.iter().position(|t| t.id == id));
                q_sig.set(saved);
                if let Some(pos) = new_pos {
                    cur_sig.set(Some(pos));
                }
            }
            orig_sig.set(Vec::new());
            self.preload_upcoming_track();
            self.show_toast("Перемешивание выключено", false);
        }
    }

    /// Фича 1: Перемешать список по Фишеру-Йейтсу и запустить с 0-го трека
    pub fn shuffle_and_play_list(&self, tracks: Vec<Track>) {
        if tracks.is_empty() {
            return;
        }
        let mut orig_sig = self.original_queue;
        let mut shuf_sig = self.shuffle_enabled;
        let mut q_sig = self.queue;
        orig_sig.set(tracks.clone());
        let mut shuffled = tracks;
        shuffled.shuffle(&mut rand::thread_rng());
        shuf_sig.set(true);
        q_sig.set(shuffled);
        self.play_from_queue(0);
    }

    /// Фича 1: Перемешать только оставшуюся очередь (после текущего трека) по Фишеру-Йейтсу
    pub fn shuffle_remaining_queue(&self) {
        let mut q_sig = self.queue;
        let mut q = q_sig.read().clone();
        let start = (*self.current_idx.read()).map(|i| i + 1).unwrap_or(0);
        if start + 1 >= q.len() {
            self.show_toast("В оставшейся очереди недостаточно треков", false);
            return;
        }
        if let Some(tail) = q.get_mut(start..) {
            tail.shuffle(&mut rand::thread_rng());
        }
        q_sig.set(q);
        self.preload_upcoming_track();
        self.show_toast("Оставшаяся очередь перемешана", false);
    }

    pub fn sync_auto_advance_guard(&self) {
        let suppress = *self.repeat_mode.read() == RepeatMode::One
            || *self.sleep_timer.read() == SleepTimerMode::EndOfTrack;
        let js_val = if suppress { "true" } else { "false" };
        let _ = document::eval(&format!(
            "window.__spDeck?.setSuppressAutoAdvance({js_val})"
        ));
    }

    pub fn cycle_repeat_mode(&self) {
        let mut rep = self.repeat_mode;
        let next = match *rep.read() {
            RepeatMode::Off => RepeatMode::All,
            RepeatMode::All => RepeatMode::One,
            RepeatMode::One => RepeatMode::Off,
        };
        rep.set(next);
        self.sync_auto_advance_guard();
        let msg = match next {
            RepeatMode::Off => "Повтор выключен",
            RepeatMode::All => "Повтор очереди",
            RepeatMode::One => "Повтор одного трека",
        };
        self.show_toast(msg, false);
    }

    /// Фича 2: Убрать дубликаты из текущего плейлиста / очереди (по track.id или artist + title)
    pub fn remove_playlist_duplicates(&self) -> usize {
        let mut q_sig = self.queue;
        let mut cur_sig = self.current_idx;
        let list = q_sig.read().clone();
        if list.is_empty() {
            return 0;
        }
        let cur_idx_opt = *cur_sig.read();
        let cur_track_id = cur_idx_opt
            .and_then(|i| list.get(i))
            .map(|t| t.id.clone());

        let mut seen_ids: HashSet<String> = HashSet::new();
        let mut seen_keys: HashSet<String> = HashSet::new();
        let mut deduped: Vec<Track> = Vec::with_capacity(list.len());
        let mut removed = 0usize;

        for tr in list {
            let id_clean = tr.id.trim().to_string();
            let norm_key = format!(
                "{}|{}",
                artist_api::primary_artist_name(&tr.artist).to_lowercase(),
                crate::lyrics::clean_track_title(&tr.title).to_lowercase()
            );
            let is_dup_id = !id_clean.is_empty() && !seen_ids.insert(id_clean);
            let is_dup_key = !norm_key.is_empty() && !seen_keys.insert(norm_key);
            if is_dup_id || is_dup_key {
                removed += 1;
            } else {
                deduped.push(tr);
            }
        }

        if removed > 0 {
            let new_cur = cur_track_id
                .as_deref()
                .and_then(|id| deduped.iter().position(|t| t.id == id))
                .or_else(|| cur_idx_opt.map(|i| i.min(deduped.len().saturating_sub(1))));
            q_sig.set(deduped);
            cur_sig.set(new_cur);
            self.preload_upcoming_track();
            self.show_toast(format!("Удалено дубликатов: {removed}"), false);
        } else {
            self.show_toast("Дубликатов не найдено", false);
        }
        removed
    }

    pub fn count_playlist_duplicates(&self) -> usize {
        let list = self.queue.read();
        let mut seen_ids: HashSet<String> = HashSet::new();
        let mut seen_keys: HashSet<String> = HashSet::new();
        let mut dups = 0usize;
        for tr in list.iter() {
            let id_clean = tr.id.trim().to_string();
            let norm_key = format!(
                "{}|{}",
                artist_api::primary_artist_name(&tr.artist).to_lowercase(),
                crate::lyrics::clean_track_title(&tr.title).to_lowercase()
            );
            let is_dup_id = !id_clean.is_empty() && !seen_ids.insert(id_clean);
            let is_dup_key = !norm_key.is_empty() && !seen_keys.insert(norm_key);
            if is_dup_id || is_dup_key {
                dups += 1;
            }
        }
        dups
    }

    pub fn set_music_only_mode(&self, enabled: bool) {
        let mut sig = self.music_only_mode;
        sig.set(enabled);
        self.persist_config();
    }

    /// Выбор темы интерфейса (`classic`, `amoled`, `ocean`, `crimson`, `amethyst`, `dynamic`)
    pub fn set_ui_theme(&self, theme_id: &str) {
        let valid = match theme_id {
            "amoled" | "ocean" | "crimson" | "amethyst" | "dynamic" => theme_id,
            _ => "classic",
        };
        let mut theme_sig = self.ui_theme;
        let mut dyn_sig = self.dynamic_theme_enabled;
        let is_dyn = valid == "dynamic";
        theme_sig.set(valid.to_string());
        dyn_sig.set(is_dyn);
        self.persist_config();

        let cover = {
            self.current_track
                .read()
                .as_ref()
                .map(|t| t.cover_url.clone())
                .unwrap_or_default()
        };
        if let (Ok(t_json), Ok(c_json)) = (
            serde_json::to_string(valid),
            serde_json::to_string(&cover),
        ) {
            let _ = document::eval(&format!(
                "window.__spDeck?.setUiTheme({t_json}, {c_json})"
            ));
        }
    }

    /// Включение / выключение клипа текущего трека на фоне всего интерфейса
    pub fn set_bg_clip_ui_enabled(&self, enabled: bool) {
        let mut bg_sig = self.bg_clip_ui_enabled;
        let mut trans_sig = self.ui_transparency_pct;
        bg_sig.set(enabled);
        if enabled && { *trans_sig.read() } == 0 {
            trans_sig.set(42);
        }
        self.persist_config();
        let trans_now = { *trans_sig.read() };
        let flag = if enabled { "true" } else { "false" };
        let _ = document::eval(&format!(
            "try {{ localStorage.setItem('spotirust_bg_clip_ui', '{flag}'); localStorage.setItem('spotirust_ui_transparency', '{trans_now}'); }} catch(_) {{}}"
        ));
        if enabled {
            self.load_current_clip();
        }
    }

    /// Прозрачность панелей интерфейса (`0%` — непрозрачный, до `85%` — полупрозрачное стекло)
    pub fn set_ui_transparency(&self, pct: u32) {
        let mut trans_sig = self.ui_transparency_pct;
        let clamped = pct.min(85);
        trans_sig.set(clamped);
        self.persist_config();
        let _ = document::eval(&format!(
            "try {{ localStorage.setItem('spotirust_ui_transparency', '{clamped}'); }} catch(_) {{}}"
        ));
    }

    /// Фича 8: Динамическая тема под обложку
    #[allow(dead_code)]
    pub fn set_dynamic_theme(&self, enabled: bool) {
        self.set_ui_theme(if enabled { "dynamic" } else { "classic" });
    }

    pub fn apply_dynamic_theme_js(&self, enabled: bool, cover_url: &str) {
        if let Ok(cov_json) = serde_json::to_string(cover_url) {
            let flag = if enabled { "true" } else { "false" };
            let _ = document::eval(&format!(
                "window.__spDeck?.setDynamicTheme({flag}, {cov_json})"
            ));
        }
    }

    /// Фича 7: Discord RPC & Windows SMTC
    pub fn set_discord_rpc_enabled(&self, enabled: bool) {
        let mut sig = self.discord_rpc_enabled;
        sig.set(enabled);
        discord_rpc::set_enabled(enabled);
        self.persist_config();
        if enabled {
            self.sync_external_presence(0.0);
        }
    }

    pub fn sync_external_presence(&self, elapsed_sec: f64) {
        let playing = { *self.is_playing.read() };
        let gen = { *self.play_gen.read() };
        let cur_tr_opt = { self.current_track.read().clone() };
        let rpc_on = { *self.discord_rpc_enabled.read() };
        if let Some(tr) = cur_tr_opt {
            let dur_sec = tr.duration_ms / 1000;
            let title_js = serde_json::to_string(&tr.title).unwrap_or_else(|_| "\"\"".into());
            let artist_js = serde_json::to_string(&tr.artist).unwrap_or_else(|_| "\"\"".into());
            let album_js = serde_json::to_string(&tr.album_name).unwrap_or_else(|_| "\"\"".into());
            let cover_js = serde_json::to_string(&tr.cover_url).unwrap_or_else(|_| "\"\"".into());
            let tid_js = serde_json::to_string(&tr.id).unwrap_or_else(|_| "\"\"".into());
            let playing_js = if playing { "true" } else { "false" };
            let _ = document::eval(&format!(
                "window.__spDeck?.setMediaSession({title_js}, {artist_js}, {album_js}, {cover_js}, {playing_js}, {gen}, {tid_js})"
            ));
            media_controls::set_track_metadata(
                gen,
                &tr.id,
                &tr.title,
                &tr.artist,
                &tr.album_name,
                &tr.cover_url,
                dur_sec,
            );
            media_controls::set_track_playback(
                gen,
                &tr.id,
                playing,
                elapsed_sec,
                dur_sec as f64,
                playing,
            );
            let widget_recent = self.build_widget_recents();
            let widget_accent = match self.ui_theme.read().as_str() {
                "ocean" => "#38BDF8",
                "crimson" => "#F43F5E",
                "amethyst" => "#A855F7",
                _ => "#1DB954",
            };
            ios_widget::sync_widget(
                &ios_widget::WidgetStatePayload {
                    title: tr.title.clone(),
                    artist: tr.artist.clone(),
                    album: tr.album_name.clone(),
                    is_playing: playing,
                    accent_hex: widget_accent.to_string(),
                    cover_file: if tr.cover_url.is_empty() {
                        None
                    } else {
                        Some("widget_cover.jpg".to_string())
                    },
                    recent: widget_recent,
                },
                &tr.cover_url,
            );
            if rpc_on {
                discord_rpc::update_track(discord_rpc::RpcTrackInfo {
                    title: tr.title,
                    artist: tr.artist,
                    album: tr.album_name,
                    cover_url: tr.cover_url,
                    duration_sec: dur_sec,
                    elapsed_sec: elapsed_sec.max(0.0) as u64,
                    is_playing: playing,
                });
            }
        } else {
            let _ = document::eval("window.__spDeck?.setMediaSession('', '', '', '', false)");
            media_controls::set_stopped();
            discord_rpc::clear();
            let widget_recent = self.build_widget_recents();
            ios_widget::sync_widget(
                &ios_widget::WidgetStatePayload {
                    title: "SpotiRust".to_string(),
                    artist: "Выбери трек".to_string(),
                    album: String::new(),
                    is_playing: false,
                    accent_hex: "#1DB954".to_string(),
                    cover_file: None,
                    recent: widget_recent,
                },
                "",
            );
        }
    }

    fn build_widget_recents(&self) -> Vec<ios_widget::WidgetRecentItem> {
        let mut out = Vec::new();
        let recents = self.recent_items.read().clone();
        for (idx, item) in recents.into_iter().take(4).enumerate() {
            let (id, title, subtitle, cover_url, kind) = match item {
                RecentItem::Playlist(p) => (p.id, p.name, p.owner, p.cover_url, "playlist".to_string()),
                RecentItem::Album(a) => (a.id, a.name, a.artist, a.cover_url, "album".to_string()),
                RecentItem::Track(t) => (t.id, t.title, t.artist, t.cover_url, "track".to_string()),
                RecentItem::Artist { name, sp_id, image_url } => (
                    sp_id.unwrap_or_else(|| name.clone()),
                    name,
                    "Исполнитель".to_string(),
                    image_url,
                    "artist".to_string(),
                ),
            };
            let cover_file = if cover_url.is_empty() {
                None
            } else {
                Some(format!("widget_recent_{idx}.jpg"))
            };
            out.push(ios_widget::WidgetRecentItem {
                id,
                title,
                subtitle,
                cover_url,
                cover_file,
                kind,
            });
        }
        if out.is_empty() {
            let pls = self.playlists.read().clone();
            for (idx, p) in pls.into_iter().take(4).enumerate() {
                let cover_file = if p.cover_url.is_empty() {
                    None
                } else {
                    Some(format!("widget_recent_{idx}.jpg"))
                };
                out.push(ios_widget::WidgetRecentItem {
                    id: p.id,
                    title: p.name,
                    subtitle: p.owner,
                    cover_url: p.cover_url,
                    cover_file,
                    kind: "playlist".to_string(),
                });
            }
        }
        out
    }

    pub fn open_recent_by_index(&self, idx: usize) {
        let recents = self.recent_items.read().clone();
        if let Some(item) = recents.get(idx).cloned() {
            match item {
                RecentItem::Playlist(p) => self.open_playlist(p, true),
                RecentItem::Album(a) => self.open_album(a, String::new(), "Альбом".into(), true),
                RecentItem::Track(t) => {
                    let mut q = self.queue;
                    q.set(vec![t]);
                    self.play_from_queue(0);
                }
                RecentItem::Artist { name, sp_id, .. } => self.open_artist(name, sp_id),
            }
            return;
        }
        let pls = self.playlists.read().clone();
        if let Some(p) = pls.get(idx).cloned() {
            self.open_playlist(p, true);
        }
    }

    pub fn adjust_lyrics_offset(&self, delta_sec: f64) {
        let mut sig = self.lyrics_offset_sec;
        let next = (((*sig.read() + delta_sec).clamp(-15.0, 15.0)) * 10.0).round() / 10.0;
        sig.set(next);
        if let Some(tr) = self.current_track.read().as_ref() {
            lyrics_api::set_lyrics_offset(&tr.id, next);
        }
        let _ = document::eval(&format!("window.__spDeck?.setLyricsOffset({next:.2})"));
    }

    pub fn reset_lyrics_offset(&self) {
        let mut sig = self.lyrics_offset_sec;
        sig.set(0.0);
        if let Some(tr) = self.current_track.read().as_ref() {
            lyrics_api::set_lyrics_offset(&tr.id, 0.0);
        }
        let _ = document::eval("window.__spDeck?.setLyricsOffset(0.0)");
    }

    pub fn record_current_listen(&self, listened_secs: u64) {
        let cur_tr_opt = { self.current_track.read().clone() };
        if let Some(tr) = cur_tr_opt {
            let secs = listened_secs.max(30);
            spawn_forever(async move {
                tokio::time::sleep(std::time::Duration::from_millis(300)).await;
                let _ = tokio::task::spawn_blocking(move || {
                    let _ = stats_api::record_listen(&tr, secs);
                })
                .await;
            });
        }
    }

    /// Фича 4: Web Audio API звуковой комбайн (10-полосный EQ, нормализация, скорость/pitch, A-B повтор, таймер сна)
    pub fn apply_dsp_to_js(&self) {
        let eq_on = if *self.eq_enabled.read() { "true" } else { "false" };
        let norm_on = if *self.audio_normalization_enabled.read() {
            "true"
        } else {
            "false"
        };
        let gains = *self.eq_gains.read();
        let gains_json = serde_json::to_string(&gains).unwrap_or_else(|_| "[0,0,0,0,0,0,0,0,0,0]".into());
        let rate = *self.playback_rate.read();
        let pitch = if *self.preserves_pitch.read() { "true" } else { "false" };
        let a_js = (*self.loop_a_sec.read())
            .map(|v| format!("{v:.3}"))
            .unwrap_or_else(|| "null".into());
        let b_js = (*self.loop_b_sec.read())
            .map(|v| format!("{v:.3}"))
            .unwrap_or_else(|| "null".into());
        let rev = (*self.reverb_pct.read()).min(100);
        let a8d = if *self.audio_8d_enabled.read() { "true" } else { "false" };
        #[cfg(target_os = "ios")]
        crate::ios_audio_engine::set_playback_rate(rate);
        let _ = document::eval(&format!(
            "window.__spDeck?.setNormalization({norm_on}); window.__spDeck?.setEq({eq_on}, {gains_json}); window.__spDeck?.setPlaybackRate({rate:.3}, {pitch}); window.__spDeck?.setLoopAB({a_js}, {b_js}); window.__spDeck?.setReverb({rev}); window.__spDeck?.set8dAudio({a8d});"
        ));
    }

    pub fn set_audio_normalization_enabled(&self, enabled: bool) {
        let mut sig = self.audio_normalization_enabled;
        sig.set(enabled);
        self.apply_dsp_to_js();
        self.persist_config();
    }

    pub fn set_autoplay_wave(&self, enabled: bool) {
        let mut sig = self.autoplay_wave;
        sig.set(enabled);
        self.persist_config();
        if enabled {
            self.preload_upcoming_track();
            self.show_toast("Радио по треку (Autoplay) включено", false);
        } else {
            self.show_toast("Радио по треку (Autoplay) выключено", false);
        }
    }

    pub fn set_cinema_config(&self, tmdb_key: String, provider_url: String, region: String) {
        let mut k = self.tmdb_api_key;
        let mut p = self.cinema_provider_url;
        let mut r = self.cinema_region;
        k.set(tmdb_key.trim().to_string());
        p.set(provider_url.trim().to_string());
        let norm_reg = if region.eq_ignore_ascii_case("US") {
            "US".to_string()
        } else {
            "RU".to_string()
        };
        r.set(norm_reg);
        self.persist_config();
    }

    pub fn set_cinema_providers_url(&self, url: String) {
        let mut sig = self.cinema_providers_url;
        sig.set(url.trim().to_string());
        self.persist_config();
    }

    pub fn set_cinema_ru_only(&self, enabled: bool) {
        let mut sig = self.cinema_ru_only;
        sig.set(enabled);
        self.persist_config();
    }

    pub fn set_reverb_pct(&self, pct: u32) {
        let mut sig = self.reverb_pct;
        sig.set(pct.min(100));
        self.apply_dsp_to_js();
        self.persist_config();
    }

    pub fn set_audio_8d_enabled(&self, enabled: bool) {
        let mut sig = self.audio_8d_enabled;
        sig.set(enabled);
        self.apply_dsp_to_js();
        self.persist_config();
    }

    pub fn is_slowed_reverb_active(&self) -> bool {
        let rate = *self.playback_rate.read();
        let pitch = *self.preserves_pitch.read();
        let rev = *self.reverb_pct.read();
        (rate - 0.85).abs() < 0.03 && !pitch && rev >= 35
    }

    pub fn toggle_slowed_reverb_preset(&self) {
        let mut r_sig = self.playback_rate;
        let mut p_sig = self.preserves_pitch;
        let mut rev_sig = self.reverb_pct;
        if self.is_slowed_reverb_active() {
            r_sig.set(1.0);
            p_sig.set(true);
            rev_sig.set(0);
        } else {
            r_sig.set(0.85);
            p_sig.set(false);
            rev_sig.set(45);
        }
        self.apply_dsp_to_js();
        self.persist_config();
    }

    pub fn set_visualizer_mode(&self, mode: &str) {
        let clean = match mode {
            "off" | "bars" | "wave" | "pulse" => mode,
            _ => "bars",
        };
        let mut sig = self.visualizer_mode;
        sig.set(clean.to_string());
        if let Ok(m_json) = serde_json::to_string(clean) {
            let _ = document::eval(&format!("window.__spViz?.setMode({m_json})"));
        }
        self.persist_config();
    }

    pub fn set_minimize_to_tray(&self, enabled: bool) {
        let mut sig = self.minimize_to_tray;
        sig.set(enabled);
        self.persist_config();
        self.show_toast(
            if enabled {
                "Сворачивание в трей при закрытии включено (полный эффект после перезапуска)."
            } else {
                "При закрытии окно будет завершать приложение (после перезапуска)."
            },
            false,
        );
    }

    pub fn current_hotkey_bindings(&self) -> desktop_tray::HotkeyBindings {
        desktop_tray::HotkeyBindings {
            enabled: *self.global_hotkeys_enabled.read(),
            play_pause: self.hotkey_play_pause.read().clone(),
            next: self.hotkey_next.read().clone(),
            prev: self.hotkey_prev.read().clone(),
            like: self.hotkey_like.read().clone(),
            vol_up: self.hotkey_vol_up.read().clone(),
            vol_down: self.hotkey_vol_down.read().clone(),
        }
    }

    pub fn apply_hotkeys_now(&self) {
        desktop_tray::update_hotkeys(self.current_hotkey_bindings());
    }

    pub fn set_global_hotkeys_enabled(&self, enabled: bool) {
        let mut sig = self.global_hotkeys_enabled;
        sig.set(enabled);
        self.persist_config();
        self.apply_hotkeys_now();
    }

    pub fn update_hotkey_slot(&self, slot: &str, raw_spec: String) {
        let trimmed = raw_spec.trim();
        let validated = if trimmed.is_empty() {
            String::new()
        } else {
            match desktop_tray::validate_hotkey_str(trimmed) {
                Ok(norm) => norm,
                Err(e) => {
                    self.show_toast(e, true);
                    return;
                }
            }
        };
        match slot {
            "play_pause" => {
                let mut s = self.hotkey_play_pause;
                s.set(validated);
            }
            "next" => {
                let mut s = self.hotkey_next;
                s.set(validated);
            }
            "prev" => {
                let mut s = self.hotkey_prev;
                s.set(validated);
            }
            "like" => {
                let mut s = self.hotkey_like;
                s.set(validated);
            }
            "vol_up" => {
                let mut s = self.hotkey_vol_up;
                s.set(validated);
            }
            "vol_down" => {
                let mut s = self.hotkey_vol_down;
                s.set(validated);
            }
            _ => return,
        }
        self.persist_config();
        self.apply_hotkeys_now();
        self.show_toast("Глобальные хоткеи обновлены", false);
    }

    pub fn toggle_translate_lyrics(&self) {
        let mut show_sig = self.show_translated_lyrics;
        let mut tr_sig = self.translated_lyrics;
        let mut load_sig = self.translation_loading;

        if *load_sig.read() {
            return;
        }
        if *show_sig.read() {
            show_sig.set(false);
            return;
        }
        if tr_sig.read().is_some() {
            show_sig.set(true);
            return;
        }
        let Some(lyr) = self.current_lyrics.read().clone() else {
            self.show_toast("Текст песни ещё не загружен.", true);
            return;
        };
        let tid = self
            .current_track
            .read()
            .as_ref()
            .map(|t| t.id.clone())
            .unwrap_or_default();
        let play_gen_sig = self.play_gen;
        let gen = *play_gen_sig.read();
        let state = *self;

        load_sig.set(true);
        spawn_forever(async move {
            let res = lyrics_api::translate_lyrics_to_ru(&tid, &lyr).await;
            if *play_gen_sig.read() != gen {
                return;
            }
            load_sig.set(false);
            match res {
                Ok(lines) => {
                    tr_sig.set(Some(lines));
                    show_sig.set(true);
                }
                Err(e) => {
                    state.show_toast(e, true);
                }
            }
        });
    }

    pub fn set_local_files_enabled(&self, enabled: bool) {
        let mut sig = self.local_files_enabled;
        sig.set(enabled);
        self.persist_config();
        if enabled {
            self.rescan_local_files();
        }
    }

    pub fn add_local_folder(&self) {
        let mut dirs_sig = self.local_files_dirs;
        let mut en_sig = self.local_files_enabled;
        let state = *self;
        spawn_forever(async move {
            let picked = tokio::task::spawn_blocking(local_files::pick_local_folder)
                .await
                .ok()
                .flatten();
            if let Some(folder) = picked {
                let mut cur = dirs_sig.read().clone();
                if !cur.iter().any(|d| d.eq_ignore_ascii_case(&folder)) {
                    cur.push(folder);
                    dirs_sig.set(cur);
                    en_sig.set(true);
                    state.persist_config();
                    state.rescan_local_files();
                }
            }
        });
    }

    pub fn remove_local_folder(&self, idx: usize) {
        let mut dirs_sig = self.local_files_dirs;
        let mut cur = dirs_sig.read().clone();
        if idx < cur.len() {
            cur.remove(idx);
            dirs_sig.set(cur);
            self.persist_config();
            self.rescan_local_files();
        }
    }

    pub fn rescan_local_files(&self) {
        let dirs = self.local_files_dirs.read().clone();
        let mut tracks_sig = self.local_tracks;
        let mut scan_sig = self.local_scanning;
        if dirs.is_empty() {
            tracks_sig.set(Vec::new());
            scan_sig.set(false);
            return;
        }
        scan_sig.set(true);
        spawn_forever(async move {
            let found =
                tokio::task::spawn_blocking(move || local_files::scan_local_folders(&dirs))
                    .await
                    .unwrap_or_default();
            tracks_sig.set(found);
            scan_sig.set(false);
        });
    }

    pub fn open_local_files(&self, autoplay: bool) {
        let tracks = self.local_tracks.read().clone();
        self.open_playlist_view(
            "Локальные файлы".into(),
            "Плейлист • На этом ПК".into(),
            "Локальные MP3, FLAC, WAV, M4A и OGG из выбранных папок".into(),
            String::new(),
            false,
            "local_files".into(),
            tracks,
            autoplay,
        );
    }

    pub fn copy_share_card(&self, track: Track, lyric_override: Option<String>) {
        let lyric_text = lyric_override.unwrap_or_else(|| {
            if self
                .current_track
                .read()
                .as_ref()
                .map(|t| t.id == track.id)
                .unwrap_or(false)
            {
                if let Some(ref lyr) = *self.current_lyrics.read() {
                    if let Some((_, line)) = lyr.synced.iter().find(|(_, s)| !s.trim().is_empty()) {
                        return line.clone();
                    }
                    if let Some(line) = lyr.plain.lines().find(|s| !s.trim().is_empty()) {
                        return line.trim().to_string();
                    }
                }
            }
            String::new()
        });
        let payload = serde_json::json!({
            "title": track.title,
            "artist": track.artist,
            "album": track.album_name,
            "coverUrl": track.cover_url,
            "lyric": lyric_text,
            "accent": accent_color_for(&track.artist),
        });
        if let Ok(json_str) = serde_json::to_string(&payload) {
            let _ = document::eval(&format!("window.__spShareCard?.renderAndCopy({json_str})"));
        }
    }

    pub fn handle_share_card_png_data(&self, data_url: String) {
        if data_url.trim().is_empty() {
            self.show_toast("Не удалось сгенерировать карточку трека.", true);
            return;
        }
        let state = *self;
        spawn_forever(async move {
            let res = tokio::task::spawn_blocking(move || {
                share_card::copy_png_data_url_to_clipboard(&data_url)
            })
            .await
            .unwrap_or_else(|e| Err(format!("Ошибка буфера обмена: {e}")));
            match res {
                Ok(()) => state.show_toast("Карточка скопирована в буфер обмена", false),
                Err(e) => state.show_toast(e, true),
            }
        });
    }

    pub fn set_eq_enabled(&self, enabled: bool) {
        let mut sig = self.eq_enabled;
        sig.set(enabled);
        self.apply_dsp_to_js();
        self.persist_config();
    }

    pub fn set_eq_preset(&self, preset: &str) {
        let mut p_sig = self.eq_preset;
        let mut g_sig = self.eq_gains;
        let mut on_sig = self.eq_enabled;
        match preset {
            "Свой пресет" | "Custom" => {
                p_sig.set("Свой пресет".to_string());
                on_sig.set(true);
            }
            "По умолчанию (Flat)" | "Flat" => {
                p_sig.set("По умолчанию (Flat)".to_string());
                g_sig.set([0.0; 10]);
            }
            _ => {
                p_sig.set(preset.to_string());
                g_sig.set(eq_preset_gains(preset));
                on_sig.set(true);
            }
        }
        self.apply_dsp_to_js();
        self.persist_config();
    }

    pub fn set_eq_band(&self, band_idx: usize, gain_db: f32) {
        if band_idx >= 10 {
            return;
        }
        let mut g_sig = self.eq_gains;
        let mut p_sig = self.eq_preset;
        let mut on_sig = self.eq_enabled;
        let mut gains = *g_sig.read();
        gains[band_idx] = gain_db.clamp(-12.0, 12.0);
        g_sig.set(gains);
        p_sig.set("Свой пресет".to_string());
        on_sig.set(true);
        self.apply_dsp_to_js();
        self.persist_config();
    }

    pub fn set_playback_rate(&self, rate: f32) {
        let mut r_sig = self.playback_rate;
        r_sig.set(rate.clamp(0.5, 1.5));
        self.apply_dsp_to_js();
        self.persist_config();
    }

    pub fn set_preserves_pitch(&self, preserve: bool) {
        let mut p_sig = self.preserves_pitch;
        p_sig.set(preserve);
        self.apply_dsp_to_js();
        self.persist_config();
    }

    pub fn clear_loop_ab(&self) {
        let mut a = self.loop_a_sec;
        let mut b = self.loop_b_sec;
        a.set(None);
        b.set(None);
        let _ = document::eval("window.__spDeck?.setLoopAB(null, null)");
    }

    pub fn mark_loop_point(&self, is_b: bool) {
        let cmd = if is_b {
            "window.__spDeck?.captureLoopPoint('B')"
        } else {
            "window.__spDeck?.captureLoopPoint('A')"
        };
        let _ = document::eval(cmd);
    }

    pub fn set_sleep_timer_minutes(&self, mins: u64) {
        let mut st = self.sleep_timer;
        let mut rem = self.sleep_remaining_secs;
        let deadline = now_unix_secs() + mins * 60;
        st.set(SleepTimerMode::UntilUnix(deadline));
        rem.set(mins * 60);
        self.sync_auto_advance_guard();
        self.show_toast(format!("Таймер сна: {mins} мин"), false);
    }

    pub fn set_sleep_timer_end_of_track(&self) {
        let mut st = self.sleep_timer;
        let mut rem = self.sleep_remaining_secs;
        st.set(SleepTimerMode::EndOfTrack);
        rem.set(0);
        self.sync_auto_advance_guard();
        self.show_toast("Таймер сна: пауза в конце трека", false);
    }

    pub fn cancel_sleep_timer(&self) {
        let mut st = self.sleep_timer;
        let mut rem = self.sleep_remaining_secs;
        st.set(SleepTimerMode::Off);
        rem.set(0);
        self.sync_auto_advance_guard();
        self.show_toast("Таймер сна отключён", false);
    }

    /// Фича 5: Ручной выбор источника трека (топ-8 кандидатов + track_overrides.json)
    pub fn open_source_picker(&self) {
        let Some(track) = self.current_track.read().clone() else {
            return;
        };
        let mut modal = self.show_source_modal;
        let mut loading = self.source_candidates_loading;
        let mut cands = self.source_candidates;
        modal.set(true);
        loading.set(true);
        cands.set(Vec::new());
        spawn_forever(async move {
            let found = audio_source::search_audio_candidates(
                &track.artist,
                &track.title,
                track.duration_ms,
            )
            .await;
            cands.set(found);
            loading.set(false);
        });
    }

    pub fn select_audio_candidate(&self, cand: audio_source::AudioCandidate) {
        let cur_tr_opt = { self.current_track.read().clone() };
        let Some(track) = cur_tr_opt else {
            return;
        };
        self.cancel_playback_tasks();
        let mut modal = self.show_source_modal;
        let mut current_audio_source = self.current_audio_source;
        let mut current_audio_badge = self.current_audio_badge;
        let mut is_playing = self.is_playing;
        let mut is_loading_track = self.is_loading_track;
        let mut play_gen = self.play_gen;
        let mut resolve_slot = self.resolve_task;
        let state = *self;

        modal.set(false);
        let gen = { play_gen.read().wrapping_add(1) };
        play_gen.set(gen);
        is_loading_track.set(true);
        is_playing.set(false);
        media_controls::begin_bg_resolve_task();
        let tid_json = serde_json::to_string(&track.id).unwrap_or_else(|_| "\"\"".into());
        self.stop_audio_for_gen(Some(gen), &tid_json);
        self.sync_external_presence(0.0);
        self.show_toast(format!("Переключаю на: {}...", cand.title), false);

        let task = spawn_forever(async move {
            let res = tokio::time::timeout(
                std::time::Duration::from_secs(15),
                audio_source::resolve_override_candidate(&track.id, &cand),
            )
            .await;
            if { *play_gen.read() } != gen {
                return;
            }
            match res {
                Ok(Ok(sourced)) => {
                    state.refresh_cached_ids();
                    let badge = audio_source::AudioProvider::badge_label_from_str(&sourced.provider);
                    current_audio_badge.set(badge.to_string());
                    current_audio_source.set(format!("{} • Выбрано вручную", sourced.provider));
                    if state.start_audio_for_sourced(&sourced, gen, 0.0, 0, &tid_json, &track.id) {
                        state.show_toast(format!("Источник сохранён: {badge}"), false);
                        if { *state.auto_cache_audio.read() } && badge != "Офлайн" {
                            let lim = { *state.audio_cache_limit_mb.read() };
                            audio_source::spawn_background_cache(
                                track.id.clone(),
                                sourced.stream_url.clone(),
                                lim,
                            );
                        }
                    } else {
                        is_loading_track.set(false);
                        is_playing.set(false);
                        media_controls::end_bg_resolve_task();
                        state.sync_external_presence(0.0);
                        return;
                    }
                    state.preload_upcoming_track();
                    tokio::time::sleep(std::time::Duration::from_secs(9)).await;
                    if { *play_gen.read() } == gen && { *is_loading_track.read() } {
                        let Some(diag) = Self::read_audio_play_timeout_diag(gen).await else {
                            is_loading_track.set(false);
                            is_playing.set(true);
                            return;
                        };
                        if { *play_gen.read() } != gen || !{ *is_loading_track.read() } {
                            return;
                        }
                        is_loading_track.set(false);
                        is_playing.set(false);
                        media_controls::end_bg_resolve_task();
                        state.stop_audio_for_gen(Some(gen), "''");
                        state.sync_external_presence(0.0);
                        let msg = if diag.is_empty() {
                            "Таймаут запуска выбранной версии (9с, этап: audio.play).".to_string()
                        } else {
                            format!("Таймаут запуска выбранной версии (9с, {diag}).")
                        };
                        state.show_toast(msg, true);
                    }
                }
                Ok(Err(e)) => {
                    is_loading_track.set(false);
                    is_playing.set(false);
                    media_controls::end_bg_resolve_task();
                    state.stop_audio_for_gen(Some(gen), "''");
                    state.sync_external_presence(0.0);
                    state.show_toast(format!("Не удалось загрузить версию: {e}"), true);
                }
                Err(_) => {
                    is_loading_track.set(false);
                    is_playing.set(false);
                    media_controls::end_bg_resolve_task();
                    state.stop_audio_for_gen(Some(gen), "''");
                    state.sync_external_presence(0.0);
                    state.show_toast("Таймаут загрузки выбранной версии (15с).", true);
                }
            }
        });
        resolve_slot.set(task);
    }

    pub fn clear_current_source_override(&self) {
        let cur_tr_opt = { self.current_track.read().clone() };
        let Some(track) = cur_tr_opt else {
            return;
        };
        let _ = audio_source::clear_track_override(&track.id);
        self.refresh_cached_ids();
        let mut modal = self.show_source_modal;
        modal.set(false);
        let cur_idx_opt = { *self.current_idx.read() };
        if let Some(idx) = cur_idx_opt {
            self.play_from_queue(idx);
        }
        self.show_toast("Привязка источника сброшена на Авто", false);
    }

    /// Фича 6: Офлайн-кэш и скачивание треков/плейлистов в 1 клик
    pub fn refresh_cached_ids(&self) {
        let mut sig = self.cached_track_ids;
        sig.set(audio_source::list_cached_track_ids());
    }

    pub fn is_track_cached(&self, track_id: &str) -> bool {
        self.cached_track_ids.read().contains(track_id)
    }

    pub fn is_track_downloading(&self, track_id: &str) -> bool {
        self.downloading_track_ids.read().contains(track_id)
    }

    pub fn download_track(&self, track: Track) {
        if self.is_track_downloading(&track.id) {
            return;
        }
        if self.is_track_cached(&track.id) {
            audio_source::mark_track_pinned(&track.id);
            self.show_toast(format!("Закреплено офлайн (защищено от LRU): {}", track.title), false);
            return;
        }
        let mut dl_sig = self.downloading_track_ids;
        let limit_mb = *self.audio_cache_limit_mb.read();
        let state = *self;
        let mut set = dl_sig.read().clone();
        set.insert(track.id.clone());
        dl_sig.set(set);

        spawn_forever(async move {
            let res = audio_source::download_track_to_cache(
                &track.id,
                &track.artist,
                &track.title,
                track.duration_ms,
                limit_mb,
            )
            .await;
            let mut set = dl_sig.read().clone();
            set.remove(&track.id);
            dl_sig.set(set);
            state.refresh_cached_ids();
            match res {
                Ok(_) => state.show_toast(format!("Сохранено офлайн: {}", track.title), false),
                Err(e) => state.show_toast(format!("Ошибка скачивания: {e}"), true),
            }
        });
    }

    pub fn download_tracks_batch(&self, tracks: Vec<Track>) {
        let mut pinned_existing = 0usize;
        let mut uncached: Vec<Track> = Vec::new();
        for t in tracks {
            if t.id.is_empty() {
                continue;
            }
            if self.is_track_cached(&t.id) {
                audio_source::mark_track_pinned(&t.id);
                pinned_existing += 1;
            } else {
                uncached.push(t);
            }
        }
        if uncached.is_empty() {
            if pinned_existing > 0 {
                self.show_toast(
                    format!("Все {pinned_existing} треков закреплены офлайн (защищены от LRU)"),
                    false,
                );
            } else {
                self.show_toast("Все треки уже сохранены офлайн", false);
            }
            return;
        }
        let total = uncached.len();
        let limit_mb = *self.audio_cache_limit_mb.read();
        let mut dl_sig = self.downloading_track_ids;
        let state = *self;
        self.show_toast(format!("Скачивание {total} треков в офлайн-кэш..."), false);

        spawn_forever(async move {
            let mut ok_count = 0usize;
            for tr in uncached {
                let mut set = dl_sig.read().clone();
                set.insert(tr.id.clone());
                dl_sig.set(set);

                if audio_source::download_track_to_cache(
                    &tr.id,
                    &tr.artist,
                    &tr.title,
                    tr.duration_ms,
                    limit_mb,
                )
                .await
                .is_ok()
                {
                    ok_count += 1;
                }

                let mut set = dl_sig.read().clone();
                set.remove(&tr.id);
                dl_sig.set(set);
                state.refresh_cached_ids();
            }
            state.show_toast(
                format!("Офлайн-загрузка завершена: {ok_count} / {total}"),
                false,
            );
        });
    }

    pub fn set_audio_cache_limit_mb(&self, limit_mb: u64) {
        let mut sig = self.audio_cache_limit_mb;
        let clamped = limit_mb.clamp(128, 32768);
        sig.set(clamped);
        self.persist_config();
        audio_source::enforce_cache_lru(clamped);
        self.refresh_cached_ids();
    }

    pub fn set_auto_cache_audio(&self, enabled: bool) {
        let mut sig = self.auto_cache_audio;
        sig.set(enabled);
        self.persist_config();
    }

    pub fn clear_audio_cache(&self) {
        match audio_source::clear_audio_cache() {
            Ok(_) => {
                self.refresh_cached_ids();
                self.show_toast("Аудиокэш очищен", false);
            }
            Err(e) => self.show_toast(format!("Ошибка очистки кэша: {e}"), true),
        }
    }

    pub fn remove_from_queue_by_id(&self, track_id: &str) {
        let clean = track_id.trim();
        if clean.is_empty() {
            return;
        }
        let pos_opt = { self.queue.read().iter().position(|t| t.id == clean) };
        if let Some(pos) = pos_opt {
            self.remove_from_queue(pos);
        }
    }

    pub fn remove_from_queue(&self, idx: usize) {
        let mut q_sig = self.queue;
        let mut cur_sig = self.current_idx;
        let mut q = { q_sig.read().clone() };
        if idx >= q.len() {
            return;
        }
        q.remove(idx);
        let cur_opt = { *cur_sig.read() };
        if let Some(cur) = cur_opt {
            if idx < cur {
                cur_sig.set(Some(cur.saturating_sub(1)));
            }
        }
        q_sig.set(q);
        self.preload_upcoming_track();
    }

    pub fn push_recent(&self, item: RecentItem) {
        let mut sig = self.recent_items;
        let key = item.dedup_key();
        let mut list = sig.read().clone();
        list.retain(|x| x.dedup_key() != key);
        list.insert(0, item);
        list.truncate(16);
        sig.set(list);
    }

    /// Полный сброс UI-состояния в памяти при смене платформы или выходе из аккаунта:
    /// останавливает звук и обе деки, отменяет фоновые задачи, очищает медиатеку, очередь, поиск и экраны.
    pub fn reset_provider_state(&self) {
        self.cancel_playback_tasks();
        Self::cancel_task_slot(self.sync_task);

        let mut provider_gen = self.provider_gen;
        let mut play_gen = self.play_gen;
        let mut artist_gen = self.artist_gen;
        let mut album_gen = self.album_gen;
        let mut toast_gen = self.toast_gen;
        let next_pgen = { provider_gen.read().wrapping_add(1) };
        let next_play = { play_gen.read().wrapping_add(1) };
        let next_art = { artist_gen.read().wrapping_add(1) };
        let next_alb = { album_gen.read().wrapping_add(1) };
        let next_toast = { toast_gen.read().wrapping_add(1) };
        provider_gen.set(next_pgen);
        play_gen.set(next_play);
        artist_gen.set(next_art);
        album_gen.set(next_alb);
        toast_gen.set(next_toast);

        // Останавливаем воспроизведение и полностью сбрасываем плеер + Discord RPC / SMTC
        #[cfg(target_os = "ios")]
        crate::ios_audio_engine::stop();
        let _ = document::eval("window.__spDeck?.stopAndReset()");
        discord_rpc::clear();
        media_controls::set_stopped();

        let mut token = self.token;
        let mut user_name = self.user_name;
        let mut is_playing = self.is_playing;
        let mut is_loading_track = self.is_loading_track;
        let mut preloaded_next_track_id = self.preloaded_next_track_id;
        let mut current_track = self.current_track;
        let mut current_idx = self.current_idx;
        let mut shuffle_enabled = self.shuffle_enabled;
        let mut original_queue = self.original_queue;
        let mut queue = self.queue;
        let mut queue_title = self.queue_title;
        let mut queue_subtitle = self.queue_subtitle;
        let mut queue_description = self.queue_description;
        let mut queue_cover = self.queue_cover;
        let mut queue_is_liked = self.queue_is_liked;
        let mut active_playlist_id = self.active_playlist_id;
        let mut playlist_filter = self.playlist_filter;

        let mut made_for_you = self.made_for_you;
        let mut new_releases = self.new_releases;
        let mut liked_cache = self.liked_cache;
        let mut liked_ids = self.liked_ids;
        let mut playlists = self.playlists;
        let mut saved_albums = self.saved_albums;
        let mut recent_tracks = self.recent_tracks;
        let mut recent_items = self.recent_items;

        let mut search_query = self.search_query;
        let mut search_loading = self.search_loading;
        let mut search_tracks = self.search_tracks;
        let mut search_catalog = self.search_catalog;
        let mut search_unreleased = self.search_unreleased;
        let mut search_unreleased_loading = self.search_unreleased_loading;

        let mut artist_state = self.artist_state;
        let mut last_artist_req = self.last_artist_req;
        let mut artist_unreleased = self.artist_unreleased;
        let mut artist_unreleased_for = self.artist_unreleased_for;
        let mut followed_artists = self.followed_artists;
        let mut current_artist_summary = self.current_artist_summary;

        let mut album_state = self.album_state;
        let mut last_album_req = self.last_album_req;

        let mut current_audio_source = self.current_audio_source;
        let mut current_audio_badge = self.current_audio_badge;
        let mut next_preloaded_badge = self.next_preloaded_badge;
        let mut current_matched_id = self.current_matched_id;
        let mut current_lyrics = self.current_lyrics;
        let mut lyrics_loading = self.lyrics_loading;
        let mut translated_lyrics = self.translated_lyrics;
        let mut show_translated_lyrics = self.show_translated_lyrics;
        let mut translation_loading = self.translation_loading;
        let mut current_clip = self.current_clip;
        let mut clip_loading = self.clip_loading;
        let mut lyrics_fullscreen = self.lyrics_fullscreen;

        let mut nav_history = self.nav_history;
        let mut nav_pos = self.nav_pos;
        let mut show_profile_menu = self.show_profile_menu;
        let mut show_search_dropdown = self.show_search_dropdown;
        let mut show_mobile_now_playing = self.show_mobile_now_playing;
        let mut context_menu = self.context_menu;
        let mut status = self.status;
        let mut is_err = self.is_err;

        token.set(None);
        user_name.set(None);
        is_playing.set(false);
        is_loading_track.set(false);
        preloaded_next_track_id.set(String::new());
        current_track.set(None);
        current_idx.set(None);
        shuffle_enabled.set(false);
        original_queue.set(Vec::new());
        queue.set(Vec::new());
        queue_title.set("Моя волна".into());
        queue_subtitle.set("ПЛЕЙЛИСТ".into());
        queue_description.set(String::new());
        queue_cover.set(String::new());
        queue_is_liked.set(false);
        active_playlist_id.set(String::new());
        playlist_filter.set(String::new());

        made_for_you.set(Vec::new());
        new_releases.set(Vec::new());
        liked_cache.set(Vec::new());
        liked_ids.set(HashSet::new());
        playlists.set(Vec::new());
        saved_albums.set(Vec::new());
        recent_tracks.set(Vec::new());
        recent_items.set(Vec::new());

        search_query.set(String::new());
        search_loading.set(false);
        search_tracks.set(Vec::new());
        search_catalog.set(PublicSearchCatalog::default());
        search_unreleased.set(Vec::new());
        search_unreleased_loading.set(false);

        artist_state.set(LoadState::Idle);
        last_artist_req.set((String::new(), None));
        artist_unreleased.set(LoadState::Idle);
        artist_unreleased_for.set(String::new());
        followed_artists.set(HashSet::new());
        current_artist_summary.set(None);

        album_state.set(LoadState::Idle);
        last_album_req.set(None);

        current_audio_source.set(String::new());
        current_audio_badge.set(String::new());
        next_preloaded_badge.set(String::new());
        current_matched_id.set(String::new());
        current_lyrics.set(None);
        lyrics_loading.set(false);
        translated_lyrics.set(None);
        show_translated_lyrics.set(false);
        translation_loading.set(false);
        current_clip.set(None);
        clip_loading.set(false);
        lyrics_fullscreen.set(false);

        nav_history.set(vec![Page::Home]);
        nav_pos.set(0);
        show_profile_menu.set(false);
        show_search_dropdown.set(false);
        show_mobile_now_playing.set(false);
        context_menu.set(None);
        status.set(String::new());
        is_err.set(false);
    }

    /// Выход строго из текущего провайдера с полным сбросом UI-состояния.
    pub fn logout_active_provider(&self) {
        let prov = *self.active_provider.read();
        match prov {
            ActiveProvider::Spotify => {
                auth::clear_session();
                webapi::clear_web_session();
                auth::clear_provider_library_cache(ActiveProvider::Spotify);
            }
            ActiveProvider::Yandex => {
                yandex::clear_session();
                auth::clear_provider_library_cache(ActiveProvider::Yandex);
            }
        }
        self.reset_provider_state();
        let mut modal = self.show_login_modal;
        modal.set(true);
    }

    /// Чистое переключение платформы (Spotify ↔ Яндекс Музыка):
    /// полностью очищает состояние старого провайдера и загружает данные строго из нового.
    pub fn switch_provider(&self, target: ActiveProvider) {
        self.reset_provider_state();
        let mut ap = self.active_provider;
        ap.set(target);
        self.persist_config();
        self.restore_provider_session(target, true);
    }

    /// Переключение вкладки платформы прямо внутри окна входа (с полным сбросом старого состояния).
    pub fn select_provider_in_modal(&self, target: ActiveProvider) {
        if *self.active_provider.read() == target {
            return;
        }
        self.reset_provider_state();
        let mut ap = self.active_provider;
        ap.set(target);
        self.persist_config();
        let mut modal = self.show_login_modal;
        modal.set(true);
    }

    /// Восстанавливает сессию и локальный кэш медиатеки СТРОГО для выбранного провайдера.
    pub fn restore_provider_session(&self, target: ActiveProvider, open_login_if_missing: bool) {
        let mut token = self.token;
        let mut status = self.status;
        let mut is_err = self.is_err;
        let mut user_name = self.user_name;
        let mut show_login_boot = self.show_login_modal;
        let mut playlists = self.playlists;
        let mut liked_cache = self.liked_cache;
        let mut liked_ids = self.liked_ids;
        let mut made_for_you = self.made_for_you;
        let mut new_releases = self.new_releases;
        let mut saved_albums = self.saved_albums;
        let provider_gen = self.provider_gen;
        let pgen = *provider_gen.read();
        let state = *self;

        spawn_forever(async move {
            match target {
                ActiveProvider::Spotify => {
                    if let Some(saved_web) = webapi::load_saved_web_session() {
                        eprintln!("[SpotiRust][session] Восстанавливаю сессию Spotify (web)...");
                        match webapi::profile_name(&saved_web).await {
                            Some(name) => {
                                if *provider_gen.read() != pgen {
                                    return;
                                }
                                if let Some(cached) =
                                    auth::load_provider_library_cache(ActiveProvider::Spotify)
                                {
                                    playlists.set(cached.playlists);
                                    made_for_you.set(cached.made_for_you);
                                    saved_albums.set(cached.new_releases.clone());
                                    new_releases.set(cached.new_releases);
                                    let ids: HashSet<String> =
                                        cached.liked_tracks.iter().map(|t| t.id.clone()).collect();
                                    liked_ids.set(ids);
                                    liked_cache.set(cached.liked_tracks);
                                }
                                let sess = library::Session::Web(saved_web);
                                user_name.set(Some(name));
                                token.set(Some(sess.clone()));
                                show_login_boot.set(false);
                                state.sync_all(sess);
                                return;
                            }
                            None => {
                                webapi::clear_web_session();
                            }
                        }
                    }
                    if let Some(saved) = auth::load_saved_session() {
                        eprintln!("[SpotiRust][session] Восстанавливаю сессию Spotify (OAuth)...");
                        match auth::ensure_valid_session(saved).await {
                            Ok(valid) => {
                                if *provider_gen.read() != pgen {
                                    return;
                                }
                                if let Some(cached) =
                                    auth::load_provider_library_cache(ActiveProvider::Spotify)
                                {
                                    playlists.set(cached.playlists);
                                    made_for_you.set(cached.made_for_you);
                                    saved_albums.set(cached.new_releases.clone());
                                    new_releases.set(cached.new_releases);
                                    let ids: HashSet<String> =
                                        cached.liked_tracks.iter().map(|t| t.id.clone()).collect();
                                    liked_ids.set(ids);
                                    liked_cache.set(cached.liked_tracks);
                                }
                                let sess = library::Session::OAuth(valid);
                                token.set(Some(sess.clone()));
                                show_login_boot.set(false);
                                state.sync_all(sess);
                                return;
                            }
                            Err(e) => {
                                if *provider_gen.read() != pgen {
                                    return;
                                }
                                eprintln!("[SpotiRust][session] Spotify OAuth restore error: {e}");
                            }
                        }
                    }
                }
                ActiveProvider::Yandex => {
                    if let Some(saved_ym) = yandex::load_saved_session() {
                        eprintln!("[SpotiRust][session] Восстанавливаю сессию Яндекс Музыки...");
                        match yandex::verify_token(&saved_ym.access_token).await {
                            Ok(valid) => {
                                if *provider_gen.read() != pgen {
                                    return;
                                }
                                yandex::save_session(&valid);
                                if let Some(cached) =
                                    auth::load_provider_library_cache(ActiveProvider::Yandex)
                                {
                                    playlists.set(cached.playlists);
                                    made_for_you.set(cached.made_for_you);
                                    saved_albums.set(cached.new_releases.clone());
                                    new_releases.set(cached.new_releases);
                                    let ids: HashSet<String> =
                                        cached.liked_tracks.iter().map(|t| t.id.clone()).collect();
                                    liked_ids.set(ids);
                                    liked_cache.set(cached.liked_tracks);
                                }
                                user_name.set(Some(valid.display_name.clone()));
                                let sess = library::Session::Yandex(valid);
                                token.set(Some(sess.clone()));
                                show_login_boot.set(false);
                                state.sync_all(sess);
                                return;
                            }
                            Err(_) => {
                                yandex::clear_session();
                            }
                        }
                    }
                }
            }

            if *provider_gen.read() != pgen {
                return;
            }
            if open_login_if_missing {
                status.set(String::new());
                is_err.set(false);
                show_login_boot.set(true);
            }
        });
    }

    /// Одноразовый РУЧНОЙ перенос треков из кэша/аккаунта Яндекс Музыки в локальный список Spotify.
    /// Никогда не вызывается автоматически — только по явному нажатию кнопки в Настройках.
    pub fn manual_transfer_yandex_to_spotify(&self) {
        if *self.active_provider.read() != ActiveProvider::Spotify {
            self.show_toast("Переключись на Spotify, чтобы перенести треки из Яндекс Музыки.", true);
            return;
        }
        let Some(tok) = self.token.read().clone() else {
            self.show_toast("Сначала войди в аккаунт Spotify.", true);
            return;
        };
        if tok.provider() != ActiveProvider::Spotify {
            return;
        }

        let mut liked_cache = self.liked_cache;
        let mut liked_ids = self.liked_ids;
        let mut status = self.status;
        let mut is_err = self.is_err;
        let provider_gen = self.provider_gen;
        let pgen = *provider_gen.read();
        let state = *self;

        is_err.set(false);
        status.set("Читаю сохранённые треки Яндекс Музыки для одноразового переноса...".into());
        spawn_forever(async move {
            let mut ym_tracks = auth::load_provider_library_cache(ActiveProvider::Yandex)
                .map(|c| c.liked_tracks)
                .unwrap_or_default();
            if ym_tracks.is_empty() {
                if let Some(ys) = yandex::load_saved_session() {
                    if let Ok(live) = yandex::get_all_liked_tracks(&ys, |_, _| {}).await {
                        ym_tracks = live;
                    }
                }
            }
            if ym_tracks.is_empty() {
                state.show_toast(
                    "Не найдено треков Яндекс Музыки (сначала войди в Яндекс Музыку хотя бы один раз).",
                    true,
                );
                return;
            }

            let existing_ids = { liked_ids.read().clone() };
            let mut transferred: Vec<Track> = Vec::new();
            let total = ym_tracks.len().min(60);
            for (i, yt) in ym_tracks.into_iter().take(total).enumerate() {
                if *provider_gen.read() != pgen {
                    return;
                }
                status.set(format!("Перенос в Spotify: {}/{} ({})...", i + 1, total, yt.title));
                let q = format!("{} {}", yt.artist, yt.title);
                if let Ok(sr) = library::search_all(&q, &tok).await {
                    if let Some(best) = sr.tracks.into_iter().next() {
                        if !existing_ids.contains(&best.id)
                            && !transferred.iter().any(|x| x.id == best.id)
                        {
                            transferred.push(best);
                        }
                    }
                }
            }

            if *provider_gen.read() != pgen {
                return;
            }
            if transferred.is_empty() {
                state.show_toast("Новых треков для переноса не нашлось.", false);
                return;
            }

            let count = transferred.len();
            let mut local = auth::load_provider_local_likes(ActiveProvider::Spotify);
            let mut ids = { liked_ids.read().clone() };
            let mut list = { liked_cache.read().clone() };
            for tr in transferred.into_iter().rev() {
                if ids.insert(tr.id.clone()) {
                    list.insert(0, tr.clone());
                    local.retain(|x| x.id != tr.id);
                    local.insert(0, tr);
                }
            }
            auth::save_provider_local_likes(ActiveProvider::Spotify, &local);
            liked_ids.set(ids);
            liked_cache.set(list);
            state.show_toast(
                format!("Перенесено {count} треков из Яндекс Музыки в Spotify!"),
                false,
            );
        });
    }

    pub fn sync_all(&self, tok: library::Session) {
        let prov = tok.provider();
        if *self.active_provider.read() != prov {
            return;
        }
        Self::cancel_task_slot(self.sync_task);

        let mut is_err = self.is_err;
        let mut status = self.status;
        let mut user_name = self.user_name;
        let mut playlists = self.playlists;
        let mut new_releases = self.new_releases;
        let mut saved_albums = self.saved_albums;
        let mut made_for_you = self.made_for_you;
        let mut liked_cache = self.liked_cache;
        let mut liked_ids = self.liked_ids;
        let mut sync_slot = self.sync_task;
        let provider_gen = self.provider_gen;
        let pgen = *provider_gen.read();
        let prov_label = prov.display_name();

        // Stale-While-Revalidate (0 мс): мгновенно гидрируем UI из дискового кэша провайдера,
        // а свежие данные догружаем в фоне параллельно через `tokio::join!`
        let had_warm_cache = if let Some(cached) = auth::load_provider_library_cache(prov) {
            let has_any = !cached.playlists.is_empty()
                || !cached.liked_tracks.is_empty()
                || !cached.made_for_you.is_empty()
                || !cached.new_releases.is_empty();
            if has_any {
                if playlists.read().is_empty() && !cached.playlists.is_empty() {
                    playlists.set(cached.playlists);
                }
                if new_releases.read().is_empty() && !cached.new_releases.is_empty() {
                    saved_albums.set(cached.new_releases.clone());
                    new_releases.set(cached.new_releases);
                }
                if made_for_you.read().is_empty() && !cached.made_for_you.is_empty() {
                    made_for_you.set(cached.made_for_you);
                }
                if liked_cache.read().is_empty() && !cached.liked_tracks.is_empty() {
                    let ids: HashSet<String> = cached.liked_tracks.iter().map(|t| t.id.clone()).collect();
                    liked_ids.set(ids);
                    liked_cache.set(cached.liked_tracks);
                }
            }
            has_any
        } else {
            false
        };

        let task = spawn_forever(async move {
            eprintln!("[SpotiRust][sync] Синхронизирую медиатеку {prov_label}...");

            let liked_label = if prov == ActiveProvider::Yandex {
                "Мне нравится"
            } else {
                "Любимых треков"
            };

            // Все 5 независимых запросов медиатеки летят ОДНОВРЕМЕННО через tokio::join!
            let (prof_name, pls_res, rel_res, loaded_mixes, liked_res) = tokio::join!(
                library::get_profile_name(&tok),
                library::get_all_user_playlists(&tok),
                library::get_new_releases(&tok),
                library::get_made_for_you_mixes(&tok),
                library::get_all_liked_tracks(&tok, |loaded, total| {
                    if *provider_gen.read() == pgen {
                        eprintln!("[SpotiRust][sync] {liked_label}: {loaded}/{total}");
                    }
                })
            );

            if *provider_gen.read() != pgen {
                return;
            }

            if let Some(name) = prof_name {
                if user_name.read().as_deref() != Some(name.as_str()) {
                    user_name.set(Some(name));
                }
            }

            let loaded_pls = match pls_res {
                Ok(pls) => {
                    if *playlists.read() != pls {
                        playlists.set(pls.clone());
                    }
                    pls
                }
                Err(_) => playlists.read().clone(),
            };

            let loaded_rel = match rel_res {
                Ok(rel) => {
                    if *new_releases.read() != rel {
                        saved_albums.set(rel.clone());
                        new_releases.set(rel.clone());
                    }
                    rel
                }
                Err(_) => new_releases.read().clone(),
            };

            if !loaded_mixes.is_empty() && *made_for_you.read() != loaded_mixes {
                made_for_you.set(loaded_mixes.clone());
            }

            match liked_res {
                Ok(mut all_liked) => {
                    // Подмешиваем ТОЛЬКО локальные лайки того же самого провайдера (из его подпапки!)
                    let mut ids: HashSet<String> = all_liked.iter().map(|t| t.id.clone()).collect();
                    let local_likes = auth::load_provider_local_likes(prov);
                    for lt in local_likes.into_iter().rev() {
                        let belongs_to_prov = match prov {
                            ActiveProvider::Yandex => yandex::is_ym_id(&lt.id),
                            ActiveProvider::Spotify => !yandex::is_ym_id(&lt.id),
                        };
                        if belongs_to_prov && ids.insert(lt.id.clone()) {
                            all_liked.insert(0, lt);
                        }
                    }

                    let cache_snapshot = auth::CachedProviderLibrary {
                        playlists: loaded_pls,
                        liked_tracks: all_liked.clone(),
                        made_for_you: if loaded_mixes.is_empty() {
                            made_for_you.read().clone()
                        } else {
                            loaded_mixes
                        },
                        new_releases: loaded_rel,
                    };
                    tokio::task::spawn_blocking(move || {
                        auth::save_provider_library_cache(prov, &cache_snapshot);
                    });

                    if *liked_cache.read() != all_liked {
                        liked_ids.set(ids);
                        liked_cache.set(all_liked);
                    }
                }
                Err(e) => {
                    eprintln!("[SpotiRust][sync] Ошибка загрузки треков: {e}");
                    if !had_warm_cache {
                        is_err.set(true);
                        status.set(format!("Ошибка загрузки треков: {e}"));
                    }
                }
            }
        });
        sync_slot.set(task);
    }

    async fn read_audio_play_timeout_diag(gen: u64) -> Option<String> {
        #[cfg(target_os = "ios")]
        {
            let _ = gen;
            return Some("AVQueuePlayer timeout".to_string());
        }
        #[cfg(not(target_os = "ios"))]
        {
            let js = format!("return window.__spDeck?.getAudioTimeoutDiag?.({gen}) || '';");
            match tokio::time::timeout(std::time::Duration::from_millis(600), document::eval(&js)).await
            {
                Ok(Ok(val)) => {
                    let s = val.as_str().unwrap_or("").trim().to_string();
                    if s == "PLAYING" {
                        None
                    } else {
                        Some(s)
                    }
                }
                _ => Some(String::new()),
            }
        }
    }

    pub fn pause_audio(&self) {
        #[cfg(target_os = "ios")]
        {
            crate::ios_audio_engine::pause();
            let _ = document::eval("window.__spDeck?.syncNativePlayState?.(false)");
        }
        #[cfg(not(target_os = "ios"))]
        {
            let _ = document::eval("window.__spDeck?.pause()");
        }
    }

    pub fn stop_audio_for_gen(&self, gen: Option<u64>, tid_json: &str) {
        #[cfg(target_os = "ios")]
        {
            let _ = (gen, tid_json);
            crate::ios_audio_engine::stop();
            let _ = document::eval("window.__spDeck?.syncNativeProgress?.(0, 0, false)");
        }
        #[cfg(not(target_os = "ios"))]
        {
            let gen_js = gen.map(|g| g.to_string()).unwrap_or_else(|| "null".into());
            let _ = document::eval(&format!("window.__spDeck?.stopAll({gen_js}, {tid_json})"));
        }
    }

    pub fn start_audio_for_sourced(
        &self,
        sourced: &audio_source::SourcedTrack,
        gen: u64,
        resume_sec: f64,
        resolve_ms: u64,
        tid_json: &str,
        track_id: &str,
    ) -> bool {
        #[cfg(target_os = "ios")]
        {
            let _ = (resolve_ms, tid_json);
            let dur = sourced.duration_sec as f64;
            let album = self
                .current_track
                .read()
                .as_ref()
                .map(|t| t.album_name.clone())
                .unwrap_or_default();
            crate::ios_audio_engine::play_track(
                sourced.stream_url.clone(),
                gen,
                track_id.to_string(),
                album,
                dur,
                resume_sec,
            );
            let _ = document::eval(&format!(
                "window.__spDeck?.syncNativeProgress?.({resume_sec:.2}, {dur:.2}, false)"
            ));
            true
        }
        #[cfg(not(target_os = "ios"))]
        {
            let _ = track_id;
            if let Ok(sjson) = serde_json::to_string(sourced) {
                let _ = document::eval(&format!(
                    "window.__spDeck?.playNow({sjson}, {gen}, {resume_sec:.1}, {resolve_ms}, {tid_json})"
                ));
                true
            } else {
                false
            }
        }
    }

    pub fn clear_audio_preload(&self) {
        #[cfg(target_os = "ios")]
        {
            crate::ios_audio_engine::clear_preload();
        }
        #[cfg(not(target_os = "ios"))]
        {
            let _ = document::eval("window.__spDeck?.clearPreload()");
        }
    }

    pub fn preload_next_audio(
        &self,
        sourced: &audio_source::SourcedTrack,
        gen: u64,
        track_id: &str,
        album_name: &str,
    ) {
        #[cfg(target_os = "ios")]
        {
            let _ = gen;
            crate::ios_audio_engine::preload_next(
                sourced.stream_url.clone(),
                track_id.to_string(),
                album_name.to_string(),
                sourced.duration_sec as f64,
            );
        }
        #[cfg(not(target_os = "ios"))]
        {
            let _ = album_name;
            if let (Ok(njson), Ok(tid_json)) = (
                serde_json::to_string(sourced),
                serde_json::to_string(track_id),
            ) {
                let _ = document::eval(&format!(
                    "window.__spDeck?.preloadNext({njson}, {gen}, {tid_json})"
                ));
            }
        }
    }

    pub fn seek_pct(&self, pct: f64) {
        #[cfg(target_os = "ios")]
        {
            let dur = self
                .current_track
                .read()
                .as_ref()
                .map(|t| (t.duration_ms as f64) / 1000.0)
                .unwrap_or(0.0);
            if dur > 0.0 {
                let target = (pct.clamp(0.0, 100.0) / 100.0) * dur;
                crate::ios_audio_engine::seek(target);
                let playing = if *self.is_playing.read() { "true" } else { "false" };
                let _ = document::eval(&format!(
                    "window.__spDeck?.syncNativeProgress?.({target:.3}, {dur:.2}, {playing})"
                ));
            }
        }
        #[cfg(not(target_os = "ios"))]
        {
            let _ = document::eval(&format!("window.__spDeck?.seek({pct})"));
        }
    }

    pub fn seek_to_sec(&self, sec: f64, line_idx: Option<usize>) {
        #[cfg(target_os = "ios")]
        {
            let target = sec.max(0.0);
            crate::ios_audio_engine::seek(target);
            let dur = self
                .current_track
                .read()
                .as_ref()
                .map(|t| (t.duration_ms as f64) / 1000.0)
                .unwrap_or(0.0);
            let playing = if *self.is_playing.read() { "true" } else { "false" };
            let line_js = line_idx
                .map(|i| i.to_string())
                .unwrap_or_else(|| "undefined".into());
            let _ = document::eval(&format!(
                "window.__spDeck?.syncNativeProgress?.({target:.3}, {dur:.2}, {playing}, {line_js})"
            ));
        }
        #[cfg(not(target_os = "ios"))]
        {
            if let Some(idx) = line_idx {
                let _ = document::eval(&format!("window.__spDeck?.seekToSec({sec:.3}, {idx})"));
            } else {
                let _ = document::eval(&format!("window.__spDeck?.seekToSec({sec:.3})"));
            }
        }
    }

    /// Обработка аппаратного бесшовного перехода (`AVQueuePlayer` `AVPlayerActionAtItemEndAdvance`) на iOS:
    /// мгновенно синхронизирует индекс очереди, UI, метаданные и сразу предзагружает `idx + 1` в `AVQueuePlayer`.
    #[allow(dead_code)]
    pub fn on_native_gapless_advance(&self, next_gen: u64, swapped_tid: String) {
        let mut current_idx = self.current_idx;
        let mut current_track = self.current_track;
        let mut current_artist_summary = self.current_artist_summary;
        let mut current_lyrics = self.current_lyrics;
        let mut lyrics_loading = self.lyrics_loading;
        let mut current_clip = self.current_clip;
        let mut clip_loading = self.clip_loading;
        let mut recent_tracks = self.recent_tracks;
        let mut badge_sig = self.current_audio_badge;
        let mut next_badge_sig = self.next_preloaded_badge;
        let mut preloaded_id_sig = self.preloaded_next_track_id;
        let mut retry_cnt = self.audio_retry_count;
        let mut failed_provs = self.audio_failed_providers;
        let mut failed_ids = self.audio_failed_ids;
        let mut meta_slot = self.metadata_task;
        let mut play_gen_mut = self.play_gen;
        let mut is_playing_sig = self.is_playing;
        let mut is_loading_sig = self.is_loading_track;
        let queue = self.queue;

        let cur_opt = { *current_idx.read() };
        let cur_gen = { *play_gen_mut.read() };
        let gen = next_gen.max(cur_gen);
        if gen != cur_gen {
            play_gen_mut.set(gen);
        }

        let target_opt = {
            let q = queue.read();
            if !swapped_tid.is_empty() {
                if let Some(idx) = cur_opt {
                    if q.get(idx + 1).map(|t| t.id.as_str()) == Some(swapped_tid.as_str()) {
                        q.get(idx + 1).cloned().map(|t| (idx + 1, t))
                    } else {
                        q.iter()
                            .position(|t| t.id == swapped_tid)
                            .and_then(|p| q.get(p).cloned().map(|t| (p, t)))
                    }
                } else {
                    q.iter()
                        .position(|t| t.id == swapped_tid)
                        .and_then(|p| q.get(p).cloned().map(|t| (p, t)))
                }
            } else {
                cur_opt.and_then(|idx| q.get(idx + 1).cloned().map(|t| (idx + 1, t)))
            }
        };
        let Some((next_idx, next_tr)) = target_opt else {
            preloaded_id_sig.set(String::new());
            return;
        };

        let preloaded_badge = { next_badge_sig.read().clone() };
        self.clear_loop_ab();
        retry_cnt.set(0);
        failed_provs.set(Vec::new());
        failed_ids.set(Vec::new());
        preloaded_id_sig.set(String::new());
        current_idx.set(Some(next_idx));
        current_track.set(Some(next_tr.clone()));
        is_playing_sig.set(true);
        is_loading_sig.set(false);
        current_lyrics.set(None);
        lyrics_loading.set(true);
        current_clip.set(None);
        clip_loading.set(false);

        let next_badge = if !preloaded_badge.is_empty() {
            preloaded_badge
        } else if self.is_track_cached(&next_tr.id) {
            "Офлайн".to_string()
        } else {
            "Авто".to_string()
        };
        badge_sig.set(next_badge);
        next_badge_sig.set(String::new());

        let dur = (next_tr.duration_ms as f64) / 1000.0;
        let _ = document::eval(&format!(
            "window.__spDeck?.syncNativeProgress?.(0, {dur:.2}, true)"
        ));

        let dyn_on = { *self.dynamic_theme_enabled.read() };
        self.apply_dynamic_theme_js(dyn_on, &next_tr.cover_url);
        self.sync_external_presence(0.0);
        if *self.bg_clip_ui_enabled.read() {
            self.load_current_clip();
        }

        let mut rec = { recent_tracks.read().clone() };
        rec.retain(|t| t.id != next_tr.id);
        rec.insert(0, next_tr.clone());
        rec.truncate(20);
        recent_tracks.set(rec);

        let next_art = next_tr.artist.clone();
        let next_art_id = if artist_api::is_valid_spotify_id(&next_tr.artist_id) {
            Some(next_tr.artist_id.clone())
        } else {
            let liked_snap = { self.liked_cache.read().clone() };
            let q_snap = { queue.read().clone() };
            build_artist_id_map(&liked_snap, &q_snap)
                .get(&artist_api::primary_artist_name(&next_tr.artist).to_lowercase())
                .cloned()
        };

        let prev_meta = { *meta_slot.read() };
        meta_slot.set(None);
        if let Some(t) = prev_meta {
            t.cancel();
        }
        let lyr_tid = next_tr.id.clone();
        let lyr_art = next_tr.artist.clone();
        let lyr_title = next_tr.title.clone();
        let lyr_dur = next_tr.duration_ms / 1000;
        let play_gen_sig = self.play_gen;
        let meta_task = spawn_forever(async move {
            let (sum, lyr) = tokio::join!(
                artist_api::fetch_artist_summary(&next_art, next_art_id.as_deref()),
                lyrics_api::fetch_lyrics_for_track(&lyr_tid, &lyr_art, &lyr_title, lyr_dur),
            );
            if { *play_gen_sig.read() } == gen {
                current_artist_summary.set(sum);
                current_lyrics.set(lyr);
                lyrics_loading.set(false);
            }
        });
        meta_slot.set(meta_task);

        self.preload_upcoming_track();
    }

    /// Обработка ошибки `AVPlayerItemStatusFailed` / `AVPlayerItemFailedToPlayToEndTime` от `AVQueuePlayer` на iOS.
    #[allow(dead_code)]
    pub fn on_native_av_error(&self, ev_gen: u64, message: String) {
        let cur_gen = { *self.play_gen.read() };
        if ev_gen != 0 && ev_gen != cur_gen {
            return;
        }
        let attempt = { *self.audio_retry_count.read() };
        if attempt < 2 {
            eprintln!("[AVQueue][fallback] gen={ev_gen} attempt={attempt} err={message}");
            self.handle_audio_playback_error(2, ev_gen, 0.0);
            return;
        }
        let mut p = self.is_playing;
        let mut l = self.is_loading_track;
        p.set(false);
        l.set(false);
        #[cfg(target_os = "ios")]
        crate::ios_audio_engine::stop();
        #[cfg(not(target_os = "ios"))]
        media_controls::av_stop();
        media_controls::end_bg_resolve_task();
        self.sync_external_presence(0.0);
        let msg = if message.trim().is_empty() {
            "Не удалось воспроизвести трек (AVPlayer).".to_string()
        } else {
            format!("Ошибка аудио: {}", message.trim())
        };
        self.show_toast(msg, true);
    }

    pub fn play_from_queue(&self, idx: usize) {
        self.play_from_queue_verified(idx, None);
    }

    /// Внутренний запуск трека с опциональной жёсткой проверкой `expected_track_id`:
    /// мгновенно останавливает обе деки (`window.__spDeck.stopAll`) и инкрементирует `play_gen`,
    /// чтобы старый трек физически замолкал в 0 мс и никогда не мог продолжать играть.
    pub fn play_from_queue_verified(&self, idx: usize, expected_track_id: Option<&str>) {
        let mut current_idx = self.current_idx;
        let mut current_track = self.current_track;
        let mut current_artist_summary = self.current_artist_summary;
        let mut current_lyrics = self.current_lyrics;
        let mut lyrics_loading = self.lyrics_loading;
        let mut translated_lyrics = self.translated_lyrics;
        let mut show_translated_lyrics = self.show_translated_lyrics;
        let mut translation_loading = self.translation_loading;
        let mut current_audio_source = self.current_audio_source;
        let mut current_audio_badge = self.current_audio_badge;
        let mut next_preloaded_badge = self.next_preloaded_badge;
        let mut preloaded_next_track_id = self.preloaded_next_track_id;
        let mut prev_preloaded_badge = self.prev_preloaded_badge;
        let mut preloaded_prev_track_id = self.preloaded_prev_track_id;
        let mut audio_retry_count = self.audio_retry_count;
        let mut audio_failed_providers = self.audio_failed_providers;
        let mut audio_failed_ids = self.audio_failed_ids;
        let mut current_matched_id = self.current_matched_id;
        let mut current_clip = self.current_clip;
        let mut clip_loading = self.clip_loading;
        let mut recent_tracks = self.recent_tracks;
        let mut play_gen = self.play_gen;
        let mut is_playing = self.is_playing;
        let mut is_loading_track = self.is_loading_track;
        let mut is_err = self.is_err;
        let mut status = self.status;
        let mut resolve_slot = self.resolve_task;
        let mut metadata_slot = self.metadata_task;
        let queue_sig = self.queue;
        let liked_sig = self.liked_cache;
        let state = *self;

        // Читаем трек из очереди, при необходимости перепроверяя позицию по expected_track_id
        let resolved_pair = {
            let q = queue_sig.read();
            if let Some(eid) = expected_track_id.filter(|s| !s.trim().is_empty()) {
                if q.get(idx).map(|t| t.id.as_str()) == Some(eid) {
                    q.get(idx).cloned().map(|t| (idx, t))
                } else {
                    q.iter()
                        .position(|t| t.id == eid)
                        .and_then(|p| q.get(p).cloned().map(|t| (p, t)))
                }
            } else {
                q.get(idx).cloned().map(|t| (idx, t))
            }
        };
        let Some((actual_idx, track)) = resolved_pair else {
            return;
        };

        media_controls::begin_bg_resolve_task();

        // Проверяем: если именно этот track.id уже предзагружен (как next ИЛИ как prev) — мгновенный старт за 0 мс!
        let (preloaded_id_match, preloaded_badge_snap) = {
            let npid = preloaded_next_track_id.read().clone();
            let ppid = preloaded_prev_track_id.read().clone();
            if !npid.is_empty() && !track.id.is_empty() && npid == track.id {
                (true, next_preloaded_badge.read().clone())
            } else if !ppid.is_empty() && !track.id.is_empty() && ppid == track.id {
                (true, prev_preloaded_badge.read().clone())
            } else {
                (false, String::new())
            }
        };

        // Мгновенно отменяем предыдущие фоновые задачи (резолв, preloadNext, метаданные)
        self.cancel_playback_tasks();

        let gen = { play_gen.read().wrapping_add(1) };
        play_gen.set(gen);
        self.clear_loop_ab();

        // Оптимистичный UI (0 мс): мгновенно обновляем обложку, название, артиста, активную строку и спиннер загрузки.
        // Статус `is_playing` ставим в `false` до реального события `playing` и роста `currentTime` на `d0`!
        current_idx.set(Some(actual_idx));
        current_track.set(Some(track.clone()));
        is_loading_track.set(true);
        is_playing.set(false);
        current_lyrics.set(None);
        lyrics_loading.set(true);
        translated_lyrics.set(None);
        show_translated_lyrics.set(false);
        translation_loading.set(false);
        current_clip.set(None);
        clip_loading.set(false);
        current_audio_source.set(String::new());
        current_audio_badge.set(if preloaded_id_match {
            preloaded_badge_snap.clone()
        } else {
            String::new()
        });
        next_preloaded_badge.set(String::new());
        preloaded_next_track_id.set(String::new());
        prev_preloaded_badge.set(String::new());
        preloaded_prev_track_id.set(String::new());
        audio_retry_count.set(0);
        audio_failed_providers.set(Vec::new());
        audio_failed_ids.set(Vec::new());
        current_matched_id.set(String::new());
        is_err.set(false);
        status.set(String::new());

        let tid_json = serde_json::to_string(&track.id).unwrap_or_else(|_| "\"\"".into());

        // 1. Сначала обновляем gActiveMediaGen / метаданные в MPNowPlayingInfoCenter (rate=0.0, без force_enforce),
        //    чтобы новый play_gen был зарегистрирован ДО любых команд в WKWebView и не перебивал быстрый старт!
        media_controls::set_track_metadata(
            gen,
            &track.id,
            &track.title,
            &track.artist,
            &track.album_name,
            &track.cover_url,
            track.duration_ms / 1000,
        );
        media_controls::set_track_playback(
            gen,
            &track.id,
            false,
            0.0,
            (track.duration_ms as f64) / 1000.0,
            false,
        );

        // 2. Затем обновляем lastMediaMeta в JS и переключаем/останавливаем деку строго с новым gen + track_id.
        {
            let title_js = serde_json::to_string(&track.title).unwrap_or_else(|_| "\"\"".into());
            let artist_js = serde_json::to_string(&track.artist).unwrap_or_else(|_| "\"\"".into());
            let album_js = serde_json::to_string(&track.album_name).unwrap_or_else(|_| "\"\"".into());
            let cover_js = serde_json::to_string(&track.cover_url).unwrap_or_else(|_| "\"\"".into());
            let _ = document::eval(&format!(
                "window.__spDeck?.setMediaSession({title_js}, {artist_js}, {album_js}, {cover_js}, false, {gen}, {tid_json})"
            ));
        }

        #[cfg(target_os = "ios")]
        {
            // На iOS воспроизведением управляет двухдековый AVAudioEngine (+ AVQueuePlayer фолбэк):
            // сразу останавливаем предыдущее воспроизведение (0 мс) и резолвим/стартуем новый трек.
            let _ = (&preloaded_id_match, &preloaded_badge_snap, &resolve_slot);
            crate::ios_audio_engine::stop();
            let dur = (track.duration_ms as f64) / 1000.0;
            let _ = document::eval(&format!(
                "window.__spDeck?.syncNativeProgress?.(0, {dur:.2}, false)"
            ));
        }
        #[cfg(not(target_os = "ios"))]
        {
            if preloaded_id_match {
                let _ = document::eval(&format!(
                    "if(!window.__spDeck?.swapPreloadedNow({gen}, {tid_json})){{window.__spDeck?.stopAll({gen}, {tid_json});const b=document.getElementById('sp-preload-miss-trigger');if(b)b.click();}}"
                ));
            } else {
                let _ = document::eval(&format!(
                    "window.__spDeck?.stopAll({gen}, {tid_json})"
                ));
            }
        }

        let dyn_on = { *self.dynamic_theme_enabled.read() };
        let lyr_off = lyrics_api::get_lyrics_offset(&track.id);
        let mut lyr_off_sig = self.lyrics_offset_sec;
        lyr_off_sig.set(lyr_off);
        let _ = document::eval(&format!("window.__spDeck?.setLyricsOffset({lyr_off:.2})"));
        self.apply_dynamic_theme_js(dyn_on, &track.cover_url);

        let bg_clip_ui_on = { *self.bg_clip_ui_enabled.read() };
        if bg_clip_ui_on
            || (self.current_page() == Page::Lyrics
                && ({ *self.lyrics_tab.read() } == 1 || { *self.clip_mode_bg.read() }))
        {
            state.load_current_clip();
        }

        let mut rec = { recent_tracks.read().clone() };
        rec.retain(|t| t.id != track.id);
        rec.insert(0, track.clone());
        rec.truncate(20);
        recent_tracks.set(rec);
        self.push_recent(RecentItem::Track(track.clone()));

        let artist_for_card = track.artist.clone();
        let artist_id_for_card = if artist_api::is_valid_spotify_id(&track.artist_id) {
            Some(track.artist_id.clone())
        } else {
            let liked_snap = { liked_sig.read().clone() };
            let q_snap = { queue_sig.read().clone() };
            build_artist_id_map(&liked_snap, &q_snap)
                .get(&artist_api::primary_artist_name(&track.artist).to_lowercase())
                .cloned()
        };

        // Отменяемая задача метаданных (текст + инфо об исполнителе) с задержкой 350 мс,
        // чтобы не конкурировать с началом буферизации аудиопотока
        let lyr_tid = track.id.clone();
        let lyr_art = track.artist.clone();
        let lyr_title = track.title.clone();
        let lyr_dur = track.duration_ms / 1000;
        let meta_task = spawn_forever(async move {
            tokio::time::sleep(std::time::Duration::from_millis(350)).await;
            if { *play_gen.read() } != gen {
                return;
            }
            let (summary, lyr) = tokio::join!(
                artist_api::fetch_artist_summary(&artist_for_card, artist_id_for_card.as_deref()),
                lyrics_api::fetch_lyrics_for_track(&lyr_tid, &lyr_art, &lyr_title, lyr_dur),
            );
            if { *play_gen.read() } == gen {
                current_artist_summary.set(summary);
                current_lyrics.set(lyr);
                lyrics_loading.set(false);
            }
        });
        metadata_slot.set(meta_task);

        // Если трек уже переключился мгновенно с предзагруженной деки (Desktop/Android) — вешаем 4с watchdog
        #[cfg(not(target_os = "ios"))]
        if preloaded_id_match {
            current_audio_source.set(format!(
                "{} • Preloaded",
                if preloaded_badge_snap.is_empty() {
                    "Auto"
                } else {
                    preloaded_badge_snap.as_str()
                }
            ));
            state.preload_upcoming_track();
            state.schedule_post_play_preload_check(gen);

            let track_dur_ms = track.duration_ms;
            let track_id_fb = track.id.clone();
            let track_artist_fb = track.artist.clone();
            let track_title_fb = track.title.clone();
            let tid_json_wd = tid_json.clone();
            let wd_task = spawn_forever(async move {
                tokio::time::sleep(std::time::Duration::from_secs(4)).await;
                if { *play_gen.read() } != gen || !{ *is_loading_track.read() } {
                    return;
                }
                // Предзагруженная дека не стартанула за 4с -> подстраховываемся полноценным резолвом (таймаут 15с)
                eprintln!("[AUDIO][watchdog] preloaded deck stalled 4s, re-resolving \"{track_artist_fb} - {track_title_fb}\"");
                let _ = document::eval(&format!(
                    "window.__spDeck?.stopAll({gen}, {tid_json_wd})"
                ));
                match tokio::time::timeout(
                    std::time::Duration::from_secs(15),
                    audio_source::resolve_audio_url(
                        &track_id_fb,
                        &track_artist_fb,
                        &track_title_fb,
                        track_dur_ms,
                    ),
                )
                .await
                {
                    Ok(Ok(sourced)) => {
                        if { *play_gen.read() } != gen {
                            return;
                        }
                        if let Ok(sjson) = serde_json::to_string(&sourced) {
                            let badge = audio_source::AudioProvider::badge_label_from_str(&sourced.provider);
                            current_audio_badge.set(badge.to_string());
                            current_audio_source.set(format!("{} • Direct", sourced.provider));
                            current_matched_id.set(sourced.matched_id.clone());
                            let _ = document::eval(&format!(
                                "window.__spDeck?.playNow({sjson}, {gen}, 0, 0, {tid_json_wd})"
                            ));
                        }
                        tokio::time::sleep(std::time::Duration::from_secs(9)).await;
                        if { *play_gen.read() } == gen && { *is_loading_track.read() } {
                            let Some(diag) = Self::read_audio_play_timeout_diag(gen).await else {
                                is_loading_track.set(false);
                                is_playing.set(true);
                                return;
                            };
                            if { *play_gen.read() } != gen || !{ *is_loading_track.read() } {
                                return;
                            }
                            is_loading_track.set(false);
                            is_playing.set(false);
                            media_controls::end_bg_resolve_task();
                            let _ = document::eval(&format!(
                                "window.__spDeck?.stopAll({gen}, '')"
                            ));
                            state.sync_external_presence(0.0);
                            let msg = if diag.is_empty() {
                                "Таймаут запуска аудио (9с, этап: audio.play).".to_string()
                            } else {
                                format!("Таймаут запуска аудио (9с, {diag}).")
                            };
                            state.show_toast(msg, true);
                        }
                    }
                    Ok(Err(e)) => {
                        if { *play_gen.read() } != gen {
                            return;
                        }
                        is_loading_track.set(false);
                        is_playing.set(false);
                        media_controls::end_bg_resolve_task();
                        let _ = document::eval(&format!(
                            "window.__spDeck?.stopAll({gen}, '')"
                        ));
                        state.sync_external_presence(0.0);
                        state.show_toast(e, true);
                    }
                    Err(_) => {
                        if { *play_gen.read() } != gen {
                            return;
                        }
                        is_loading_track.set(false);
                        is_playing.set(false);
                        media_controls::end_bg_resolve_task();
                        let _ = document::eval(&format!(
                            "window.__spDeck?.stopAll({gen}, '')"
                        ));
                        state.sync_external_presence(0.0);
                        state.show_toast("Таймаут поиска аудиопотока (15с, этап: resolve).", true);
                    }
                }
            });
            resolve_slot.set(wd_task);
            return;
        }

        // Мгновенный запуск резолва с общим таймаутом 15с + сторожевым таймером 15с на audio.play
        self.spawn_resolve_for_track(track, gen, tid_json);
    }

    /// Если `swapPreloadedNow` в JS отклонил предзагруженную деку (несовпадение `track_id` или сброс iOS),
    /// мгновенно отменяем 4с watchdog и резолвим текущий трек без задержки.
    pub fn resolve_current_track_after_preload_miss(&self) {
        let Some(track) = self.current_track.read().clone() else {
            return;
        };
        let gen = { *self.play_gen.read() };
        let mut is_loading_track = self.is_loading_track;
        let mut is_playing = self.is_playing;
        is_loading_track.set(true);
        is_playing.set(false);
        Self::cancel_task_slot(self.resolve_task);
        let tid_json = serde_json::to_string(&track.id).unwrap_or_else(|_| "\"\"".into());
        self.spawn_resolve_for_track(track, gen, tid_json);
    }

    fn spawn_resolve_for_track(&self, track: Track, gen: u64, tid_json: String) {
        let mut current_audio_source = self.current_audio_source;
        let mut current_audio_badge = self.current_audio_badge;
        let mut current_matched_id = self.current_matched_id;
        let mut is_playing = self.is_playing;
        let mut is_loading_track = self.is_loading_track;
        let mut resolve_slot = self.resolve_task;
        let play_gen = self.play_gen;
        let state = *self;

        let track_dur_ms = track.duration_ms;
        let track_id_for_src = track.id.clone();
        let track_artist_src = track.artist.clone();
        let track_title_src = track.title.clone();
        let t_click = std::time::Instant::now();
        let res_task = spawn_forever(async move {
            let resolve_outcome = tokio::time::timeout(
                std::time::Duration::from_secs(15),
                audio_source::resolve_audio_url(
                    &track_id_for_src,
                    &track_artist_src,
                    &track_title_src,
                    track_dur_ms,
                ),
            )
            .await;

            if { *play_gen.read() } != gen {
                return;
            }

            match resolve_outcome {
                Ok(Ok(sourced)) => {
                    let resolve_ms = t_click.elapsed().as_millis() as u64;
                    let badge =
                        audio_source::AudioProvider::badge_label_from_str(&sourced.provider);
                    current_audio_badge.set(badge.to_string());
                    current_audio_source.set(format!("{} • Direct", sourced.provider));
                    current_matched_id.set(sourced.matched_id.clone());
                    if state.start_audio_for_sourced(
                        &sourced,
                        gen,
                        0.0,
                        resolve_ms,
                        &tid_json,
                        &track_id_for_src,
                    ) {
                        let auto_cache = { *state.auto_cache_audio.read() };
                        if auto_cache && badge != "Офлайн" {
                            let limit_mb = { *state.audio_cache_limit_mb.read() };
                            let tid_bg = track_id_for_src.clone();
                            let url_bg = sourced.stream_url.clone();
                            audio_source::spawn_background_cache(tid_bg, url_bg, limit_mb);
                            let st_ref = state;
                            spawn_forever(async move {
                                tokio::time::sleep(std::time::Duration::from_secs(4)).await;
                                st_ref.refresh_cached_ids();
                            });
                        }
                    } else {
                        is_loading_track.set(false);
                        is_playing.set(false);
                        media_controls::end_bg_resolve_task();
                        state.stop_audio_for_gen(Some(gen), "''");
                        state.sync_external_presence(0.0);
                        state.show_toast("Ошибка сериализации аудиопотока.", true);
                        return;
                    }

                    // Сразу после старта текущего трека предзагружаем следующие 2 трека в фоне + 2с Tokio-страховка
                    state.preload_upcoming_track();
                    state.schedule_post_play_preload_check(gen);

                    // Жёсткий Rust-предохранитель 9с на этап audio.play (бесконечный спиннер невозможен)
                    tokio::time::sleep(std::time::Duration::from_secs(9)).await;
                    if { *play_gen.read() } == gen && { *is_loading_track.read() } {
                        let Some(diag) = Self::read_audio_play_timeout_diag(gen).await else {
                            is_loading_track.set(false);
                            is_playing.set(true);
                            return;
                        };
                        if { *play_gen.read() } != gen || !{ *is_loading_track.read() } {
                            return;
                        }
                        is_loading_track.set(false);
                        is_playing.set(false);
                        media_controls::end_bg_resolve_task();
                        state.stop_audio_for_gen(Some(gen), "''");
                        state.sync_external_presence(0.0);
                        let msg = if diag.is_empty() {
                            "Таймаут запуска аудио (9с, этап: audio.play). Попробуй ещё раз."
                                .to_string()
                        } else {
                            format!(
                                "Таймаут запуска аудио (9с, {diag}). Попробуй ещё раз."
                            )
                        };
                        state.show_toast(msg, true);
                    }
                }
                Ok(Err(e)) => {
                    is_playing.set(false);
                    is_loading_track.set(false);
                    media_controls::end_bg_resolve_task();
                    state.stop_audio_for_gen(Some(gen), "''");
                    state.sync_external_presence(0.0);
                    state.show_toast(e, true);
                }
                Err(_) => {
                    is_playing.set(false);
                    is_loading_track.set(false);
                    media_controls::end_bg_resolve_task();
                    state.stop_audio_for_gen(Some(gen), "''");
                    state.sync_external_presence(0.0);
                    state.show_toast(
                        "Таймаут загрузки трека (15с, этап: resolve). Источники не ответили.",
                        true,
                    );
                }
            }
        });
        resolve_slot.set(res_task);
    }

    /// Автоматический ретрай и переключение источника при ошибке HTML5 код 2 (network) или 4 (unsupported):
    /// до 3 тихих попыток с инвалидацией кэша и обходом `JioSaavn -> YouTube InnerTube -> SoundCloud -> yt-dlp`.
    /// Красная ошибка показывается только если ВСЕ источники реально не смогли отдать поток.
    pub fn handle_audio_playback_error(&self, err_code: u32, req_id: u64, resume_sec: f64) {
        let cur_gen = { *self.play_gen.read() };
        if req_id != 0 && req_id != cur_gen {
            return;
        }
        let track_opt = { self.current_track.read().clone() };
        let Some(track) = track_opt else {
            return;
        };

        let mut retry_sig = self.audio_retry_count;
        let mut failed_provs_sig = self.audio_failed_providers;
        let mut failed_ids_sig = self.audio_failed_ids;
        let mut current_audio_badge = self.current_audio_badge;
        let mut current_audio_source = self.current_audio_source;
        let mut current_matched_id = self.current_matched_id;
        let mut is_playing = self.is_playing;
        let mut resolve_slot = self.resolve_task;
        let play_gen = self.play_gen;
        let state = *self;

        let attempt = { *retry_sig.read() };
        let prev_src = { current_audio_source.read().clone() };
        let prev_prov = prev_src
            .split('•')
            .next()
            .unwrap_or("")
            .trim()
            .to_string();
        let prev_id = { current_matched_id.read().clone() };

        let mut f_provs = { failed_provs_sig.read().clone() };
        let mut f_ids = { failed_ids_sig.read().clone() };
        if !prev_id.is_empty() && !f_ids.contains(&prev_id) {
            f_ids.push(prev_id);
        }
        // После первой неудачной попытки на том же провайдере исключаем его целиком, чтобы пойти дальше по цепочке
        if !prev_prov.is_empty() && !f_provs.iter().any(|p| p.eq_ignore_ascii_case(&prev_prov)) {
            f_provs.push(prev_prov);
        }
        failed_provs_sig.set(f_provs.clone());
        failed_ids_sig.set(f_ids.clone());

        if attempt >= 3 {
            is_playing.set(false);
            let mut loading_sig = self.is_loading_track;
            loading_sig.set(false);
            media_controls::end_bg_resolve_task();
            let _ = document::eval(&format!(
                "window.__spDeck?.stopAll({cur_gen}, '')"
            ));
            state.sync_external_presence(0.0);
            let diag = audio_source::get_last_track_diag(&track.id);
            eprintln!(
                "[AUDIO][fatal] HTML5 code={err_code} track=\"{} - {}\" id=\"{}\" prev_prov=\"{}\" diag=\"{diag}\"",
                track.artist, track.title, track.id, prev_src
            );
            let toast_msg = if diag.is_empty() {
                format!(
                    "Не удалось воспроизвести «{} — {}» (код {err_code}): все источники недоступны.",
                    track.artist, track.title
                )
            } else {
                format!(
                    "Не удалось воспроизвести «{} — {}» (код {err_code}: {diag}).",
                    track.artist, track.title
                )
            };
            state.show_toast(toast_msg, true);
            return;
        }

        retry_sig.set(attempt + 1);
        media_controls::begin_bg_resolve_task();
        Self::cancel_task_slot(resolve_slot);
        eprintln!(
            "[AUDIO][auto-retry] attempt={}/3 err_code={err_code} track=\"{} - {}\" resume={resume_sec:.1}s",
            attempt + 1,
            track.artist,
            track.title
        );

        let tid = track.id.clone();
        let tid_json_retry = serde_json::to_string(&tid).unwrap_or_else(|_| "\"\"".into());
        let tart = track.artist.clone();
        let ttitle = track.title.clone();
        let tdur = track.duration_ms;
        let mut loading_sig = state.is_loading_track;
        loading_sig.set(true);
        is_playing.set(false);
        state.sync_external_presence(resume_sec);

        let task = spawn_forever(async move {
            let retry_res = tokio::time::timeout(
                std::time::Duration::from_secs(15),
                audio_source::resolve_audio_url_retry(
                    &tid,
                    &tart,
                    &ttitle,
                    tdur,
                    &f_provs,
                    &f_ids,
                ),
            )
            .await;
            if { *play_gen.read() } != cur_gen {
                return;
            }
            match retry_res {
                Ok(Ok(sourced)) => {
                    let badge =
                        audio_source::AudioProvider::badge_label_from_str(&sourced.provider);
                    current_audio_badge.set(badge.to_string());
                    current_audio_source.set(format!("{} • Direct", sourced.provider));
                    current_matched_id.set(sourced.matched_id.clone());
                    if !state.start_audio_for_sourced(
                        &sourced,
                        cur_gen,
                        resume_sec,
                        0,
                        &tid_json_retry,
                        &tid,
                    ) {
                        loading_sig.set(false);
                        is_playing.set(false);
                        media_controls::end_bg_resolve_task();
                        state.sync_external_presence(0.0);
                        return;
                    }
                    state.preload_upcoming_track();
                    tokio::time::sleep(std::time::Duration::from_secs(9)).await;
                    if { *play_gen.read() } == cur_gen && { *loading_sig.read() } {
                        let Some(diag) = Self::read_audio_play_timeout_diag(cur_gen).await else {
                            loading_sig.set(false);
                            is_playing.set(true);
                            return;
                        };
                        if { *play_gen.read() } != cur_gen || !{ *loading_sig.read() } {
                            return;
                        }
                        loading_sig.set(false);
                        is_playing.set(false);
                        media_controls::end_bg_resolve_task();
                        state.stop_audio_for_gen(Some(cur_gen), "''");
                        state.sync_external_presence(0.0);
                        let msg = if diag.is_empty() {
                            "Таймаут запуска аудио после смены источника (9с, этап: audio.play)."
                                .to_string()
                        } else {
                            format!(
                                "Таймаут запуска аудио после смены источника (9с, {diag})."
                            )
                        };
                        state.show_toast(msg, true);
                    }
                }
                Ok(Err(e)) => {
                    is_playing.set(false);
                    loading_sig.set(false);
                    media_controls::end_bg_resolve_task();
                    state.stop_audio_for_gen(Some(cur_gen), "''");
                    state.sync_external_presence(0.0);
                    state.show_toast(e, true);
                }
                Err(_) => {
                    is_playing.set(false);
                    loading_sig.set(false);
                    media_controls::end_bg_resolve_task();
                    state.stop_audio_for_gen(Some(cur_gen), "''");
                    state.sync_external_presence(0.0);
                    state.show_toast("Таймаут подбора запасного источника (15с, этап: resolve).", true);
                }
            }
        });
        resolve_slot.set(task);
    }

    /// Ленивая загрузка чистых анрелизов исполнителя (SoundCloud + YouTube) только при клике на вкладку «Анрелизы»
    pub fn load_artist_unreleased(
        &self,
        artist_id: Option<String>,
        artist_name: String,
        official_titles: Vec<String>,
        album_refs: Vec<(String, String, String)>,
    ) {
        let clean = artist_name.trim().to_string();
        if clean.is_empty() {
            return;
        }
        let already_for = { self.artist_unreleased_for.read().clone() };
        let is_loaded_or_loading = {
            !matches!(*self.artist_unreleased.read(), LoadState::Idle | LoadState::Error(_))
        };
        if already_for.eq_ignore_ascii_case(&clean) && is_loaded_or_loading {
            return;
        }

        let mut unrel_sig = self.artist_unreleased;
        let mut unrel_for_sig = self.artist_unreleased_for;
        let artist_gen_sig = self.artist_gen;
        let gen = { *artist_gen_sig.read() };
        let tok_opt = { self.token.read().clone() };

        unrel_for_sig.set(clean.clone());
        unrel_sig.set(LoadState::Loading);

        spawn_forever(async move {
            let tracks = crate::soundcloud::search_artist_unreleased_filtered(
                artist_id.as_deref(),
                &clean,
                &official_titles,
                &album_refs,
                tok_opt.as_ref(),
            )
            .await;
            if { *artist_gen_sig.read() } != gen {
                return;
            }
            unrel_sig.set(LoadState::Ready(tracks));
        });
    }

    pub fn open_playlist_view(
        &self,
        title: String,
        subtitle: String,
        description: String,
        cover: String,
        is_liked: bool,
        pl_id: String,
        tracks: Vec<Track>,
        autoplay_first: bool,
    ) {
        let mut queue = self.queue;
        let mut queue_title = self.queue_title;
        let mut queue_subtitle = self.queue_subtitle;
        let mut queue_description = self.queue_description;
        let mut queue_cover = self.queue_cover;
        let mut queue_is_liked = self.queue_is_liked;
        let mut active_playlist_id = self.active_playlist_id;
        let mut playlist_filter = self.playlist_filter;
        let mut shuf_sig = self.shuffle_enabled;
        let mut orig_sig = self.original_queue;
        let mut pre_id_sig = self.preloaded_next_track_id;
        let mut pre_badge_sig = self.next_preloaded_badge;

        shuf_sig.set(false);
        orig_sig.set(Vec::new());
        pre_id_sig.set(String::new());
        pre_badge_sig.set(String::new());
        self.clear_audio_preload();
        queue.set(tracks);
        queue_title.set(title);
        queue_subtitle.set(subtitle);
        queue_description.set(description);
        queue_cover.set(cover);
        queue_is_liked.set(is_liked);
        active_playlist_id.set(pl_id);
        playlist_filter.set(String::new());
        self.navigate(Page::Playlist);
        if autoplay_first {
            self.play_from_queue(0);
        }
    }

    pub fn open_liked(&self, autoplay: bool) {
        let mut show_login_modal = self.show_login_modal;
        let prov = *self.active_provider.read();
        let cached = self.liked_cache.read().clone();
        if !cached.is_empty() {
            let owner = self
                .user_name
                .read()
                .clone()
                .unwrap_or_else(|| "Моя медиатека".into());
            let (title, desc) = match prov {
                ActiveProvider::Spotify => (
                    "Любимые треки".to_string(),
                    "Твои сохранённые треки из Spotify".to_string(),
                ),
                ActiveProvider::Yandex => (
                    "Мне нравится".to_string(),
                    "Твои сохранённые треки из Яндекс Музыки".to_string(),
                ),
            };
            self.open_playlist_view(
                title,
                format!("Плейлист • {owner}"),
                desc,
                String::new(),
                true,
                "liked".into(),
                cached,
                autoplay,
            );
        } else {
            show_login_modal.set(true);
        }
    }

    pub fn open_playlist(&self, pl: Playlist, autoplay: bool) {
        let mut status = self.status;
        let mut is_err = self.is_err;
        let state = *self;
        self.push_recent(RecentItem::Playlist(pl.clone()));
        let tok_opt = { self.token.read().clone() };
        if let Some(t) = tok_opt {
            let pid = pl.id.clone();
            let pname = pl.name.clone();
            let powner = pl.owner.clone();
            let pcover = pl.cover_url.clone();
            eprintln!("[SpotiRust][playlist] Загружаю «{pname}»...");
            spawn_forever(async move {
                match library::get_all_playlist_tracks(&pid, &t, |loaded, total| {
                    eprintln!("[SpotiRust][playlist] {pname}: {loaded}/{total}");
                })
                .await
                {
                    Ok(res) => {
                        state.open_playlist_view(
                            pname,
                            format!("Плейлист • {powner}"),
                            String::new(),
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
    }

    pub fn open_album(&self, alb: Album, release_year: String, record_type: String, autoplay: bool) {
        self.open_album_req(AlbumLoadRequest {
            album: alb,
            release_year,
            record_type,
            fallback_track_title: String::new(),
            autoplay,
        });
    }

    pub fn open_album_for_track(&self, track: Track) {
        let alb_name = if track.album_name.trim().is_empty() {
            track.title.clone()
        } else {
            track.album_name.clone()
        };
        let alb = Album {
            id: track.album_id.clone(),
            name: alb_name,
            artist: track.artist.clone(),
            cover_url: track.cover_url.clone(),
        };
        self.open_album_req(AlbumLoadRequest {
            album: alb,
            release_year: String::new(),
            record_type: "Альбом".into(),
            fallback_track_title: track.title,
            autoplay: false,
        });
    }

    pub fn open_album_req(&self, req: AlbumLoadRequest) {
        let mut status = self.status;
        let mut is_err = self.is_err;
        let mut album_state = self.album_state;
        let mut album_gen = self.album_gen;
        let mut last_album_req = self.last_album_req;
        let state = *self;

        let alb = req.album.clone();
        eprintln!(
            "[NAV] open_album id={} name=\"{}\" artist=\"{}\"",
            if alb.id.trim().is_empty() { "<empty>" } else { alb.id.as_str() },
            alb.name,
            alb.artist
        );

        let gen = album_gen.read().wrapping_add(1);
        album_gen.set(gen);
        last_album_req.set(Some(req.clone()));
        self.push_recent(RecentItem::Album(alb.clone()));
        self.navigate(Page::Album);
        is_err.set(false);
        status.set(String::new());

        if alb.id.trim().is_empty()
            && alb.name.trim().is_empty()
            && req.fallback_track_title.trim().is_empty()
        {
            let msg = "Пустой ID и название альбома.".to_string();
            eprintln!("[NAV] open_album ERR: {msg}");
            album_state.set(LoadState::Error(msg));
            return;
        }

        album_state.set(LoadState::Loading);
        let tok_opt = self.token.read().clone();
        let active_prov = *self.active_provider.read();
        let provider_gen = self.provider_gen;
        let pgen = *provider_gen.read();

        // ВАЖНО: spawn_forever привязан к корневому ScopeId::APP, поэтому размонтирование PlaylistView/SearchView
        // при navigate(Page::Album) НИКОГДА не отменяет загрузку альбома!
        spawn_forever(async move {
            let t0 = std::time::Instant::now();
            let fut = async {
                // 0. В режиме Яндекс Музыки: поддерживаем и `ym:` альбомы Яндекса, и свежие релизы `dz:` из Deezer!
                if active_prov == ActiveProvider::Yandex {
                    if alb.id.starts_with("dz:") {
                        let tracks = artist_api::fetch_deezer_album_tracks(
                            &alb.id,
                            &alb.name,
                            &alb.cover_url,
                        )
                        .await?;
                        if !tracks.is_empty() {
                            return Ok(AlbumViewData {
                                album: alb.clone(),
                                release_year: req.release_year.clone(),
                                record_type: req.record_type.clone(),
                                tracks,
                            });
                        }
                    }
                    if let Some(library::Session::Yandex(ref ys)) = tok_opt {
                        if yandex::is_ym_id(&alb.id) {
                            let (ym_alb, yr, rt, tracks) = yandex::get_album_tracks(
                                &alb.id,
                                &alb.name,
                                &alb.cover_url,
                                ys,
                            )
                            .await?;
                            return Ok(AlbumViewData {
                                album: ym_alb,
                                release_year: if !yr.is_empty() { yr } else { req.release_year.clone() },
                                record_type: if !rt.is_empty() { rt } else { req.record_type.clone() },
                                tracks,
                            });
                        }
                        let q = format!("{} {}", alb.artist, alb.name);
                        if let Ok(sr) = yandex::search_all(&q, ys).await {
                            if let Some((found_al, yr, rt)) = sr.albums.into_iter().next() {
                                if let Ok((ym_alb, yr2, rt2, tracks)) = yandex::get_album_tracks(
                                    &found_al.id,
                                    &found_al.name,
                                    &found_al.cover_url,
                                    ys,
                                )
                                .await
                                {
                                    return Ok(AlbumViewData {
                                        album: ym_alb,
                                        release_year: if !yr2.is_empty() { yr2 } else { yr },
                                        record_type: if !rt2.is_empty() { rt2 } else { rt },
                                        tracks,
                                    });
                                }
                            }
                        }
                    }
                    // Резерв для свежих релизов, отсутствующих в каталоге Яндекса: Deezer API
                    if let Ok((found_alb, yr, rt, tracks)) = artist_api::find_and_fetch_deezer_album(
                        &alb.artist,
                        &alb.name,
                        &req.fallback_track_title,
                    )
                    .await
                    {
                        return Ok(AlbumViewData {
                            album: Album {
                                id: found_alb.id,
                                name: if !found_alb.name.is_empty() { found_alb.name } else { alb.name.clone() },
                                artist: if !found_alb.artist.is_empty() { found_alb.artist } else { alb.artist.clone() },
                                cover_url: if !found_alb.cover_url.is_empty() { found_alb.cover_url } else { alb.cover_url.clone() },
                            },
                            release_year: if !yr.is_empty() { yr } else { req.release_year.clone() },
                            record_type: if !rt.is_empty() { rt } else { req.record_type.clone() },
                            tracks,
                        });
                    }
                    return Err(format!("Альбом «{}» не найден.", alb.name));
                }

                // 1. Прямой Deezer ID (`dz:...`)
                if alb.id.starts_with("dz:") {
                    let tracks = artist_api::fetch_deezer_album_tracks(
                        &alb.id,
                        &alb.name,
                        &alb.cover_url,
                    )
                    .await?;
                    if !tracks.is_empty() {
                        return Ok(AlbumViewData {
                            album: alb.clone(),
                            release_year: req.release_year.clone(),
                            record_type: req.record_type.clone(),
                            tracks,
                        });
                    }
                }

                // 2. Валидный Spotify ID + OAuth-сессия -> прямой `/v1/albums/{id}/tracks`
                if artist_api::is_valid_spotify_id(&alb.id) {
                    if let Some(ref t) = tok_opt {
                        if t.oauth().is_some() {
                            if let Ok(tracks) = library::get_album_tracks(
                                &alb.id,
                                &alb.name,
                                &alb.cover_url,
                                t,
                            )
                            .await
                            {
                                if !tracks.is_empty() {
                                    return Ok(AlbumViewData {
                                        album: alb.clone(),
                                        release_year: req.release_year.clone(),
                                        record_type: req.record_type.clone(),
                                        tracks,
                                    });
                                }
                            }
                        }
                    }
                }

                // 3. Надёжный быстрый фолбэк по названию альбома / треку (для бесплатного аккаунта Web API и пустого album_id)
                let (found_alb, yr, rt, tracks) = artist_api::find_and_fetch_deezer_album(
                    &alb.artist,
                    &alb.name,
                    &req.fallback_track_title,
                )
                .await?;
                let final_alb = Album {
                    id: found_alb.id,
                    name: if !found_alb.name.is_empty() { found_alb.name } else { alb.name.clone() },
                    artist: if !found_alb.artist.is_empty() { found_alb.artist } else { alb.artist.clone() },
                    cover_url: if !found_alb.cover_url.is_empty() { found_alb.cover_url } else { alb.cover_url.clone() },
                };
                Ok::<AlbumViewData, String>(AlbumViewData {
                    album: final_alb,
                    release_year: if !yr.is_empty() { yr } else { req.release_year.clone() },
                    record_type: if !rt.is_empty() { rt } else { req.record_type.clone() },
                    tracks,
                })
            };

            let outcome = tokio::time::timeout(std::time::Duration::from_secs(6), fut).await;
            let elapsed_ms = t0.elapsed().as_millis();

            if *album_gen.read() != gen || *provider_gen.read() != pgen {
                return;
            }

            match outcome {
                Ok(Ok(data)) => {
                    eprintln!(
                        "[NAV] open_album OK: \"{}\" tracks={} ({elapsed_ms}ms)",
                        data.album.name,
                        data.tracks.len()
                    );
                    let tracks_for_play = data.tracks.clone();
                    let name_for_play = data.album.name.clone();
                    let rt_for_play = data.record_type.clone();
                    let cov_for_play = data.album.cover_url.clone();
                    album_state.set(LoadState::Ready(data));
                    if req.autoplay && !tracks_for_play.is_empty() {
                        state.play_list_at(
                            tracks_for_play,
                            0,
                            name_for_play,
                            rt_for_play,
                            cov_for_play,
                            false,
                        );
                    }
                }
                Ok(Err(e)) => {
                    eprintln!("[NAV] open_album ERR: {e} ({elapsed_ms}ms)");
                    album_state.set(LoadState::Error(e));
                }
                Err(_) => {
                    let msg = format!(
                        "Таймаут загрузки альбома «{}» (6с). Проверь интернет/VPN и нажми «Повторить».",
                        alb.name
                    );
                    eprintln!("[NAV] open_album ERR: timeout 6s ({elapsed_ms}ms)");
                    album_state.set(LoadState::Error(msg));
                }
            }
        });
    }

    pub fn open_artist(&self, artist_name: String, sp_id_hint: Option<String>) {
        let mut artist_state = self.artist_state;
        let mut artist_gen = self.artist_gen;
        let mut last_artist_req = self.last_artist_req;
        let mut show_profile_menu = self.show_profile_menu;
        let mut show_search_dropdown = self.show_search_dropdown;
        let mut context_menu = self.context_menu;
        let mut is_err = self.is_err;
        let mut status = self.status;
        let state = *self;

        let clean = artist_api::primary_artist_name(&artist_name);
        let active_prov = *self.active_provider.read();
        let mut resolved_sp_id = match active_prov {
            ActiveProvider::Spotify => {
                sp_id_hint.filter(|id| artist_api::is_valid_spotify_id(id))
            }
            ActiveProvider::Yandex => {
                sp_id_hint.filter(|id| yandex::is_ym_id(id))
            }
        };
        if resolved_sp_id.is_none() && !clean.is_empty() && active_prov == ActiveProvider::Spotify {
            let map = build_artist_id_map(&self.liked_cache.read(), &self.queue.read());
            resolved_sp_id = map.get(&clean.to_lowercase()).cloned();
        }
        if resolved_sp_id.is_none() && !clean.is_empty() {
            resolved_sp_id = self
                .search_tracks
                .read()
                .iter()
                .find(|t| {
                    let id_ok = match active_prov {
                        ActiveProvider::Spotify => artist_api::is_valid_spotify_id(&t.artist_id),
                        ActiveProvider::Yandex => yandex::is_ym_id(&t.artist_id),
                    };
                    id_ok
                        && artist_api::artist_names_match(
                            &artist_api::primary_artist_name(&t.artist),
                            &clean,
                        )
                })
                .map(|t| t.artist_id.clone());
        }
        if resolved_sp_id.is_none() && !clean.is_empty() {
            resolved_sp_id = self
                .search_catalog
                .read()
                .artists
                .iter()
                .find(|a| {
                    let id_ok = match active_prov {
                        ActiveProvider::Spotify => a
                            .spotify_id
                            .as_deref()
                            .map(artist_api::is_valid_spotify_id)
                            .unwrap_or(false),
                        ActiveProvider::Yandex => a
                            .spotify_id
                            .as_deref()
                            .map(yandex::is_ym_id)
                            .unwrap_or(false),
                    };
                    artist_api::artist_names_match(&a.name, &clean) && id_ok
                })
                .and_then(|a| a.spotify_id.clone());
        }

        eprintln!(
            "[NAV] open_artist id={} name=\"{}\"",
            resolved_sp_id.as_deref().unwrap_or("<empty>"),
            clean
        );

        let gen = artist_gen.read().wrapping_add(1);
        artist_gen.set(gen);
        last_artist_req.set((clean.clone(), resolved_sp_id.clone()));
        let mut unrel_sig = self.artist_unreleased;
        let mut unrel_for_sig = self.artist_unreleased_for;
        unrel_sig.set(LoadState::Idle);
        unrel_for_sig.set(String::new());

        let tok_opt = self.token.read().clone();
        // Закрываем меню/выпадашку поиска и явно переключаем экран на Artist
        show_profile_menu.set(false);
        show_search_dropdown.set(false);
        context_menu.set(None);
        self.navigate(Page::Artist);
        is_err.set(false);
        status.set(String::new());

        if clean.is_empty() && resolved_sp_id.is_none() {
            let msg = "Пустой ID и имя исполнителя.".to_string();
            eprintln!("[NAV] open_artist ERR: {msg}");
            artist_state.set(LoadState::Error(msg));
            return;
        }

        artist_state.set(LoadState::Loading);
        let provider_gen = self.provider_gen;
        let pgen = *provider_gen.read();

        // ВАЖНО: spawn_forever живёт в корневом ScopeId::APP — размонтирование SearchView/PlaylistView
        // или закрытие выпадашки верхнего поиска НИКОГДА не обрывает загрузку профиля артиста!
        spawn_forever(async move {
            let t0 = std::time::Instant::now();

            // В режиме Яндекс Музыки — строго API Яндекс Музыки (без запросов к Spotify/Deezer!)
            if active_prov == ActiveProvider::Yandex {
                let res = match tok_opt {
                    Some(library::Session::Yandex(ref ys)) => {
                        tokio::time::timeout(
                            std::time::Duration::from_secs(7),
                            yandex::fetch_artist_profile(&clean, resolved_sp_id.as_deref(), ys),
                        )
                        .await
                    }
                    _ => {
                        if *artist_gen.read() == gen && *provider_gen.read() == pgen {
                            artist_state.set(LoadState::Error(
                                "Войди в Яндекс Музыку для просмотра карточек артистов.".into(),
                            ));
                        }
                        return;
                    }
                };
                if *artist_gen.read() != gen || *provider_gen.read() != pgen {
                    return;
                }
                match res {
                    Ok(Ok(prof)) => {
                        state.push_recent(RecentItem::Artist {
                            name: prof.name.clone(),
                            sp_id: resolved_sp_id.clone(),
                            image_url: prof.image_url.clone(),
                        });
                        artist_state.set(LoadState::Ready(prof));
                        status.set(String::new());
                    }
                    Ok(Err(e)) => artist_state.set(LoadState::Error(e)),
                    Err(_) => artist_state.set(LoadState::Error(format!(
                        "Превышено время ожидания загрузки профиля «{clean}» из Яндекс Музыки."
                    ))),
                }
                return;
            }

            // 1. Мгновенная проверка кэша Spotify (0 мс)
            if let Some(cached) =
                artist_api::get_cached_artist_profile(&clean, resolved_sp_id.as_deref()).await
            {
                eprintln!(
                    "[NAV] open_artist OK (cache): name=\"{}\" tracks={} disco={} ({}ms)",
                    cached.name,
                    cached.top_tracks.len(),
                    cached.discography.len(),
                    t0.elapsed().as_millis()
                );
                if *artist_gen.read() == gen {
                    state.push_recent(RecentItem::Artist {
                        name: cached.name.clone(),
                        sp_id: resolved_sp_id.clone(),
                        image_url: cached.image_url.clone(),
                    });
                    artist_state.set(LoadState::Ready(cached));
                }
                return;
            }

            // 2. Жёсткий 6-секундный таймаут на всю цепочку (поиск ID + загрузка профиля)
            let load_fut = async {
                let mut sp_id = resolved_sp_id.clone();
                if sp_id.is_none() {
                    if let Some(ref tok) = tok_opt {
                        // Не тратим больше 2.2с на резолв Spotify ID, чтобы успеть загрузить профиль в рамках 6с
                        if let Ok(found) = tokio::time::timeout(
                            std::time::Duration::from_millis(2200),
                            library::search_artist_id(&clean, tok),
                        )
                        .await
                        {
                            sp_id = found;
                        }
                    }
                }
                let oauth_sess = tok_opt.as_ref().and_then(|s| s.oauth());
                let prof = artist_api::fetch_artist_profile_with_session(
                    &clean,
                    sp_id.as_deref(),
                    oauth_sess,
                )
                .await?;
                let verified_sp_id = prof
                    .top_tracks
                    .iter()
                    .find_map(|t| {
                        artist_api::is_valid_spotify_id(&t.track.artist_id)
                            .then(|| t.track.artist_id.clone())
                    })
                    .or_else(|| {
                        if prof.listeners_label == "слушателей в месяц"
                            || prof.listeners_label.contains("Spotify")
                        {
                            sp_id.clone()
                        } else {
                            None
                        }
                    });
                Ok::<(ArtistProfile, Option<String>), String>((prof, verified_sp_id))
            };

            let fetch_res = tokio::time::timeout(std::time::Duration::from_secs(6), load_fut).await;
            let elapsed_ms = t0.elapsed().as_millis();

            if *artist_gen.read() != gen || *provider_gen.read() != pgen {
                return;
            }

            match fetch_res {
                Ok(Ok((prof, final_sp_id))) => {
                    eprintln!(
                        "[NAV] open_artist OK: name=\"{}\" id={} tracks={} disco={} ({elapsed_ms}ms)",
                        prof.name,
                        final_sp_id.as_deref().unwrap_or("<deezer>"),
                        prof.top_tracks.len(),
                        prof.discography.len()
                    );
                    if final_sp_id.is_some() {
                        last_artist_req.set((clean.clone(), final_sp_id.clone()));
                    }
                    state.push_recent(RecentItem::Artist {
                        name: prof.name.clone(),
                        sp_id: final_sp_id,
                        image_url: prof.image_url.clone(),
                    });
                    artist_state.set(LoadState::Ready(prof));
                    status.set(String::new());
                }
                Ok(Err(e)) => {
                    eprintln!("[NAV] open_artist ERR: {e} ({elapsed_ms}ms)");
                    artist_state.set(LoadState::Error(e));
                }
                Err(_) => {
                    let msg = format!(
                        "Превышено время ожидания загрузки профиля «{clean}» (6с). Проверь интернет/VPN и нажми «Повторить»."
                    );
                    eprintln!("[NAV] open_artist ERR: timeout 6s for \"{clean}\" ({elapsed_ms}ms)");
                    artist_state.set(LoadState::Error(msg));
                }
            }
        });
    }

    pub fn run_search(&self, raw_query: String) {
        let mut show_search_dropdown = self.show_search_dropdown;
        show_search_dropdown.set(false);
        self.navigate(Page::Search);
        self.execute_search(raw_query, true);
    }

    /// Фоновый быстрый поиск для выпадашки в Topbar (без переключения страницы)
    pub fn run_search_background(&self, raw_query: String) {
        self.execute_search(raw_query, false);
    }

    fn execute_search(&self, raw_query: String, show_status: bool) {
        let mut search_query = self.search_query;
        let mut search_loading = self.search_loading;
        let mut search_tracks = self.search_tracks;
        let mut search_catalog = self.search_catalog;
        let mut search_unreleased = self.search_unreleased;
        let mut search_unreleased_loading = self.search_unreleased_loading;
        let mut status = self.status;

        let q = raw_query.trim().to_string();
        if show_status {
            search_query.set(q.clone());
        }
        if q.is_empty() {
            search_tracks.set(Vec::new());
            search_catalog.set(PublicSearchCatalog::default());
            search_unreleased.set(Vec::new());
            search_unreleased_loading.set(false);
            search_loading.set(false);
            return;
        }

        // Независимый фоновый поиск анрелизов на SoundCloud / YouTube (не тормозит основную выдачу!)
        if show_status {
            search_unreleased.set(Vec::new());
            search_unreleased_loading.set(true);
            let q_sc = q.clone();
            let sq_check = search_query;
            spawn_forever(async move {
                let unrel = crate::soundcloud::search_global_unreleased(&q_sc).await;
                if sq_check.read().trim() == q_sc {
                    search_unreleased.set(unrel);
                    search_unreleased_loading.set(false);
                }
            });
        }

        let tok_opt = self.token.read().clone();
        let active_prov = *self.active_provider.read();
        let provider_gen = self.provider_gen;
        let pgen = *provider_gen.read();
        search_loading.set(true);
        if show_status {
            eprintln!("[SpotiRust][search] Ищу «{q}»...");
        }
        spawn_forever(async move {
            // Режим Яндекс Музыки: параллельно ищем в Яндекс Музыке и Deezer API (таймаут 3с)
            // без запросов к Spotify — приоритет у Яндекса, недостающие треки/релизы добираем из Deezer!
            if active_prov == ActiveProvider::Yandex {
                let ym_fut = async {
                    match tok_opt {
                        Some(library::Session::Yandex(ref ys)) => yandex::search_all(&q, ys).await.ok(),
                        _ => None,
                    }
                };
                let (ym_res, dz_cat) = tokio::join!(
                    ym_fut,
                    artist_api::search_deezer_yandex_supplement(&q)
                );
                if *provider_gen.read() != pgen || search_query.read().trim() != q {
                    return;
                }
                let (mut tracks, mut catalog) = if let Some(res) = ym_res {
                    let artists = res
                        .artists
                        .into_iter()
                        .map(|a| artist_api::RelatedArtist {
                            name: a.name,
                            spotify_id: Some(a.id),
                            image_url: a.image_url,
                            fans_count: a.followers,
                        })
                        .collect();
                    let albums = res
                        .albums
                        .into_iter()
                        .map(|(album, release_year, record_type)| ArtistAlbum {
                            album,
                            release_year,
                            record_type,
                        })
                        .collect();
                    (
                        res.tracks.clone(),
                        PublicSearchCatalog {
                            tracks: res.tracks,
                            artists,
                            albums,
                            playlists: res.playlists,
                        },
                    )
                } else {
                    (Vec::new(), PublicSearchCatalog::default())
                };

                // Дедупликация и дополнение треков из Deezer (приоритет у Яндекса)
                let extra_tracks = yandex::dedup_tracks_against(dz_cat.tracks, &tracks);
                tracks.extend(extra_tracks.clone());
                catalog.tracks.extend(extra_tracks);

                // Дедупликация и дополнение альбомов/релизов из Deezer
                let mut seen_alb_keys: HashSet<String> = catalog
                    .albums
                    .iter()
                    .map(|a| artist_api::normalize_catalog_title(&a.album.name))
                    .filter(|s| !s.is_empty())
                    .collect();
                for dz_al in dz_cat.albums {
                    let key = artist_api::normalize_catalog_title(&dz_al.album.name);
                    if key.is_empty() || seen_alb_keys.insert(key) {
                        catalog.albums.push(dz_al);
                    }
                }

                // Дополнение артистов из Deezer (если артиста нет в выдаче Яндекса)
                for dz_ar in dz_cat.artists {
                    let exists = catalog
                        .artists
                        .iter()
                        .any(|a| artist_api::artist_names_match(&a.name, &dz_ar.name));
                    if !exists {
                        catalog.artists.push(dz_ar);
                    }
                }

                let q_trim = q.trim();
                let q_trim_lc = q_trim.to_lowercase();
                catalog.artists.sort_by_key(|a| {
                    if artist_api::artist_names_match(&a.name, q_trim) {
                        0u8
                    } else if a.name.to_lowercase().starts_with(&q_trim_lc) {
                        1u8
                    } else {
                        2u8
                    }
                });
                search_tracks.set(tracks);
                search_catalog.set(catalog);
                search_loading.set(false);
                if show_status {
                    status.set(String::new());
                }
                return;
            }

            let sp_fut = async {
                match tok_opt {
                    Some(t) if t.provider() == ActiveProvider::Spotify => {
                        library::search_all(&q, &t).await.ok()
                    }
                    _ => None,
                }
            };
            let (sp_res_opt, mut pub_cat) =
                tokio::join!(sp_fut, artist_api::search_public_catalog(&q));

            // Если пользователь уже ввёл другой запрос или сменил платформу — не перезаписываем
            if *provider_gen.read() != pgen || search_query.read().trim() != q {
                return;
            }

            let mut merged_tracks = pub_cat.tracks.clone();
            if let Some(sp_res) = sp_res_opt {
                if !sp_res.tracks.is_empty() {
                    merged_tracks = sp_res.tracks.clone();
                }

                // Собираем карту имя -> Spotify artist_id из artists.items и track.artists[0].id
                let mut sp_id_by_name: HashMap<String, String> = HashMap::new();
                for a in &sp_res.artists {
                    if artist_api::is_valid_spotify_id(&a.id) {
                        sp_id_by_name
                            .entry(a.name.to_lowercase())
                            .or_insert_with(|| a.id.clone());
                    }
                }
                for t in &sp_res.tracks {
                    if artist_api::is_valid_spotify_id(&t.artist_id) {
                        let primary = artist_api::primary_artist_name(&t.artist).to_lowercase();
                        if !primary.is_empty() {
                            sp_id_by_name
                                .entry(primary)
                                .or_insert_with(|| t.artist_id.clone());
                        }
                    }
                }

                // Подставляем реальные Spotify artist_id в найденных артистов
                let mut merged_artists: Vec<artist_api::RelatedArtist> = Vec::new();
                let mut seen_names: HashSet<String> = HashSet::new();

                let dz_img_by_name: HashMap<String, (String, u64)> = pub_cat
                    .artists
                    .iter()
                    .map(|a| (a.name.to_lowercase(), (a.image_url.clone(), a.fans_count)))
                    .collect();

                for sa in sp_res.artists {
                    let key = sa.name.to_lowercase();
                    if seen_names.insert(key.clone()) {
                        let (img, fans) = match dz_img_by_name.get(&key) {
                            Some((dz_img, dz_fans)) => (
                                if !sa.image_url.is_empty() { sa.image_url } else { dz_img.clone() },
                                if sa.followers > 0 { sa.followers } else { *dz_fans },
                            ),
                            None => (sa.image_url, sa.followers),
                        };
                        merged_artists.push(artist_api::RelatedArtist {
                            name: sa.name,
                            spotify_id: Some(sa.id),
                            image_url: img,
                            fans_count: fans,
                        });
                    }
                }

                for mut da in pub_cat.artists {
                    let key = da.name.to_lowercase();
                    if seen_names.insert(key.clone()) {
                        da.spotify_id = sp_id_by_name.get(&key).cloned();
                        merged_artists.push(da);
                    }
                }
                pub_cat.artists = merged_artists;

                // Альбомы и плейлисты из Spotify
                if !sp_res.albums.is_empty() {
                    let mut seen_albs: HashSet<String> = HashSet::new();
                    let mut merged_albs = Vec::new();
                    for (album, release_year, record_type) in sp_res.albums {
                        if seen_albs.insert(album.name.to_lowercase()) {
                            merged_albs.push(ArtistAlbum {
                                album,
                                release_year,
                                record_type,
                            });
                        }
                    }
                    for da in pub_cat.albums {
                        if seen_albs.insert(da.album.name.to_lowercase()) {
                            merged_albs.push(da);
                        }
                    }
                    pub_cat.albums = merged_albs;
                }
                if !sp_res.playlists.is_empty() {
                    pub_cat.playlists = sp_res.playlists;
                }
            }

            // Точные совпадения по имени артиста всегда поднимаем наверх (чтобы YASMI был выше Yasmine)
            let q_trim = q.trim();
            let q_trim_lc = q_trim.to_lowercase();
            pub_cat.artists.sort_by_key(|a| {
                if artist_api::artist_names_match(&a.name, q_trim) {
                    0u8
                } else if a.name.to_lowercase().starts_with(&q_trim_lc) {
                    1u8
                } else {
                    2u8
                }
            });

            search_tracks.set(merged_tracks);
            search_catalog.set(pub_cat);
            search_loading.set(false);
            if show_status {
                status.set(String::new());
            }
        });
    }

    pub fn start_my_wave(&self) {
        let mut show_login_modal = self.show_login_modal;
        let mut is_err = self.is_err;
        let mut status = self.status;
        let mut is_loading_track = self.is_loading_track;
        let mut is_playing = self.is_playing;
        let provider_gen = self.provider_gen;
        let pgen = *provider_gen.read();
        let active_prov = *self.active_provider.read();
        let state = *self;
        let Some(tok) = self.token.read().clone() else {
            show_login_modal.set(true);
            return;
        };
        media_controls::begin_bg_resolve_task();
        is_loading_track.set(true);
        is_playing.set(false);
        let pool = self.liked_cache.read().clone();
        let prov_name = active_prov.display_name();
        eprintln!("[SpotiRust][wave] Настраиваю «Мою волну» из {prov_name}...");
        spawn_forever(async move {
            match tokio::time::timeout(
                std::time::Duration::from_secs(15),
                library::generate_my_wave(&pool, &tok),
            )
            .await
            {
                Ok(Ok(wave)) => {
                    if *provider_gen.read() != pgen {
                        return;
                    }
                    if wave.is_empty() {
                        is_loading_track.set(false);
                        is_playing.set(false);
                        media_controls::end_bg_resolve_task();
                        state.show_toast("Не удалось подобрать треки для «Моей волны».", true);
                        return;
                    }
                    let cov = wave.first().map(|t| t.cover_url.clone()).unwrap_or_default();
                    let sub = match active_prov {
                        ActiveProvider::Spotify => "ПЕРСОНАЛЬНЫЙ МИКС • SPOTIFY".to_string(),
                        ActiveProvider::Yandex => "ПЕРСОНАЛЬНЫЙ МИКС • ЯНДЕКС МУЗЫКА".to_string(),
                    };
                    state.open_playlist_view(
                        "Моя волна".into(),
                        sub,
                        "Бесконечный поток треков, подобранный по твоему вкусу".into(),
                        cov,
                        false,
                        "wave".into(),
                        wave,
                        true,
                    );
                }
                Ok(Err(e)) => {
                    if *provider_gen.read() != pgen {
                        return;
                    }
                    is_loading_track.set(false);
                    is_playing.set(false);
                    media_controls::end_bg_resolve_task();
                    is_err.set(true);
                    status.set(e.clone());
                    state.show_toast(e, true);
                }
                Err(_) => {
                    if *provider_gen.read() != pgen {
                        return;
                    }
                    is_loading_track.set(false);
                    is_playing.set(false);
                    media_controls::end_bg_resolve_task();
                    state.show_toast("Таймаут загрузки «Моей волны» (15с). Попробуй ещё раз.", true);
                }
            }
        });
    }

    pub fn start_radio_for_track(&self, track: Track) {
        let mut status = self.status;
        let mut is_err = self.is_err;
        let state = *self;
        let Some(tok) = self.token.read().clone() else {
            self.open_artist(track.artist.clone(), Some(track.artist_id.clone()));
            return;
        };
        eprintln!("[SpotiRust][radio] Запускаю радио по треку «{}»...", track.title);
        spawn_forever(async move {
            match library::get_radio_for_track(&track, &tok).await {
                Ok(radio) if !radio.is_empty() => {
                    let cov = radio.first().map(|t| t.cover_url.clone()).unwrap_or_default();
                    state.open_playlist_view(
                        format!("Радио: {}", track.title),
                        format!("РАДИО • {}", track.artist),
                        "Похожие треки и исполнители".into(),
                        cov,
                        false,
                        format!("radio:{}", track.id),
                        radio,
                        true,
                    );
                }
                Ok(_) => {
                    is_err.set(true);
                    status.set("Не удалось подобрать радио для этого трека.".into());
                }
                Err(e) => {
                    is_err.set(true);
                    status.set(e);
                }
            }
        });
    }

    pub fn on_track_ended(&self) {
        // Таймер сна «До конца трека»
        if { *self.sleep_timer.read() } == SleepTimerMode::EndOfTrack {
            let mut st = self.sleep_timer;
            let mut rem = self.sleep_remaining_secs;
            let mut playing = self.is_playing;
            st.set(SleepTimerMode::Off);
            rem.set(0);
            playing.set(false);
            self.sync_auto_advance_guard();
            #[cfg(target_os = "ios")]
            self.pause_audio();
            #[cfg(not(target_os = "ios"))]
            let _ = document::eval("window.__spDeck?.sleepFadeOutAndPause()");
            self.sync_external_presence(0.0);
            self.show_toast("Таймер сна: воспроизведение остановлено", false);
            return;
        }

        let mut queue = self.queue;
        let state = *self;
        let cur = { *self.current_idx.read() };
        let len = { queue.read().len() };
        let rep = { *self.repeat_mode.read() };

        if let Some(idx) = cur {
            media_controls::begin_bg_resolve_task();
            if rep == RepeatMode::One && idx < len {
                self.play_from_queue(idx);
                return;
            }
            if idx + 1 < len {
                self.play_from_queue(idx + 1);
            } else if rep == RepeatMode::All && len > 0 {
                if { *self.shuffle_enabled.read() } && len > 1 {
                    let last_id = { queue.read().get(idx).map(|t| t.id.clone()) };
                    let mut list = { queue.read().clone() };
                    list.shuffle(&mut rand::thread_rng());
                    if last_id.as_deref() == list.first().map(|t| t.id.as_str()) && list.len() > 1 {
                        list.swap(0, 1);
                    }
                    queue.set(list);
                }
                self.play_from_queue(0);
            } else if *self.autoplay_wave.read() {
                let last_opt = { self.current_track.read().clone() };
                let tok_opt = { self.token.read().clone() };
                let is_wave_pl = { self.active_playlist_id.read().as_str() == "wave" };
                let provider_gen = self.provider_gen;
                let pgen = { *provider_gen.read() };
                let existing_snap = { queue.read().clone() };
                if let Some(last) = last_opt {
                    let mut playing_sig = self.is_playing;
                    spawn_forever(async move {
                        let more = library::get_autoplay_recommendations(
                            &last,
                            tok_opt.as_ref(),
                            is_wave_pl,
                            &existing_snap,
                        )
                        .await;
                        if { *provider_gen.read() } != pgen {
                            return;
                        }
                        if more.is_empty() {
                            playing_sig.set(false);
                            media_controls::end_bg_resolve_task();
                            state.stop_audio_for_gen(None, "''");
                            state.sync_external_presence(0.0);
                            return;
                        }
                        let mut q = { queue.read().clone() };
                        let unique_more = yandex::dedup_tracks_against(more, &q);
                        if !unique_more.is_empty() {
                            let next_start = q.len();
                            q.extend(unique_more);
                            queue.set(q);
                            state.play_from_queue(next_start);
                        } else {
                            playing_sig.set(false);
                            media_controls::end_bg_resolve_task();
                            state.stop_audio_for_gen(None, "''");
                            state.sync_external_presence(0.0);
                        }
                    });
                } else {
                    let mut playing = self.is_playing;
                    playing.set(false);
                    media_controls::end_bg_resolve_task();
                    self.stop_audio_for_gen(None, "''");
                    self.sync_external_presence(0.0);
                }
            } else {
                let mut playing = self.is_playing;
                playing.set(false);
                media_controls::end_bg_resolve_task();
                self.stop_audio_for_gen(None, "''");
                self.sync_external_presence(0.0);
            }
        }
    }

    pub fn toggle_play(&self) {
        media_controls::trigger_haptic(0);
        if *self.is_loading_track.read() {
            self.cancel_playback_tasks();
            let mut play_gen = self.play_gen;
            let next_gen = play_gen.read().wrapping_add(1);
            play_gen.set(next_gen);
            let mut loading = self.is_loading_track;
            let mut playing = self.is_playing;
            loading.set(false);
            playing.set(false);
            media_controls::end_bg_resolve_task();
            self.pause_audio();
            self.sync_external_presence(0.0);
            return;
        }
        #[cfg(target_os = "ios")]
        {
            let mut playing = self.is_playing;
            if *playing.read() {
                playing.set(false);
                crate::ios_audio_engine::pause();
                let _ = document::eval("window.__spDeck?.syncNativePlayState?.(false)");
            } else if self.current_track.read().is_some() {
                playing.set(true);
                crate::ios_audio_engine::resume();
                let _ = document::eval("window.__spDeck?.syncNativePlayState?.(true)");
            } else {
                self.retry_or_play_current_track();
            }
        }
        #[cfg(not(target_os = "ios"))]
        {
            let _ = document::eval("window.__spDeck?.toggle()");
        }
    }

    pub fn retry_or_play_current_track(&self) {
        if *self.is_loading_track.read() {
            return;
        }
        let idx_opt = { *self.current_idx.read() };
        if let Some(idx) = idx_opt {
            self.play_from_queue(idx);
        } else if !self.queue.read().is_empty() {
            self.play_from_queue(0);
        }
    }

    pub fn load_current_clip(&self) {
        let Some(track) = self.current_track.read().clone() else {
            return;
        };
        if self.current_clip.read().is_some() || *self.clip_loading.read() {
            return;
        }
        let mut clip_loading = self.clip_loading;
        let mut current_clip = self.current_clip;
        let play_gen = self.play_gen;
        let gen = *play_gen.read();
        clip_loading.set(true);

        spawn_forever(async move {
            let res = tokio::time::timeout(
                std::time::Duration::from_secs(12),
                audio_source::resolve_music_video(
                    &track.id,
                    &track.artist,
                    &track.title,
                    track.duration_ms,
                ),
            )
            .await;

            if *play_gen.read() == gen {
                if let Ok(info_opt) = res {
                    current_clip.set(info_opt);
                } else {
                    current_clip.set(None);
                }
                clip_loading.set(false);
            }
        });
    }

    pub fn reload_current_clip(&self) {
        let track_opt = self.current_track.read().clone();
        let mut current_clip = self.current_clip;
        let mut clip_loading = self.clip_loading;
        current_clip.set(None);
        clip_loading.set(false);
        let state = *self;
        if let Some(tr) = track_opt {
            spawn_forever(async move {
                audio_source::invalidate_clip_cache(&tr.id, &tr.artist, &tr.title).await;
                state.load_current_clip();
            });
        } else {
            self.load_current_clip();
        }
    }

    /// Авто-фолбэк: 1 автоматический повтор загрузки прямого MP4 с запасного источника
    /// (Piped / Invidious / альтернативные InnerTube-клиенты), если первый MP4 не завёлся.
    pub fn retry_clip_mp4_fallback(&self, video_id: String) {
        let vid = video_id.trim().to_string();
        if vid.is_empty() {
            return;
        }
        let mut current_clip = self.current_clip;
        let mut clip_loading = self.clip_loading;
        let play_gen = self.play_gen;
        let gen = *play_gen.read();
        clip_loading.set(true);

        spawn_forever(async move {
            let backup_url = tokio::time::timeout(
                std::time::Duration::from_secs(7),
                audio_source::resolve_music_video_fallback_mp4(&vid),
            )
            .await
            .ok()
            .flatten();

            if *play_gen.read() == gen {
                let mut cur = current_clip.read().clone();
                if let Some(ref mut info) = cur {
                    if info.video_id == vid {
                        info.stream_url = backup_url;
                    }
                }
                current_clip.set(cur);
                clip_loading.set(false);
            }
        });
    }

    pub fn open_clip_view(&self) {
        let mut lyrics_tab = self.lyrics_tab;
        lyrics_tab.set(1);
        self.navigate(Page::Lyrics);
        self.load_current_clip();
    }

    pub fn set_crossfade(&self, sec: u32) {
        let mut cf = self.crossfade_secs;
        let clamped = sec.min(12);
        cf.set(clamped);
        #[cfg(target_os = "ios")]
        crate::ios_audio_engine::set_crossfade_secs(clamped);
        let _ = document::eval(&format!("window.__spDeck?.setCrossfade({clamped})"));
        self.persist_config();
    }

    pub fn set_automix_enabled(&self, enabled: bool) {
        let mut am = self.automix_enabled;
        am.set(enabled);
        #[cfg(target_os = "ios")]
        crate::ios_audio_engine::set_automix_enabled(enabled);
        self.persist_config();
    }

    pub fn set_gapless(&self, enabled: bool) {
        let mut gl = self.gapless_enabled;
        gl.set(enabled);
        #[cfg(target_os = "ios")]
        crate::ios_audio_engine::set_gapless_enabled(enabled);
        let js_val = if enabled { "true" } else { "false" };
        let _ = document::eval(&format!("window.__spDeck?.setGapless({js_val})"));
        self.persist_config();
    }

    pub fn set_volume(&self, pct: u32) {
        let mut v_sig = self.volume_pct;
        let mut m_sig = self.is_muted;
        let clamped = pct.min(100);
        v_sig.set(clamped);
        m_sig.set(clamped == 0);
        #[cfg(target_os = "ios")]
        crate::ios_audio_engine::set_volume_pct(clamped);
        let _ = document::eval(&format!("window.__spDeck?.setVolume({clamped})"));
        self.persist_config();
    }

    pub fn toggle_mute(&self) {
        let mut m_sig = self.is_muted;
        let next = !*m_sig.read();
        m_sig.set(next);
        let v: u32 = if next { 0 } else { *self.volume_pct.read() };
        #[cfg(target_os = "ios")]
        crate::ios_audio_engine::set_volume_pct(v);
        let _ = document::eval(&format!("window.__spDeck?.setVolume({v})"));
    }

    pub fn set_viz_intensity(&self, pct: u32) {
        let mut viz = self.viz_intensity;
        let clamped = pct.min(100);
        viz.set(clamped);
        let _ = document::eval(&format!("window.__spViz?.setIntensity({clamped})"));
    }

    pub fn save_viz_intensity(&self) {
        let val = (*self.viz_intensity.read()).min(100);
        let mut cfg = auth::load_config();
        cfg.viz_intensity = val;
        auth::save_config(&cfg);
    }

    pub fn open_track_menu(&self, track: Track, x: f64, y: f64) {
        let mut ctx = self.context_menu;
        ctx.set(Some(TrackMenuState { track, x, y }));
    }

    pub fn check_updates_now(&self) {
        let mut available_update = self.available_update;
        let mut update_status = self.update_status;
        let repo = self.update_repo_input.read().clone();
        let auto = *self.auto_check_updates.read();
        let mut cfg = auth::load_config();
        cfg.update_repo = repo.trim().to_string();
        cfg.auto_check_updates = auto;
        auth::save_config(&cfg);

        update_status.set("Проверяю обновления на GitHub Releases...".into());
        spawn_forever(async move {
            match crate::updater::check_for_updates(&repo).await {
                Ok(Some(info)) => {
                    update_status.set(format!("Найдена новая версия v{}!", info.version));
                    available_update.set(Some(info));
                }
                Ok(None) => {
                    available_update.set(None);
                    update_status.set(format!(
                        "Установлена актуальная версия v{}.",
                        crate::updater::CURRENT_VERSION
                    ));
                }
                Err(e) => {
                    update_status.set(e);
                }
            }
        });
    }

    pub fn install_update_now(&self) {
        let mut update_status = self.update_status;
        let mut is_downloading = self.is_downloading_update;
        if *is_downloading.read() {
            return;
        }
        let Some(info) = self.available_update.read().clone() else {
            return;
        };
        is_downloading.set(true);
        update_status.set(format!("Скачиваю v{}...", info.version));
        spawn_forever(async move {
            let res = crate::updater::download_and_install_update(&info, |done, total| {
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

            is_downloading.set(false);
            if let Err(e) = res {
                update_status.set(e);
            } else {
                update_status.set("Обновление загружено — запускаю установщик...".into());
            }
        });
    }
}

/// Генерирует уникальный стабильный Dioxus `key` строго по `track.id` (никогда по `idx`!),
/// с безопасным суффиксом `#N` только если в том же плейлисте встретился дубликат с тем же `id`.
pub fn unique_track_row_key(seen: &mut HashMap<String, usize>, track_id: &str) -> String {
    let base = track_id.trim();
    let count = seen.entry(base.to_string()).or_insert(0);
    let cur = *count;
    *count += 1;
    if cur == 0 {
        base.to_string()
    } else {
        format!("{base}#{cur}")
    }
}

/// Находит индекс трека в очереди строго по `track.id` (с фолбэком на `artist + title`, только если `id` пустой).
pub fn find_track_index_by_id(queue: &[Track], target: &Track) -> Option<usize> {
    let tid = target.id.trim();
    if !tid.is_empty() {
        queue.iter().position(|t| t.id == tid)
    } else {
        queue
            .iter()
            .position(|t| t.title == target.title && t.artist == target.artist)
    }
}

#[cfg(test)]
mod thumb_tests {
    use super::{find_track_index_by_id, thumb_cover_url, unique_track_row_key};
    use crate::spotify::Track;
    use std::collections::HashMap;

    #[test]
    fn track_id_lookup_and_unique_keys_survive_sort_filter_and_shuffle() {
        let kizaru = Track {
            id: "ym:1001".into(),
            title: "Мне это не нужно".into(),
            artist: "kizaru".into(),
            artist_id: "ym_a:1".into(),
            album_id: "ym_al:1".into(),
            album_name: "Album 1".into(),
            duration_ms: 160_000,
            cover_url: String::new(),
        };
        let lil_maru = Track {
            id: "ym:2002".into(),
            title: "Would You".into(),
            artist: "lil maru".into(),
            artist_id: "ym_a:2".into(),
            album_id: "ym_al:2".into(),
            album_name: "Album 2".into(),
            duration_ms: 145_000,
            cover_url: String::new(),
        };
        let other = Track {
            id: "ym:3003".into(),
            title: "Another Track".into(),
            artist: "Artist".into(),
            artist_id: "ym_a:3".into(),
            album_id: "ym_al:3".into(),
            album_name: "Album 3".into(),
            duration_ms: 180_000,
            cover_url: String::new(),
        };

        // 1. Unique keys strictly equal track.id (no index suffix), and duplicates are disambiguated
        let mut seen = HashMap::new();
        assert_eq!(unique_track_row_key(&mut seen, &kizaru.id), "ym:1001");
        assert_eq!(unique_track_row_key(&mut seen, &lil_maru.id), "ym:2002");
        assert_eq!(unique_track_row_key(&mut seen, &kizaru.id), "ym:1001#1");

        // 2. After filtering/sorting/shuffling, lookup by track.id ALWAYS resolves lil maru, never kizaru
        let mut queue = vec![kizaru.clone(), other.clone(), lil_maru.clone()];
        assert_eq!(find_track_index_by_id(&queue, &lil_maru), Some(2));

        // Simulate sort/shuffle/insert above lil maru
        queue.reverse();
        assert_eq!(find_track_index_by_id(&queue, &lil_maru), Some(0));
        assert_eq!(queue[find_track_index_by_id(&queue, &lil_maru).unwrap()].title, "Would You");

        queue.insert(0, kizaru.clone());
        let pos = find_track_index_by_id(&queue, &lil_maru).unwrap();
        assert_eq!(pos, 1);
        assert_eq!(queue[pos].id, "ym:2002");
        assert_eq!(queue[pos].title, "Would You");
    }

    #[test]
    fn test_thumb_cover_url_rewrites() {
        assert_eq!(
            thumb_cover_url("https://i.scdn.co/image/ab67616d0000b273abcdef1234", true),
            "https://i.scdn.co/image/ab67616d00004851abcdef1234"
        );
        assert_eq!(
            thumb_cover_url("https://i.scdn.co/image/ab67616d0000b273abcdef1234", false),
            "https://i.scdn.co/image/ab67616d00001e02abcdef1234"
        );
        assert_eq!(
            thumb_cover_url("https://avatars.yandex.net/get-music-content/123/abc/600x600", true),
            "https://avatars.yandex.net/get-music-content/123/abc/100x100"
        );
        assert_eq!(
            thumb_cover_url("https://avatars.yandex.net/get-music-content/123/abc/600x600", false),
            "https://avatars.yandex.net/get-music-content/123/abc/200x200"
        );
        assert_eq!(
            thumb_cover_url("https://i1.sndcdn.com/artworks-xyz-t500x500.jpg", true),
            "https://i1.sndcdn.com/artworks-xyz-large.jpg"
        );
        assert_eq!(thumb_cover_url("", true), "");
    }
}
