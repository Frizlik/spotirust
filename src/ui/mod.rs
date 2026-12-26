pub mod album;
pub mod artist;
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
pub mod styles;
pub mod topbar;

use crate::artist::{self as artist_api, ArtistAlbum, ArtistProfile, ArtistSummary, PublicSearchCatalog};
use crate::audio_source;
use crate::auth;
use crate::library;
use crate::lyrics::{self as lyrics_api, LyricsData};
use crate::spotify::{Album, Playlist, Track};
use crate::updater::UpdateInfo;
use dioxus::prelude::*;
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Home,
    Search,
    Library,
    Playlist,
    Artist,
    Album,
    Lyrics,
    Settings,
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

    // Авторизация и обновления
    pub token: Signal<Option<library::Session>>,
    pub user_name: Signal<Option<String>>,
    pub show_login_modal: Signal<bool>,
    pub show_update_modal: Signal<bool>,
    pub client_id_input: Signal<String>,
    pub spdc_input: Signal<String>,
    pub update_repo_input: Signal<String>,
    pub auto_check_updates: Signal<bool>,
    pub available_update: Signal<Option<UpdateInfo>>,
    pub update_status: Signal<String>,
    pub is_downloading_update: Signal<bool>,

    // Аудиодвижок
    pub crossfade_secs: Signal<u32>,
    pub gapless_enabled: Signal<bool>,
    pub volume_pct: Signal<u32>,
    pub is_muted: Signal<bool>,
    pub current_track: Signal<Option<Track>>,
    pub current_idx: Signal<Option<usize>>,
    pub play_gen: Signal<u64>,
    pub is_playing: Signal<bool>,
    pub autoplay_wave: Signal<bool>,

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
        menu_sig.set(false);
        dd_sig.set(false);
        ctx_sig.set(None);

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
    }

    pub fn go_back(&self) {
        let mut pos_sig = self.nav_pos;
        let pos = *pos_sig.read();
        if pos > 0 {
            pos_sig.set(pos - 1);
        }
    }

    pub fn go_forward(&self) {
        let mut pos_sig = self.nav_pos;
        let pos = *pos_sig.read();
        let len = self.nav_history.read().len();
        if pos + 1 < len {
            pos_sig.set(pos + 1);
        }
    }

    pub fn is_liked(&self, track_id: &str) -> bool {
        self.liked_ids.read().contains(track_id)
    }

    pub fn toggle_like(&self, track: Track) {
        let mut ids_sig = self.liked_ids;
        let mut cache_sig = self.liked_cache;
        let mut ids = ids_sig.read().clone();
        let mut list = cache_sig.read().clone();
        if ids.remove(&track.id) {
            list.retain(|t| t.id != track.id);
        } else {
            ids.insert(track.id.clone());
            list.insert(0, track);
        }
        ids_sig.set(ids);
        cache_sig.set(list);
    }

    pub fn add_to_queue(&self, track: Track) {
        let mut q_sig = self.queue;
        let mut status_sig = self.status;
        let mut err_sig = self.is_err;
        let mut q = q_sig.read().clone();
        let insert_at = (*self.current_idx.read())
            .map(|i| (i + 1).min(q.len()))
            .unwrap_or(q.len());
        q.insert(insert_at, track.clone());
        q_sig.set(q);
        err_sig.set(false);
        status_sig.set(format!("Добавлено в очередь: {} — {}", track.artist, track.title));
    }

    pub fn remove_from_queue(&self, idx: usize) {
        let mut q_sig = self.queue;
        let mut cur_sig = self.current_idx;
        let mut q = q_sig.read().clone();
        if idx >= q.len() {
            return;
        }
        q.remove(idx);
        let cur_opt = *cur_sig.read();
        if let Some(cur) = cur_opt {
            if idx < cur {
                cur_sig.set(Some(cur.saturating_sub(1)));
            }
        }
        q_sig.set(q);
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

    pub fn sync_all(&self, tok: library::Session) {
        let mut is_err = self.is_err;
        let mut status = self.status;
        let mut user_name = self.user_name;
        let mut playlists = self.playlists;
        let mut new_releases = self.new_releases;
        let mut saved_albums = self.saved_albums;
        let mut made_for_you = self.made_for_you;
        let mut liked_cache = self.liked_cache;
        let mut liked_ids = self.liked_ids;
        spawn_forever(async move {
            is_err.set(false);
            status.set("Синхронизирую медиатеку Spotify...".into());
            user_name.set(library::get_profile_name(&tok).await);

            if let Ok(pls) = library::get_all_user_playlists(&tok).await {
                playlists.set(pls);
            }
            if let Ok(rel) = library::get_new_releases(&tok).await {
                saved_albums.set(rel.clone());
                new_releases.set(rel);
            }
            let mixes = library::get_made_for_you_mixes(&tok).await;
            made_for_you.set(mixes);

            match library::get_all_liked_tracks(&tok, |loaded, total| {
                status.set(format!("Синхронизация «Любимых треков»: {loaded} / {total}..."));
            })
            .await
            {
                Ok(all_liked) => {
                    let ids: HashSet<String> = all_liked.iter().map(|t| t.id.clone()).collect();
                    liked_ids.set(ids);
                    liked_cache.set(all_liked);
                    is_err.set(false);
                    // Убираем зелёную плашку статуса, когда всё уже загружено
                    status.set(String::new());
                }
                Err(e) => {
                    is_err.set(true);
                    status.set(format!("Ошибка загрузки треков: {e}"));
                }
            }
        });
    }

    pub fn play_from_queue(&self, idx: usize) {
        let mut current_idx = self.current_idx;
        let mut current_track = self.current_track;
        let mut current_artist_summary = self.current_artist_summary;
        let mut current_lyrics = self.current_lyrics;
        let mut lyrics_loading = self.lyrics_loading;
        let mut current_audio_source = self.current_audio_source;
        let mut current_clip = self.current_clip;
        let mut clip_loading = self.clip_loading;
        let mut recent_tracks = self.recent_tracks;
        let mut play_gen = self.play_gen;
        let mut is_playing = self.is_playing;
        let mut is_err = self.is_err;
        let mut status = self.status;
        let queue_sig = self.queue;
        let liked_sig = self.liked_cache;
        let state = *self;

        let list = queue_sig.read().clone();
        let Some(track) = list.get(idx).cloned() else {
            return;
        };

        let gen = play_gen.read().wrapping_add(1);
        play_gen.set(gen);
        // Немедленно отменяем устаревший preloadNext и очищаем вторую деку до начала резолва
        let _ = document::eval(&format!("window.__spDeck?.beginRequest({gen})"));
        current_idx.set(Some(idx));
        current_track.set(Some(track.clone()));
        current_lyrics.set(None);
        lyrics_loading.set(true);
        current_clip.set(None);
        clip_loading.set(false);
        current_audio_source.set(String::new());
        is_err.set(false);
        status.set(format!("Загружаю: {} — {}...", track.artist, track.title));

        if self.current_page() == Page::Lyrics
            && (*self.lyrics_tab.read() == 1 || *self.clip_mode_bg.read())
        {
            state.load_current_clip();
        }

        // Добавляем в «Недавно прослушанные» и «Недавние»
        let mut rec = recent_tracks.read().clone();
        rec.retain(|t| t.id != track.id);
        rec.insert(0, track.clone());
        rec.truncate(20);
        recent_tracks.set(rec);
        self.push_recent(RecentItem::Track(track.clone()));

        // Карточка «Об исполнителе» с реальными слушателями Spotify
        let artist_for_card = track.artist.clone();
        let artist_id_for_card = if artist_api::is_valid_spotify_id(&track.artist_id) {
            Some(track.artist_id.clone())
        } else {
            build_artist_id_map(&liked_sig.read(), &queue_sig.read())
                .get(&artist_api::primary_artist_name(&track.artist).to_lowercase())
                .cloned()
        };
        spawn_forever(async move {
            let summary =
                artist_api::fetch_artist_summary(&artist_for_card, artist_id_for_card.as_deref())
                    .await;
            if *play_gen.read() == gen {
                current_artist_summary.set(summary);
            }
        });

        // Синхронизированный текст песни
        let lyr_art = track.artist.clone();
        let lyr_title = track.title.clone();
        let lyr_dur = track.duration_ms / 1000;
        spawn_forever(async move {
            let lyr = lyrics_api::fetch_lyrics(&lyr_art, &lyr_title, lyr_dur).await;
            if *play_gen.read() == gen {
                current_lyrics.set(lyr);
                lyrics_loading.set(false);
            }
        });

        // Резолв трека (параллельная гонка JioSaavn + YouTube VISIONOS InnerTube, цель < 1–1.5с)
        let track_dur_ms = track.duration_ms;
        let track_id_for_src = track.id.clone();
        spawn_forever(async move {
            match audio_source::resolve_audio_url(
                &track_id_for_src,
                &track.artist,
                &track.title,
                track_dur_ms,
            )
            .await
            {
                Ok(sourced) => {
                    if *play_gen.read() != gen {
                        return;
                    }
                    if let Ok(sourced_json) = serde_json::to_string(&sourced) {
                        current_audio_source.set(format!("{} • Direct", sourced.provider));
                        let _ = document::eval(&format!(
                            "window.__spDeck?.playNow({sourced_json}, {gen})"
                        ));
                        is_playing.set(true);
                        status.set(String::new());
                    }

                    let next_list = queue_sig.read().clone();
                    if let Some(next_tr) = next_list.get(idx + 1).cloned() {
                        spawn_forever(async move {
                            if let Ok(next_sourced) = audio_source::resolve_audio_url(
                                &next_tr.id,
                                &next_tr.artist,
                                &next_tr.title,
                                next_tr.duration_ms,
                            )
                            .await
                            {
                                if *play_gen.read() != gen {
                                    return;
                                }
                                if let Ok(njson) = serde_json::to_string(&next_sourced) {
                                    let _ = document::eval(&format!(
                                        "window.__spDeck?.preloadNext({njson}, {gen})"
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
        let cached = self.liked_cache.read().clone();
        if !cached.is_empty() {
            let owner = self
                .user_name
                .read()
                .clone()
                .unwrap_or_else(|| "Моя медиатека".into());
            self.open_playlist_view(
                "Любимые треки".into(),
                format!("Плейлист • {owner}"),
                "Твои сохранённые треки из Spotify".into(),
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
        if let Some(t) = self.token.read().clone() {
            let pid = pl.id.clone();
            let pname = pl.name.clone();
            let powner = pl.owner.clone();
            let pcover = pl.cover_url.clone();
            is_err.set(false);
            status.set(format!("Загружаю «{pname}»..."));
            spawn_forever(async move {
                match library::get_all_playlist_tracks(&pid, &t, |loaded, total| {
                    status.set(format!("Загружаю «{pname}»: {loaded} / {total}..."));
                })
                .await
                {
                    Ok(res) => {
                        status.set(String::new());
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
        let mut queue = self.queue;
        let mut queue_title = self.queue_title;
        let mut queue_cover = self.queue_cover;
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

        // ВАЖНО: spawn_forever привязан к корневому ScopeId::APP, поэтому размонтирование PlaylistView/SearchView
        // при navigate(Page::Album) НИКОГДА не отменяет загрузку альбома!
        spawn_forever(async move {
            let t0 = std::time::Instant::now();
            let fut = async {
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

            if *album_gen.read() != gen {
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
                    let cov_for_play = data.album.cover_url.clone();
                    album_state.set(LoadState::Ready(data));
                    if req.autoplay && !tracks_for_play.is_empty() {
                        queue.set(tracks_for_play);
                        queue_title.set(name_for_play);
                        queue_cover.set(cov_for_play);
                        state.play_from_queue(0);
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
        let mut resolved_sp_id = sp_id_hint.filter(|id| artist_api::is_valid_spotify_id(id));
        if resolved_sp_id.is_none() && !clean.is_empty() {
            let map = build_artist_id_map(&self.liked_cache.read(), &self.queue.read());
            resolved_sp_id = map.get(&clean.to_lowercase()).cloned();
        }
        if resolved_sp_id.is_none() && !clean.is_empty() {
            let clean_lc = clean.to_lowercase();
            resolved_sp_id = self
                .search_tracks
                .read()
                .iter()
                .find(|t| {
                    artist_api::is_valid_spotify_id(&t.artist_id)
                        && artist_api::primary_artist_name(&t.artist).to_lowercase() == clean_lc
                })
                .map(|t| t.artist_id.clone());
        }

        eprintln!(
            "[NAV] open_artist id={} name=\"{}\"",
            resolved_sp_id.as_deref().unwrap_or("<empty>"),
            clean
        );

        let gen = artist_gen.read().wrapping_add(1);
        artist_gen.set(gen);
        last_artist_req.set((clean.clone(), resolved_sp_id.clone()));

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

        // ВАЖНО: spawn_forever живёт в корневом ScopeId::APP — размонтирование SearchView/PlaylistView
        // или закрытие выпадашки верхнего поиска НИКОГДА не обрывает загрузку профиля артиста!
        spawn_forever(async move {
            let t0 = std::time::Instant::now();

            // 1. Мгновенная проверка кэша (0 мс)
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
                Ok::<(ArtistProfile, Option<String>), String>((prof, sp_id))
            };

            let fetch_res = tokio::time::timeout(std::time::Duration::from_secs(6), load_fut).await;
            let elapsed_ms = t0.elapsed().as_millis();

            if *artist_gen.read() != gen {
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
        let mut status = self.status;
        let mut is_err = self.is_err;

        let q = raw_query.trim().to_string();
        if show_status {
            search_query.set(q.clone());
        }
        if q.is_empty() {
            search_tracks.set(Vec::new());
            search_catalog.set(PublicSearchCatalog::default());
            search_loading.set(false);
            return;
        }

        let tok_opt = self.token.read().clone();
        search_loading.set(true);
        if show_status {
            is_err.set(false);
            status.set(format!("Ищу «{q}»..."));
        }
        spawn_forever(async move {
            let sp_fut = async {
                match tok_opt {
                    Some(t) => library::search_all(&q, &t).await.ok(),
                    None => None,
                }
            };
            let (sp_res_opt, mut pub_cat) =
                tokio::join!(sp_fut, artist_api::search_public_catalog(&q));

            // Если пользователь уже ввёл другой запрос — не перезаписываем более свежие результаты
            if search_query.read().trim() != q {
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
        let state = *self;
        let Some(tok) = self.token.read().clone() else {
            show_login_modal.set(true);
            return;
        };
        let pool = self.liked_cache.read().clone();
        is_err.set(false);
        status.set("Настраиваю «Мою волну» из Spotify...".into());
        spawn_forever(async move {
            match library::generate_my_wave(&pool, &tok).await {
                Ok(wave) => {
                    let cov = wave.first().map(|t| t.cover_url.clone()).unwrap_or_default();
                    status.set(String::new());
                    state.open_playlist_view(
                        "Моя волна".into(),
                        "ПЕРСОНАЛЬНЫЙ МИКС • SPOTIFY".into(),
                        "Бесконечный поток треков, подобранный по твоему вкусу".into(),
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
    }

    pub fn start_radio_for_track(&self, track: Track) {
        let mut status = self.status;
        let mut is_err = self.is_err;
        let state = *self;
        let Some(tok) = self.token.read().clone() else {
            self.open_artist(track.artist.clone(), Some(track.artist_id.clone()));
            return;
        };
        is_err.set(false);
        status.set(format!("Запускаю радио по треку «{}»...", track.title));
        spawn_forever(async move {
            match library::get_radio_for_track(&track, &tok).await {
                Ok(radio) if !radio.is_empty() => {
                    let cov = radio.first().map(|t| t.cover_url.clone()).unwrap_or_default();
                    status.set(String::new());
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
        let mut queue = self.queue;
        let state = *self;
        let cur = *self.current_idx.read();
        let len = queue.read().len();
        if let Some(idx) = cur {
            if idx + 1 < len {
                self.play_from_queue(idx + 1);
            } else if *self.autoplay_wave.read() {
                if let (Some(last), Some(tok)) =
                    (self.current_track.read().clone(), self.token.read().clone())
                {
                    spawn_forever(async move {
                        if let Ok(more) = library::get_radio_for_track(&last, &tok).await {
                            if !more.is_empty() {
                                let next_start = queue.read().len();
                                let mut q = queue.read().clone();
                                q.extend(more);
                                queue.set(q);
                                state.play_from_queue(next_start);
                            }
                        }
                    });
                }
            }
        }
    }

    pub fn toggle_play(&self) {
        let _ = document::eval("window.__spDeck?.toggle()");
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
        let mut current_clip = self.current_clip;
        let mut clip_loading = self.clip_loading;
        current_clip.set(None);
        clip_loading.set(false);
        self.load_current_clip();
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
        let _ = document::eval(&format!("window.__spDeck?.setCrossfade({clamped})"));
    }

    pub fn set_gapless(&self, enabled: bool) {
        let mut gl = self.gapless_enabled;
        gl.set(enabled);
        let js_val = if enabled { "true" } else { "false" };
        let _ = document::eval(&format!("window.__spDeck?.setGapless({js_val})"));
    }

    pub fn set_volume(&self, pct: u32) {
        let mut v_sig = self.volume_pct;
        let mut m_sig = self.is_muted;
        let clamped = pct.min(100);
        v_sig.set(clamped);
        m_sig.set(clamped == 0);
        let _ = document::eval(&format!("window.__spDeck?.setVolume({clamped})"));
    }

    pub fn toggle_mute(&self) {
        let mut m_sig = self.is_muted;
        let next = !*m_sig.read();
        m_sig.set(next);
        let v: u32 = if next { 0 } else { *self.volume_pct.read() };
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
