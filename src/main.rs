#![cfg_attr(all(not(debug_assertions), target_os = "windows"), windows_subsystem = "windows")]

mod artist;
mod audio_source;
mod auth;
mod beatmatch;
mod cinema;
mod cookies;
mod desktop_tray;
mod discord_rpc;
mod http_client;
mod ios_audio_engine;
mod ios_widget;
mod library;
mod local_files;
mod lyrics;
mod media_controls;
mod share_card;
mod soundcloud;
mod spotify;
mod stats;
mod ui;
mod updater;
mod webapi;
mod webview_guard;
mod yandex;

use artist::{ArtistProfile, ArtistSummary, PublicSearchCatalog};
use auth::ActiveProvider;
use dioxus::prelude::*;
use lyrics::LyricsData;
use spotify::{Album, Playlist, Track};
use std::collections::HashSet;
use ui::album::AlbumView;
use ui::artist::ArtistView;
use ui::cinema::CinemaView;
use ui::home::HomeView;
use ui::icons::*;
use ui::lyrics::LyricsView;
use ui::mobile_player::{MobileChrome, MobileLibraryView};
use ui::player_bar::PlayerBar;
use ui::playlist::PlaylistView;
use ui::right_panel::RightPanel;
use ui::search::SearchView;
use ui::settings::SettingsView;
use ui::sidebar::Sidebar;
use ui::stats::StatsView;
use ui::styles::STYLE;
use ui::topbar::Topbar;
use ui::{
    build_artist_id_map, now_unix_secs, AlbumLoadRequest, AlbumViewData, AppState, LeftFilter,
    LeftSort, LoadState, Page, RecentItem, RepeatMode, RightView, SleepTimerMode, TrackMenuState,
};
use updater::UpdateInfo;

const HIDDEN_ENGINE_STYLE: &str = "position:fixed;left:-9999px;top:-9999px;width:1px;height:1px;opacity:0;pointer-events:none;overflow:hidden;border:0;padding:0;";

fn install_panic_hook() {
    std::panic::set_hook(Box::new(|info| {
        let bt = std::backtrace::Backtrace::force_capture();
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let payload = format!(
            "=== SpotiRust PANIC (unix={ts}) ===\n{info}\n\nBacktrace:\n{bt}\n\n"
        );
        eprintln!("{payload}");
        let data_log = auth::app_data_dir().join("crash.log");
        let cfg_log = auth::app_config_dir().join("crash.log");
        let mut crash_paths = vec![data_log];
        if cfg_log != crash_paths[0] {
            crash_paths.push(cfg_log);
        }
        for path in crash_paths {
            if let Ok(mut file) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&path)
            {
                use std::io::Write;
                let _ = file.write_all(payload.as_bytes());
            }
        }
    }));
}

#[cfg(feature = "desktop")]
fn main() {
    install_panic_hook();
    // Все данные WebView2 (кэш, куки, профиль) строго в %LOCALAPPDATA%\spotirust\webview2,
    // чтобы не требовались права на запись в C:\Program Files
    let wv_data_dir = auth::app_data_dir().join("webview2");
    let _ = std::fs::create_dir_all(&wv_data_dir);
    std::env::set_var("WEBVIEW2_USER_DATA_FOLDER", &wv_data_dir);
    // Разрешаем WebView2 автозапуск звука при переключении, gapless и кроссфейде
    std::env::set_var(
        "WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS",
        "--autoplay-policy=no-user-gesture-required",
    );
    use dioxus::desktop::{Config, LogicalSize, WindowBuilder, WindowCloseBehaviour};
    let boot_cfg = auth::load_config();
    let close_beh = if boot_cfg.minimize_to_tray {
        WindowCloseBehaviour::LastWindowHides
    } else {
        WindowCloseBehaviour::LastWindowExitsApp
    };
    let cfg = Config::new()
        .with_data_directory(wv_data_dir)
        .with_menu(None)
        .with_close_behaviour(close_beh)
        .with_window(
            WindowBuilder::new()
                .with_title("SpotiRust")
                .with_inner_size(LogicalSize::new(1380.0, 880.0)),
        );
    dioxus::LaunchBuilder::desktop().with_cfg(cfg).launch(App);
}

#[cfg(not(feature = "desktop"))]
fn main() {
    install_panic_hook();
    #[cfg(target_os = "ios")]
    {
        extern "C" {
            fn spotirust_ios_configure_audio();
        }
        unsafe {
            spotirust_ios_configure_audio();
        }
    }
    dioxus::launch(App);
}

#[component]
fn App() -> Element {
    let initial_cfg = auth::load_config();
    let cfg_provider = initial_cfg.active_provider;
    let cfg_cid = initial_cfg.spotify_client_id.clone();
    let cfg_repo = initial_cfg.update_repo.clone();
    let cfg_auto = initial_cfg.auto_check_updates;
    let cfg_viz = initial_cfg.viz_intensity.min(100);
    let cfg_cf = initial_cfg.crossfade_secs.min(12);
    let cfg_automix = initial_cfg.automix_enabled;
    let cfg_gapless = initial_cfg.gapless_enabled;
    let cfg_vol = initial_cfg.volume_pct.min(100);
    let cfg_wave = initial_cfg.autoplay_wave;
    let cfg_music_only = initial_cfg.music_only_mode;
    let cfg_ui_theme = initial_cfg.ui_theme.clone();
    let cfg_dyn_theme = cfg_ui_theme == "dynamic" || initial_cfg.dynamic_theme_enabled;
    let cfg_bg_clip_ui = initial_cfg.bg_clip_ui_enabled;
    let cfg_ui_trans = initial_cfg.ui_transparency_pct.min(85);
    let cfg_rpc = initial_cfg.discord_rpc_enabled;
    let cfg_norm = initial_cfg.audio_normalization_enabled;
    let cfg_cache_limit = initial_cfg.audio_cache_limit_mb;
    let cfg_auto_cache = initial_cfg.auto_cache_audio;
    let cfg_eq_on = initial_cfg.eq_enabled;
    let cfg_eq_preset = initial_cfg.eq_preset.clone();
    let cfg_eq_gains = initial_cfg.eq_gains;
    let cfg_rate = initial_cfg.playback_rate.clamp(0.5, 1.5);
    let cfg_pitch = initial_cfg.preserves_pitch;
    let cfg_reverb = initial_cfg.reverb_pct.min(100);
    let cfg_8d = initial_cfg.audio_8d_enabled;
    let cfg_tmdb_key = initial_cfg.tmdb_api_key.clone();
    #[cfg(target_os = "ios")]
    {
        ios_audio_engine::set_crossfade_secs(cfg_cf);
        ios_audio_engine::set_automix_enabled(cfg_automix);
        ios_audio_engine::set_gapless_enabled(cfg_gapless);
        ios_audio_engine::set_volume_pct(cfg_vol);
        ios_audio_engine::set_playback_rate(cfg_rate);
    }
    let cfg_cinema_provider = initial_cfg.cinema_provider_url.clone();
    let cfg_cinema_providers_url = initial_cfg.cinema_providers_url.clone();
    let cfg_cinema_region = initial_cfg.cinema_region.clone();
    let cfg_cinema_ru_only = initial_cfg.cinema_ru_only;
    let cfg_tray = initial_cfg.minimize_to_tray;
    let cfg_hk_on = initial_cfg.global_hotkeys_enabled;
    let cfg_hk_pp = initial_cfg.hotkey_play_pause.clone();
    let cfg_hk_next = initial_cfg.hotkey_next.clone();
    let cfg_hk_prev = initial_cfg.hotkey_prev.clone();
    let cfg_hk_like = initial_cfg.hotkey_like.clone();
    let cfg_hk_vu = initial_cfg.hotkey_vol_up.clone();
    let cfg_hk_vd = initial_cfg.hotkey_vol_down.clone();
    let cfg_viz_mode = initial_cfg.visualizer_mode.clone();
    let cfg_local_on = initial_cfg.local_files_enabled;
    let cfg_local_dirs = initial_cfg.local_files_dirs.clone();
    let init_cached_ids = audio_source::list_cached_track_ids();

    let state = AppState {
        nav_history: use_signal(|| vec![Page::Home]),
        nav_pos: use_signal(|| 0usize),

        sidebar_collapsed: use_signal(|| false),
        left_filter: use_signal(|| LeftFilter::Playlists),
        left_sort: use_signal(|| LeftSort::Recent),
        left_search: use_signal(String::new),
        right_panel_open: use_signal(|| true),
        right_view: use_signal(|| RightView::NowPlaying),
        show_profile_menu: use_signal(|| false),
        show_search_dropdown: use_signal(|| false),
        show_mobile_now_playing: use_signal(|| false),
        context_menu: use_signal(|| Option::<TrackMenuState>::None),

        active_provider: use_signal(move || cfg_provider),
        provider_gen: use_signal(|| 0u64),
        token: use_signal(|| Option::<library::Session>::None),
        user_name: use_signal(|| Option::<String>::None),
        show_login_modal: use_signal(|| false),
        show_update_modal: use_signal(|| false),
        client_id_input: use_signal(move || cfg_cid.clone()),
        spdc_input: use_signal(String::new),
        yandex_token_input: use_signal(String::new),
        update_repo_input: use_signal(move || cfg_repo.clone()),
        auto_check_updates: use_signal(move || cfg_auto),
        available_update: use_signal(|| Option::<UpdateInfo>::None),
        update_status: use_signal(String::new),
        is_downloading_update: use_signal(|| false),

        crossfade_secs: use_signal(move || cfg_cf),
        automix_enabled: use_signal(move || cfg_automix),
        gapless_enabled: use_signal(move || cfg_gapless),
        volume_pct: use_signal(move || cfg_vol),
        is_muted: use_signal(move || cfg_vol == 0),
        current_track: use_signal(|| Option::<Track>::None),
        current_idx: use_signal(|| Option::<usize>::None),
        play_gen: use_signal(|| 0u64),
        is_playing: use_signal(|| false),
        is_loading_track: use_signal(|| false),
        autoplay_wave: use_signal(move || cfg_wave),
        shuffle_enabled: use_signal(|| false),
        original_queue: use_signal(Vec::<Track>::new),
        repeat_mode: use_signal(|| RepeatMode::Off),

        music_only_mode: use_signal(move || cfg_music_only),
        dynamic_theme_enabled: use_signal(move || cfg_dyn_theme),
        ui_theme: use_signal(move || cfg_ui_theme.clone()),
        bg_clip_ui_enabled: use_signal(move || cfg_bg_clip_ui),
        ui_transparency_pct: use_signal(move || cfg_ui_trans),
        lyrics_fullscreen: use_signal(|| false),
        discord_rpc_enabled: use_signal(move || cfg_rpc),

        show_dsp_panel: use_signal(|| false),
        audio_normalization_enabled: use_signal(move || cfg_norm),
        eq_enabled: use_signal(move || cfg_eq_on),
        eq_preset: use_signal(move || cfg_eq_preset.clone()),
        eq_gains: use_signal(move || cfg_eq_gains),
        playback_rate: use_signal(move || cfg_rate),
        preserves_pitch: use_signal(move || cfg_pitch),
        reverb_pct: use_signal(move || cfg_reverb),
        audio_8d_enabled: use_signal(move || cfg_8d),
        loop_a_sec: use_signal(|| Option::<f64>::None),
        loop_b_sec: use_signal(|| Option::<f64>::None),
        sleep_timer: use_signal(|| SleepTimerMode::Off),
        sleep_remaining_secs: use_signal(|| 0u64),

        tmdb_api_key: use_signal(move || cfg_tmdb_key.clone()),
        cinema_provider_url: use_signal(move || cfg_cinema_provider.clone()),
        cinema_providers_url: use_signal(move || cfg_cinema_providers_url.clone()),
        cinema_region: use_signal(move || cfg_cinema_region.clone()),
        cinema_ru_only: use_signal(move || cfg_cinema_ru_only),
        cinema_player_open: use_signal(|| false),

        minimize_to_tray: use_signal(move || cfg_tray),
        global_hotkeys_enabled: use_signal(move || cfg_hk_on),
        hotkey_play_pause: use_signal(move || cfg_hk_pp.clone()),
        hotkey_next: use_signal(move || cfg_hk_next.clone()),
        hotkey_prev: use_signal(move || cfg_hk_prev.clone()),
        hotkey_like: use_signal(move || cfg_hk_like.clone()),
        hotkey_vol_up: use_signal(move || cfg_hk_vu.clone()),
        hotkey_vol_down: use_signal(move || cfg_hk_vd.clone()),
        visualizer_mode: use_signal(move || cfg_viz_mode.clone()),
        translated_lyrics: use_signal(|| Option::<Vec<String>>::None),
        show_translated_lyrics: use_signal(|| false),
        translation_loading: use_signal(|| false),
        lyrics_offset_sec: use_signal(|| 0.0f64),
        local_files_enabled: use_signal(move || cfg_local_on),
        local_files_dirs: use_signal(move || cfg_local_dirs.clone()),
        local_tracks: use_signal(Vec::<Track>::new),
        local_scanning: use_signal(|| false),

        current_audio_badge: use_signal(String::new),
        show_source_modal: use_signal(|| false),
        source_candidates: use_signal(Vec::<audio_source::AudioCandidate>::new),
        source_candidates_loading: use_signal(|| false),
        cached_track_ids: use_signal(move || init_cached_ids.clone()),
        downloading_track_ids: use_signal(HashSet::<String>::new),
        audio_cache_limit_mb: use_signal(move || cfg_cache_limit),
        auto_cache_audio: use_signal(move || cfg_auto_cache),
        toast_gen: use_signal(|| 0u64),
        resolve_task: use_signal(|| Option::<Task>::None),
        preload_task: use_signal(|| Option::<Task>::None),
        hover_preload_task: use_signal(|| Option::<Task>::None),
        metadata_task: use_signal(|| Option::<Task>::None),
        sync_task: use_signal(|| Option::<Task>::None),
        next_preloaded_badge: use_signal(String::new),
        preloaded_next_track_id: use_signal(String::new),
        prev_preloaded_badge: use_signal(String::new),
        preloaded_prev_track_id: use_signal(String::new),
        audio_retry_count: use_signal(|| 0u8),
        audio_failed_providers: use_signal(Vec::<String>::new),
        audio_failed_ids: use_signal(Vec::<String>::new),
        current_matched_id: use_signal(String::new),

        made_for_you: use_signal(Vec::<Playlist>::new),
        new_releases: use_signal(Vec::<Album>::new),
        liked_cache: use_signal(Vec::<Track>::new),
        liked_ids: use_signal(HashSet::<String>::new),
        playlists: use_signal(Vec::<Playlist>::new),
        saved_albums: use_signal(Vec::<Album>::new),
        recent_tracks: use_signal(Vec::<Track>::new),
        recent_items: use_signal(Vec::<RecentItem>::new),

        search_query: use_signal(String::new),
        search_loading: use_signal(|| false),
        search_tracks: use_signal(Vec::<Track>::new),
        search_catalog: use_signal(PublicSearchCatalog::default),
        search_unreleased: use_signal(Vec::<Track>::new),
        search_unreleased_loading: use_signal(|| false),

        queue_title: use_signal(|| String::from("Моя волна")),
        queue_subtitle: use_signal(|| String::from("ПЛЕЙЛИСТ")),
        queue_description: use_signal(String::new),
        queue_cover: use_signal(String::new),
        queue_is_liked: use_signal(|| false),
        active_playlist_id: use_signal(String::new),
        playlist_filter: use_signal(String::new),
        queue: use_signal(Vec::<Track>::new),

        artist_state: use_signal(|| LoadState::<ArtistProfile>::Idle),
        artist_gen: use_signal(|| 0u64),
        last_artist_req: use_signal(|| (String::new(), None)),
        artist_unreleased: use_signal(|| LoadState::<Vec<Track>>::Idle),
        artist_unreleased_for: use_signal(String::new),
        followed_artists: use_signal(HashSet::<String>::new),
        current_artist_summary: use_signal(|| Option::<ArtistSummary>::None),

        album_state: use_signal(|| LoadState::<AlbumViewData>::Idle),
        album_gen: use_signal(|| 0u64),
        last_album_req: use_signal(|| Option::<AlbumLoadRequest>::None),

        current_audio_source: use_signal(String::new),
        current_lyrics: use_signal(|| Option::<LyricsData>::None),
        lyrics_loading: use_signal(|| false),
        current_clip: use_signal(|| Option::<audio_source::MusicVideoInfo>::None),
        clip_loading: use_signal(|| false),
        clip_mode_bg: use_signal(|| false),
        lyrics_tab: use_signal(|| 0u8),
        viz_intensity: use_signal(move || cfg_viz),

        status: use_signal(String::new),
        is_err: use_signal(|| false),
    };
    use_context_provider(|| state);

    // Инициализация двухдекового Web Audio API моста window.__spDeck + Discord RPC + Windows SMTC + таймер сна
    use_effect(move || {
        let _ = document::eval(
            r#"
window.__spDeck = window.__spDeck || (function() {
    let lastActiveLyricIdx = -1;
    let currentReqId = 0;
    let mobScrubActive = false;
    let nativeTickIgnoreUntil = 0;

    // Чистый двухдековый HTML5 <audio> движок + Web Audio API 10-band EQ / Speed / A-B Loop / Dynamic Theme
    let activeDeck = 0;
    let masterVol = 100;
    let crossfadeSec = 5;
    let gaplessEnabled = true;
    let nextAudioReady = false;
    let fading = false;
    let fadeTimer = null;
    let oldDeckResetTimer = null;
    let pendingPreload = null;
    let deckFallbacks = [[], []];
    let audioBound = false;
    let lastCurSec = 0;
    let lastDurSec = 0;
    let lastPlaying = false;

    // 10-полосный EQ, нормализация громкости, Speed/Pitch, A-B повтор, таймер сна (3с fade-out)
    const EQ_FREQS = [32, 64, 125, 250, 500, 1000, 2000, 4000, 8000, 16000];
    let eqEnabled = false;
    let normEnabled = true;
    let eqGains = [0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    let sleepFadeTimer = null;
    let sleepSavedVol = null;
    let playbackRate = 1.0;
    let preservesPitch = true;
    let loopA = null;
    let loopB = null;
    let loopPollTimer = null;
    let transitionTimer = null;
    let listenAccumSec = 0;
    let listenLastTime = 0;
    let listenTrackEpoch = 0;
    let reportedListenEpoch = -1;
    let preloadAskedEpoch = -1;
    let suppressAutoAdvance = false;
    let userScrollPauseUntil = 0;
    let dynamicThemeOn = false;
    let lastThemeCover = '';
    let shouldBePlaying = false;
    let userPaused = false;
    let osInterrupted = false;
    // Единый автомат состояния текущего трека (activeGen = currentReqId): 'idle' | 'loading' | 'playing' | 'paused'
    let deckState = 'idle';
    let playCallPending = false;
    let playRetryTimer = null;
    let playRetryCleanup = null;
    let loadDeadlineTimer = null;
    let playAttemptCount = 0;
    let playLoadRetries = 0;
    let lastStep = 'idle';
    let lastPlayErr = 'none';
    let playNowStartedAtMs = 0;
    let lastUnlockGestureMs = 0;
    let playingEventSeen = false;
    let playStartCurSec = 0;
    let confirmPollTimer = null;
    let progressWatchdogTimer = null;
    let lastProgressCur = 0;
    let lastProgressAtMs = 0;
    let silentHangRetries = 0;
    let currentTab = 'Home';
    let lastTabSwitchMs = 0;
    let lastMediaPosSyncMs = 0;
    let lastNativeSyncMs = 0;
    let lastStateReconcileMs = 0;
    let lyricsOffsetSec = 0;
    let pendingSeekSec = null;
    let activeTrackId = '';
    let deckTrackIds = ['', ''];
    let preloadedTrackId = '';
    let preloadedNextSourced = null;
    let preloadedPrevTrackId = '';
    let preloadedPrevSourced = null;
    let prevAudioReady = false;
    let postPlayPreloadTimer = null;
    let perfStartMs = 0;
    let perfResolveMs = 0;
    let perfFirstByteMs = null;
    let perfReported = false;
    let stallTimer = null;
    let stallStartCur = null;
    let stallPausedKickDone = false;
    let stallReloadAttempts = 0;
    let loadingNotifiedReqId = -1;
    let suppressPauseNotify = false;
    let suppressPauseUntilMs = 0;
    let switchEpoch = 0;
    let lastPauseCaller = 'external/os';
    let lastPauseStack = '';
    let lastInputFocusMs = 0;
    let lastNavInteractionMs = 0;
    let iosSpuriousPauseGuardActive = false;
    let unexpectedPauseTimers = [];
    let unexpectedPauseRetryCount = 0;
    let fgVerifyTimer = null;
    let fgReloadGen = -1;
    let localProxyPort = 0;
    let autoResumeTimestamps = [];
    let resumeCoalesceUntilMs = 0;
    let pendingUiStateSync = null;
    let lastMediaMeta = null;
    let deckEls = [null, null];
    const IS_IOS = /iPad|iPhone|iPod/.test(navigator.userAgent || '')
        || (navigator.platform === 'MacIntel' && (navigator.maxTouchPoints || 0) > 1);
    const SILENT_WAV = 'data:audio/wav;base64,UklGRigAAABXQVZFZm10IBIAAAABAAEARKwAAIhYAQACABAAAABkYXRhAgAAAAEA';
    let silentKeepAliveWav = null;
    let iosKeepAliveActive = false;
    let preloadTriggeredForGen = -1;
    const deckUnlocked = [false, false];

    // Генерируем 1.8-секундный тихий PCM WAV (8 kHz, 8-bit mono unsigned 0x80) один раз как data:audio/wav;base64,...
    // Используется на iOS в режиме loop=true, muted=false во время фонового резолва при скипе с экрана блокировки,
    // чтобы AVAudioSession и MPNowPlayingInfoCenter не видели тишину/паузу и никогда не падали в «Нет аудио»!
    function getSilentKeepAliveWav() {
        if (silentKeepAliveWav) return silentKeepAliveWav;
        try {
            const sampleRate = 8000;
            const numSamples = 14400; // 1.8 сек тишины
            const totalLen = 44 + numSamples;
            const bytes = new Uint8Array(totalLen);
            const dv = new DataView(bytes.buffer);
            const writeStr = (off, s) => { for (let i = 0; i < s.length; i++) bytes[off + i] = s.charCodeAt(i); };
            writeStr(0, 'RIFF');
            dv.setUint32(4, 36 + numSamples, true);
            writeStr(8, 'WAVE');
            writeStr(12, 'fmt ');
            dv.setUint32(16, 16, true);
            dv.setUint16(20, 1, true);
            dv.setUint16(22, 1, true);
            dv.setUint32(24, sampleRate, true);
            dv.setUint32(28, sampleRate, true);
            dv.setUint16(32, 1, true);
            dv.setUint16(34, 8, true);
            writeStr(36, 'data');
            dv.setUint32(40, numSamples, true);
            bytes.fill(0x80, 44);
            let bin = '';
            const chunk = 0x2000;
            for (let i = 0; i < bytes.length; i += chunk) {
                bin += String.fromCharCode.apply(null, bytes.subarray(i, Math.min(i + chunk, bytes.length)));
            }
            silentKeepAliveWav = 'data:audio/wav;base64,' + btoa(bin);
        } catch (_) {
            silentKeepAliveWav = SILENT_WAV;
        }
        return silentKeepAliveWav;
    }

    function clearFgVerifyTimer() {
        if (fgVerifyTimer) {
            clearTimeout(fgVerifyTimer);
            fgVerifyTimer = null;
        }
    }

    function rewriteLocalProxyUrl(url, port) {
        if (!url || !port) return url;
        return String(url).replace(/^(http:\/\/(?:127\.0\.0\.1|localhost):)\d+(\/|$)/, '$1' + port + '$2');
    }

    function clearUnexpectedPauseRetries() {
        while (unexpectedPauseTimers.length) {
            try { clearTimeout(unexpectedPauseTimers.pop()); } catch (_) {}
        }
        iosSpuriousPauseGuardActive = false;
    }

    function ensureIosAudible(el) {
        if (!el) return;
        try {
            el.preload = 'auto';
            el.playsInline = true;
            el.setAttribute('playsinline', '');
            el.setAttribute('webkit-playsinline', 'true');
            el.muted = false;
        } catch (_) {}
        if (IS_IOS && !sleepFadeTimer) {
            try { if (el.volume !== 1) el.volume = 1.0; } catch (_) {}
        }
    }

    function clearConfirmPoll() {
        if (confirmPollTimer) {
            clearInterval(confirmPollTimer);
            confirmPollTimer = null;
        }
    }

    function clearLoadDeadline() {
        if (loadDeadlineTimer) {
            clearTimeout(loadDeadlineTimer);
            loadDeadlineTimer = null;
        }
    }

    function clearPlayRetry() {
        if (playRetryTimer) {
            clearTimeout(playRetryTimer);
            playRetryTimer = null;
        }
        if (playRetryCleanup) {
            try { playRetryCleanup(); } catch (_) {}
            playRetryCleanup = null;
        }
    }

    function clearLoadTimers() {
        clearLoadDeadline();
        clearPlayRetry();
        clearConfirmPoll();
        playCallPending = false;
    }

    function formatDeckDiag(el, stepOverride) {
        const step = String(stepOverride || lastStep || 'unknown');
        if (!el) return 'step=' + step + ' d0=none lastErr=' + lastPlayErr;
        const rawSrc = String(el.currentSrc || el.getAttribute('src') || '');
        const srcKind = !rawSrc
            ? 'empty'
            : (rawSrc.startsWith('data:audio/wav')
                ? 'SILENT_WAV'
                : (rawSrc.indexOf('/stream') >= 0 ? '/stream' : rawSrc.slice(0, 32)));
        const errCode = (el.error && el.error.code != null) ? el.error.code : 'none';
        return 'step=' + step
            + ' rs=' + el.readyState
            + ' ns=' + el.networkState
            + ' err=' + errCode
            + ' paused=' + el.paused
            + ' src=' + srcKind
            + ' lastErr=' + lastPlayErr;
    }

    function armLoadDeadline(el, expectedGen) {
        clearLoadDeadline();
        const myGen = expectedGen != null ? expectedGen : currentReqId;
        const mySwitch = switchEpoch;
        loadDeadlineTimer = setTimeout(() => {
            loadDeadlineTimer = null;
            if (myGen !== currentReqId || mySwitch !== switchEpoch || deckState !== 'loading') return;
            const cur = el || getAudio(activeDeck);
            if (!cur || cur !== getAudio(activeDeck)) return;
            const nowCur = Number(cur.currentTime) || 0;
            if (!cur.paused && !cur.ended && (nowCur > playStartCurSec + 0.02 || nowCur > 0.05)) {
                confirmRealPlaybackStarted(cur, myGen);
                return;
            }
            // Если есть запасные fallback URL в текущей выдаче — пробуем следующий источник (он поставит свой 8с дедлайн)
            if ((deckFallbacks[activeDeck] || []).length > 0) {
                logDeckLine('[Deck] 8s load deadline -> trying fallback (' + formatDeckDiag(cur, lastStep) + ')');
                fallbackOrRetryActiveDeck(cur, myGen, 'load_deadline_8s', nowCur);
                return;
            }
            const diag = formatDeckDiag(cur, lastStep);
            logDeckLine('[Deck] 8s load deadline expired: ' + diag);
            deckState = 'paused';
            clearLoadTimers();
            stopProgressWatchdog();
            clearStallWatchdog();
            triggerError('Таймаут запуска аудио (8с): ' + diag);
        }, 8000);
    }

    function stopProgressWatchdog() {
        if (progressWatchdogTimer) {
            clearInterval(progressWatchdogTimer);
            progressWatchdogTimer = null;
        }
    }

    function startProgressWatchdog() {
        if (progressWatchdogTimer) return;
        progressWatchdogTimer = setInterval(() => {
            if (!shouldBePlaying || userPaused || osInterrupted || deckState === 'idle' || deckState === 'paused' || fading) return;
            const el = getAudio(activeDeck);
            if (!el) return;
            const src = el.getAttribute('src') || '';
            if (!src || src.startsWith('data:audio/wav') || el.ended) return;
            if (activeTrackId && deckTrackIds[activeDeck] && deckTrackIds[activeDeck] !== activeTrackId) return;

            const now = Date.now();
            const cur = Number(el.currentTime) || 0;
            if (!el.paused && Math.abs(cur - lastProgressCur) > 0.025) {
                lastProgressCur = cur;
                lastProgressAtMs = now;
                silentHangRetries = 0;
                if (deckState !== 'playing' && (playingEventSeen || el.readyState >= 2) && cur > playStartCurSec + 0.02) {
                    confirmRealPlaybackStarted(el, currentReqId);
                }
                return;
            }

            // Немой зависон (>3с) во время уже начавшегося/буферизованного воспроизведения:
            // d0 показывает paused === false, но currentTime стоит на месте.
            if (!el.paused && (deckState === 'playing' || playingEventSeen || el.readyState >= 2) && lastProgressAtMs > 0 && (now - lastProgressAtMs > 3000)) {
                const staleGen = currentReqId;
                deckState = 'loading';
                playingEventSeen = false;
                syncMediaSessionPlaybackState(false);
                pushNativeMediaSync(true, false, false, false);
                if (silentHangRetries < 1) {
                    silentHangRetries = 1;
                    lastProgressAtMs = now;
                    logDeckLine('[Deck] silent-hang >3s (paused=false, rs=' + el.readyState + ', ns=' + el.networkState + ', t=' + cur.toFixed(2) + 's), clean restart');
                    reloadDeckAtCurrentTime(el, staleGen, 'silent_hang_3s');
                } else {
                    silentHangRetries = 0;
                    lastProgressAtMs = now;
                    logDeckLine('[Deck] silent-hang >3s after restart (rs=' + el.readyState + ', t=' + cur.toFixed(2) + 's), switching source');
                    fallbackOrRetryActiveDeck(el, staleGen, 'silent_hang_3s_fallback', cur);
                }
            }
        }, 1000);
    }

    function startIosKeepAlive(el, reason) {
        if (!IS_IOS) return;
        // Нативный AVAudioPlayer-якорь запускаем ТОЛЬКО в фоне (во время сетевого resolve до d0.load()),
        // чтобы в foreground не конкурировать с WKWebView GPUProcess за AVAudioSession и никогда не глушить d0.muted!
        if (!document.hidden) {
            iosKeepAliveActive = false;
            return;
        }
        iosKeepAliveActive = true;
        if (postIosBridge({ type: 'keepAliveStart', gen: currentReqId, trackId: activeTrackId, reason: reason || 'switch' })) {
            return;
        }
        if (!el) return;
        postIosBridge({ type: 'beginBgTask', gen: currentReqId, trackId: activeTrackId });
        try {
            el.playsInline = true;
            el.setAttribute('playsinline', '');
            el.setAttribute('webkit-playsinline', 'true');
            el.removeAttribute('crossorigin');
            el.loop = true;
            el.muted = false;
            const curSrc = el.getAttribute('src') || '';
            const kaSrc = getSilentKeepAliveWav();
            if (curSrc !== kaSrc) {
                el.src = kaSrc;
            }
            if (el.paused || el.ended || curSrc !== kaSrc) {
                const pr = el.play();
                if (pr && typeof pr.then === 'function') {
                    pr.then(() => { deckUnlocked[activeDeck] = true; }).catch(() => {});
                } else {
                    deckUnlocked[activeDeck] = true;
                }
            } else {
                deckUnlocked[activeDeck] = true;
            }
        } catch (_) {}
    }

    function stopIosKeepAlive(el) {
        const wasActive = iosKeepAliveActive;
        iosKeepAliveActive = false;
        if (wasActive) {
            postIosBridge({ type: 'keepAliveStop', gen: currentReqId, trackId: activeTrackId });
        }
        if (el) {
            try { el.loop = false; } catch (_) {}
        }
    }

    function postIosBridge(payload) {
        if (!IS_IOS) return false;
        try {
            const h = window.webkit && window.webkit.messageHandlers && window.webkit.messageHandlers.spBridge;
            if (h && typeof h.postMessage === 'function') {
                h.postMessage(payload);
                return true;
            }
        } catch (_) {}
        return false;
    }

    // Фикс зависания Dioxus 0.6 WryQueue при возврате из фона на iOS:
    // wry-0.45.0 игнорирует stopURLSchemeTask, а native.js waitForRequest() не имеет .catch().
    // Если iOS обрывает long-poll GET /__edits в фоне, WryQueue.edits_in_progress навечно застревает в true.
    // Патчим waitForRequest/rafEdits + переподключаем GET /__edits при возврате на экран (сбрасывая мёртвый responder)!
    function installDioxusEditsKeepAlive() {
        const interp = window.interpreter;
        if (!interp || interp.__spEditsKeepAlive) return;
        interp.__spEditsKeepAlive = true;
        let editsSeq = 0;
        let lastHeadless = true;
        let retryTimer = null;
        let wasHidden = false;
        let lastKickMs = 0;

        const scheduleRetry = (seq, headless, delayMs) => {
            if (seq !== editsSeq) return;
            if (retryTimer) clearTimeout(retryTimer);
            retryTimer = setTimeout(() => {
                retryTimer = null;
                if (seq !== editsSeq || document.hidden) return;
                interp.waitForRequest(headless);
            }, delayMs);
        };

        interp.rafEdits = function(headless, bytes) {
            if (headless) {
                try { this.run_from_bytes(bytes); } catch (e) { console.error('[Dioxus] run_from_bytes error', e); }
                this.waitForRequest(headless);
            } else {
                this.enqueueBytes(bytes);
                requestAnimationFrame(() => {
                    try { this.flushQueuedBytes(); } catch (e) { console.error('[Dioxus] flushQueuedBytes error', e); }
                    this.waitForRequest(headless);
                });
            }
        };

        interp.waitForRequest = function(headless, attempt) {
            if (typeof headless === 'boolean') lastHeadless = headless;
            const h = lastHeadless;
            const seq = ++editsSeq;
            const n = attempt || 0;
            if (retryTimer) { clearTimeout(retryTimer); retryTimer = null; }
            fetch(new Request(this.editsPath))
                .then((response) => {
                    if (seq !== editsSeq) return null;
                    return response.arrayBuffer();
                })
                .then((bytes) => {
                    if (seq !== editsSeq || bytes == null) return;
                    this.rafEdits(h, bytes);
                })
                .catch(() => {
                    if (seq !== editsSeq) return;
                    if (document.hidden) {
                        wasHidden = true;
                        return;
                    }
                    const delay = Math.min(1000, 150 * Math.pow(2, Math.min(n, 3)));
                    scheduleRetry(seq, h, delay);
                });
        };

        window.__spKickDioxusEdits = function(force) {
            if (document.hidden) return;
            const now = Date.now();
            if (!force && !wasHidden) return;
            if (now - lastKickMs < 500) return;
            lastKickMs = now;
            wasHidden = false;
            interp.waitForRequest(lastHeadless, 0);
        };

        document.addEventListener('visibilitychange', () => {
            if (document.hidden) {
                wasHidden = true;
            } else if (wasHidden) {
                window.__spKickDioxusEdits(true);
            }
        });
    }
    installDioxusEditsKeepAlive();

    function canAutoResumeNow() {
        const now = Date.now();
        autoResumeTimestamps = autoResumeTimestamps.filter(ts => now - ts < 6000);
        return autoResumeTimestamps.length < 6;
    }

    function recordAutoResume() {
        autoResumeTimestamps.push(Date.now());
    }

    function applyMediaSessionMetadata() {
        if (IS_IOS) return;
        if (!('mediaSession' in navigator) || !lastMediaMeta || !lastMediaMeta.title) return;
        try {
            const artwork = lastMediaMeta.coverUrl
                ? [{ src: lastMediaMeta.coverUrl, sizes: '512x512', type: 'image/jpeg' }]
                : [];
            navigator.mediaSession.metadata = new MediaMetadata({
                title: String(lastMediaMeta.title),
                artist: String(lastMediaMeta.artist || ''),
                album: String(lastMediaMeta.album || ''),
                artwork
            });
        } catch (_) {}
    }

    // На iOS аудио воспроизводит нативный AVQueuePlayer (src/ios_auth.m) — <audio id="sp-audio-0">
    // в WKWebView больше не создаём и не держим, чтобы WebKit не мешал нативной аудиосессии!
    function ensureDeckElements() {
        if (IS_IOS) return;
        if (deckEls[0] && deckEls[1] && document.body && document.body.contains(deckEls[0]) && document.body.contains(deckEls[1])) {
            return;
        }
        if (!document.body) return;
        let host = document.getElementById('sp-audio-host');
        if (!host) {
            host = document.createElement('div');
            host.id = 'sp-audio-host';
            host.style.cssText = 'position:fixed;left:-9999px;top:-9999px;width:1px;height:1px;opacity:0;pointer-events:none;overflow:hidden;border:0;padding:0;';
            document.body.appendChild(host);
        }
        const indices = IS_IOS ? [0] : [0, 1];
        indices.forEach((idx) => {
            let el = document.getElementById('sp-audio-' + idx);
            if (!el) {
                el = document.createElement('audio');
                el.id = 'sp-audio-' + idx;
                el.preload = 'auto';
                el.playsInline = true;
                el.setAttribute('playsinline', '');
                el.setAttribute('webkit-playsinline', 'true');
                if (!IS_IOS) {
                    el.crossOrigin = 'anonymous';
                }
                el.style.cssText = 'position:fixed;left:-9999px;top:-9999px;width:1px;height:1px;opacity:0;pointer-events:none;';
                host.appendChild(el);
            } else if (el.parentElement !== host) {
                host.appendChild(el);
            }
            deckEls[idx] = el;
        });
    }
    ensureDeckElements();

    // Устанавливаем viewport-fit=cover немедленно при старте, чтобы env(safe-area-inset-top) работал уже на экране входа!
    try {
        let vp = document.querySelector('meta[name="viewport"]');
        if (!vp) {
            vp = document.createElement('meta');
            vp.name = 'viewport';
            document.head.appendChild(vp);
        }
        vp.content = 'width=device-width, initial-scale=1.0, maximum-scale=1.0, user-scalable=no, viewport-fit=cover';
    } catch (_) {}

    // Web Audio API граф (создаётся строго один раз!):
    // MediaElementSource(0/1) -> deckGains[0/1] -> preEqGain
    //   -> [eqFilters[0..9] ИЛИ true bypass] -> postEqGain
    //   -> [normCompressor -> normMakeupGain ИЛИ true bypass] -> postNormGain
    //   -> panner8d -> (dryGain + convolver->wetGain) -> analyser -> destination
    let audioGraphInitialized = false;
    let audioCtx = null;
    let deckGains = [null, null];
    let preEqGain = null;
    let postEqGain = null;
    let normCompressor = null;
    let normMakeupGain = null;
    let postNormGain = null;
    let eqFilters = [];
    let panner8d = null;
    let dryGain = null;
    let wetGain = null;
    let convolver = null;
    let reverbPct = 0;
    let audio8dOn = false;
    let audio8dPhase = 0;
    let audio8dTimer = null;
    let analyser = null;
    let analyserWaveBins = null;
    let analyserBins = null;
    const wiredDecks = [false, false];

    function rewireDspGraph() {
        if (!audioCtx || !preEqGain || !postEqGain || !postNormGain || !eqFilters.length) return;
        try { preEqGain.disconnect(); } catch (_) {}
        try { eqFilters[eqFilters.length - 1].disconnect(); } catch (_) {}
        try { postEqGain.disconnect(); } catch (_) {}
        if (normMakeupGain) {
            try { normMakeupGain.disconnect(); } catch (_) {}
        }
        try {
            if (eqEnabled) {
                preEqGain.connect(eqFilters[0]);
                eqFilters[eqFilters.length - 1].connect(postEqGain);
            } else {
                // Истинный обход (true bypass) когда эквалайзер выключен
                preEqGain.connect(postEqGain);
            }
            if (normEnabled && normCompressor && normMakeupGain) {
                postEqGain.connect(normCompressor);
                normMakeupGain.connect(postNormGain);
            } else {
                // Истинный обход когда нормализация громкости выключена
                postEqGain.connect(postNormGain);
            }
        } catch (_) {}
    }

    function applyEqNodes() {
        if (!eqFilters.length) return;
        for (let i = 0; i < eqFilters.length; i++) {
            const g = eqEnabled ? (Number(eqGains[i]) || 0) : 0;
            try { eqFilters[i].gain.value = Math.max(-12, Math.min(12, g)); } catch (_) {}
        }
        rewireDspGraph();
    }

    function cancelSleepFade(restoreVol) {
        if (sleepFadeTimer) {
            clearInterval(sleepFadeTimer);
            sleepFadeTimer = null;
        }
        if (restoreVol && sleepSavedVol !== null) {
            masterVol = sleepSavedVol;
            sleepSavedVol = null;
            if (!fading) {
                setDeckGain(activeDeck, masterVol / 100, true);
            }
        }
    }

    function applyRateToElement(el) {
        if (!el) return;
        try {
            el.playbackRate = Math.max(0.5, Math.min(1.5, Number(playbackRate) || 1.0));
            el.preservesPitch = !!preservesPitch;
            el.webkitPreservesPitch = !!preservesPitch;
            el.mozPreservesPitch = !!preservesPitch;
        } catch (_) {}
    }

    function setDeckGain(idx, gain01, immediate) {
        if (IS_IOS) {
            if (!sleepFadeTimer) {
                const el = getAudio(idx);
                if (el) {
                    try { if (el.volume !== 1) el.volume = 1.0; } catch (_) {}
                }
            }
            return;
        }
        const v = Math.max(0, Math.min(1, Number(gain01) || 0));
        const el = getAudio(idx);
        if (wiredDecks[idx] && deckGains[idx] && audioCtx) {
            if (el) {
                try { if (el.volume !== 1) el.volume = 1; } catch (_) {}
            }
            try {
                const now = audioCtx.currentTime;
                const param = deckGains[idx].gain;
                param.cancelScheduledValues(now);
                if (immediate) {
                    param.setValueAtTime(v, now);
                } else {
                    param.setTargetAtTime(v, now, 0.015);
                }
            } catch (_) {}
        } else if (el) {
            try { el.volume = v; } catch (_) {}
        }
    }

    function initAudioGraphOnce() {
        if (audioGraphInitialized) return;
        // На iOS WKWebView подключение <audio> к AudioContext.createMediaElementSource
        // вызывает полную тишину — оставляем нативный HTML5-вывод звука.
        if (IS_IOS) {
            audioGraphInitialized = true;
            return;
        }
        const a0 = getAudio(0);
        const a1 = getAudio(1);
        if (!a0 || !a1) return;
        const Ctx = window.AudioContext || window.webkitAudioContext;
        if (!Ctx) {
            audioGraphInitialized = true;
            return;
        }
        try {
            audioCtx = new Ctx();
            preEqGain = audioCtx.createGain();
            postEqGain = audioCtx.createGain();
            postNormGain = audioCtx.createGain();

            eqFilters = EQ_FREQS.map((freq, i) => {
                const f = audioCtx.createBiquadFilter();
                f.type = i === 0 ? 'lowshelf' : (i === EQ_FREQS.length - 1 ? 'highshelf' : 'peaking');
                f.frequency.value = freq;
                f.Q.value = 1.4;
                f.gain.value = 0;
                return f;
            });
            for (let i = 0; i < eqFilters.length - 1; i++) {
                eqFilters[i].connect(eqFilters[i + 1]);
            }

            // Мягкая нормализация громкости (DynamicsCompressorNode + makeup gain) между YouTube / SoundCloud / JioSaavn
            normCompressor = audioCtx.createDynamicsCompressor();
            normCompressor.threshold.value = -18;
            normCompressor.knee.value = 24;
            normCompressor.ratio.value = 4;
            normCompressor.attack.value = 0.008;
            normCompressor.release.value = 0.25;
            normMakeupGain = audioCtx.createGain();
            normMakeupGain.gain.value = 1.18;
            normCompressor.connect(normMakeupGain);

            // 8D StereoPanner + программный стерео Impulse Response для ConvolverNode (Reverb)
            panner8d = (typeof audioCtx.createStereoPanner === 'function') ? audioCtx.createStereoPanner() : null;
            dryGain = audioCtx.createGain();
            wetGain = audioCtx.createGain();
            convolver = audioCtx.createConvolver();
            try {
                const sr = audioCtx.sampleRate || 44100;
                const irLen = Math.floor(sr * 2.4);
                const irBuf = audioCtx.createBuffer(2, irLen, sr);
                for (let ch = 0; ch < 2; ch++) {
                    const data = irBuf.getChannelData(ch);
                    for (let i = 0; i < irLen; i++) {
                        const decay = Math.pow(1 - i / irLen, 2.75);
                        const preDelay = i < Math.floor(sr * 0.015) ? 0.15 : 1.0;
                        data[i] = (Math.random() * 2 - 1) * decay * preDelay * 0.55;
                    }
                }
                convolver.buffer = irBuf;
            } catch (_) {}

            analyser = audioCtx.createAnalyser();
            analyser.fftSize = 256;
            analyser.smoothingTimeConstant = 0.82;

            const fxIn = panner8d ? panner8d : postNormGain;
            if (panner8d) {
                postNormGain.connect(panner8d);
            }
            fxIn.connect(dryGain);
            fxIn.connect(convolver);
            convolver.connect(wetGain);
            dryGain.connect(analyser);
            wetGain.connect(analyser);
            analyser.connect(audioCtx.destination);
            analyserBins = new Uint8Array(analyser.frequencyBinCount);
            analyserWaveBins = new Uint8Array(analyser.fftSize);
            applyEqNodes();
            applyReverbAnd8dNodes();

            [a0, a1].forEach((el, idx) => {
                if (wiredDecks[idx]) return;
                try {
                    const g = audioCtx.createGain();
                    g.gain.value = idx === activeDeck ? (masterVol / 100) : 0;
                    const src = audioCtx.createMediaElementSource(el);
                    src.connect(g);
                    g.connect(preEqGain);
                    deckGains[idx] = g;
                    wiredDecks[idx] = true;
                    el.volume = 1;
                } catch (_) {}
            });
            audioGraphInitialized = true;
        } catch (_) {
            audioGraphInitialized = true;
        }
    }

    function applyReverbAnd8dNodes() {
        const effRev = Math.min(100, Math.max(0, reverbPct) + (audio8dOn ? 16 : 0)) / 100;
        if (dryGain && wetGain && audioCtx) {
            const now = audioCtx.currentTime;
            try {
                dryGain.gain.setTargetAtTime(1.0 - effRev * 0.35, now, 0.04);
                wetGain.gain.setTargetAtTime(effRev * 0.95, now, 0.04);
            } catch (_) {
                dryGain.gain.value = 1.0 - effRev * 0.35;
                wetGain.gain.value = effRev * 0.95;
            }
        }
        if (audio8dOn) {
            if (!audio8dTimer) {
                audio8dTimer = setInterval(() => {
                    if (!panner8d || !audio8dOn) return;
                    if (!lastPlaying || document.hidden) return;
                    audio8dPhase += 0.045;
                    try {
                        panner8d.pan.value = Math.sin(audio8dPhase) * 0.82;
                    } catch (_) {}
                }, 30);
            }
        } else {
            if (audio8dTimer) {
                clearInterval(audio8dTimer);
                audio8dTimer = null;
            }
            if (panner8d) {
                try { panner8d.pan.value = 0; } catch (_) {}
            }
        }
    }

    function syncMediaSessionPlaybackState(playing) {
        if (IS_IOS) return;
        if (!('mediaSession' in navigator)) return;
        try {
            const allowPlay = !!(playing && deckState === 'playing');
            navigator.mediaSession.playbackState = allowPlay ? 'playing' : 'paused';
        } catch (_) {}
    }

    function syncMediaSessionPosition(force, overridePlaying) {
        if (IS_IOS) return;
        if (!('mediaSession' in navigator) || typeof navigator.mediaSession.setPositionState !== 'function') return;
        const el = getAudio(activeDeck);
        const src = el ? (el.getAttribute('src') || '') : '';
        if (!el || !src || src.startsWith('data:audio/wav')) return;
        const dur = el.duration;
        const pos = el.currentTime || 0;
        if (!isFinite(dur) || dur <= 0 || !isFinite(pos) || pos < 0) return;
        const confirmedActive = !!(deckState === 'playing' && !el.paused && !el.ended);
        const isPlaying = (typeof overridePlaying === 'boolean')
            ? (overridePlaying && confirmedActive)
            : confirmedActive;
        const now = Date.now();
        if (!force && now - lastMediaPosSyncMs < 1000) return;
        lastMediaPosSyncMs = now;
        try {
            navigator.mediaSession.playbackState = isPlaying ? 'playing' : 'paused';
            navigator.mediaSession.setPositionState({
                duration: dur,
                playbackRate: isPlaying ? Math.max(0.5, Number(el.playbackRate) || 1.0) : 0.0,
                position: Math.min(dur, Math.max(0, pos))
            });
        } catch (_) {}
    }

    function pushNativeMediaSync(forceEnforce, overridePlaying, isRealPlayingStart, notifyRustPause) {
        const now = Date.now();
        if (!forceEnforce && !isRealPlayingStart && !notifyRustPause && now - lastNativeSyncMs < 1000) return;
        lastNativeSyncMs = now;
        const el = getAudio(activeDeck);
        const src = (el && el.getAttribute('src')) || '';
        const hasRealSrc = !!(el && src && !src.startsWith('data:audio/wav'));
        const confirmedActive = !!(hasRealSrc && deckState === 'playing' && !el.paused && !el.ended);
        const realPlaying = (typeof overridePlaying === 'boolean')
            ? (overridePlaying && confirmedActive)
            : confirmedActive;
        const cur = (hasRealSrc && isFinite(el.currentTime) && el.currentTime >= 0) ? el.currentTime : lastCurSec;
        const dur = (hasRealSrc && isFinite(el.duration) && el.duration > 0) ? el.duration : lastDurSec;
        lastPlaying = realPlaying;
        // На iOS шлём mediaSync напрямую через async WKScriptMessageHandler (spBridge) с gen + trackId —
        // БЕЗ синхронных XHR в dioxus://index.html/__events и с жёсткой отсечкой устаревших треков!
        if (postIosBridge({
            type: 'mediaSync',
            gen: currentReqId,
            trackId: activeTrackId,
            playing: realPlaying ? 1 : 0,
            pos: Number(cur || 0),
            dur: Number(dur || 0),
            force: forceEnforce ? 1 : 0,
            keepAlive: iosKeepAliveActive ? 1 : 0,
            started: (isRealPlayingStart && realPlaying) ? 1 : 0,
            notifyRustPause: (notifyRustPause && deckState !== 'loading') ? 1 : 0,
            userPaused: userPaused ? 1 : 0,
            title: (forceEnforce && lastMediaMeta && lastMediaMeta.title) ? lastMediaMeta.title : '',
            artist: (forceEnforce && lastMediaMeta && lastMediaMeta.artist) ? lastMediaMeta.artist : '',
            album: (forceEnforce && lastMediaMeta && lastMediaMeta.album) ? lastMediaMeta.album : '',
            cover: (forceEnforce && lastMediaMeta && lastMediaMeta.coverUrl) ? lastMediaMeta.coverUrl : ''
        })) {
            return;
        }
        const inp = document.getElementById('sp-media-sync');
        if (inp) {
            inp.value = String(currentReqId) + '|' + String(activeTrackId || '') + '|' + (realPlaying ? '1' : '0') + '|' + Number(cur || 0).toFixed(2) + '|' + Number(dur || 0).toFixed(2) + '|' + (forceEnforce ? '1' : '0');
            inp.dispatchEvent(new Event('input', { bubbles: true }));
        }
    }

    window.__spHaptic = function(style) {
        const code = style === 'medium' ? 1 : (style === 'selection' ? 2 : 0);
        if (postIosBridge({ type: 'haptic', style: code })) return;
        const inp = document.getElementById('sp-haptic');
        if (!inp) return;
        inp.value = String(code) + ':' + Date.now();
        inp.dispatchEvent(new Event('input', { bubbles: true }));
    };

    function bindMobileMiniPlayerSwipeOnce() {
        if (window.__spMiniSwipeBound) return;
        window.__spMiniSwipeBound = true;
        let activeMini = null;
        let startX = 0;
        let startY = 0;
        let lastDx = 0;
        let axis = null;
        let swiped15 = false;

        document.addEventListener('touchstart', (e) => {
            if (!e.touches || e.touches.length !== 1) return;
            const target = e.target;
            if (!target || !target.closest) return;
            const mini = target.closest('.mobile-mini-player');
            if (!mini) return;
            activeMini = mini;
            startX = e.touches[0].clientX;
            startY = e.touches[0].clientY;
            lastDx = 0;
            axis = null;
            swiped15 = false;
        }, { passive: true });

        document.addEventListener('touchmove', (e) => {
            if (!activeMini || !e.touches || e.touches.length !== 1) return;
            const dx = e.touches[0].clientX - startX;
            const dy = e.touches[0].clientY - startY;
            if (axis === null && (Math.abs(dx) > 10 || Math.abs(dy) > 10)) {
                axis = Math.abs(dx) > Math.abs(dy) ? 'x' : 'y';
            }
            if (axis !== 'x') return;
            e.preventDefault();
            lastDx = dx;
            if (Math.abs(dx) > 15) swiped15 = true;
            const width = activeMini.offsetWidth || 320;
            const shift = Math.max(-width, Math.min(width, dx));
            activeMini.style.transition = 'none';
            activeMini.style.transform = 'translateX(' + shift + 'px)';
            activeMini.style.opacity = String(Math.max(0.2, 1 - Math.abs(shift) / (width * 1.15)));
        }, { passive: false });

        const finishSwipe = (isEnd) => {
            if (!activeMini) return;
            const el = activeMini;
            const dx = lastDx;
            const lockedX = axis === 'x';
            if (swiped15) {
                window.__spMiniSwipeSuppressClickUntil = Date.now() + 520;
            }
            activeMini = null;
            axis = null;
            lastDx = 0;
            swiped15 = false;

            if (isEnd && lockedX && Math.abs(dx) > 50) {
                const outDir = dx < 0 ? -1 : 1;
                window.__spHaptic?.('light');
                window.__spDeck?.prepareSwitch?.();
                el.style.transition = 'transform 0.16s ease-out, opacity 0.16s ease-out';
                el.style.transform = 'translateX(' + (outDir * 110) + '%)';
                el.style.opacity = '0';
                setTimeout(() => {
                    const btn = document.getElementById(dx < -50 ? 'sp-ms-next' : 'sp-ms-prev');
                    if (btn) btn.click();
                    const fresh = document.querySelector('.mobile-mini-player') || el;
                    if (fresh) {
                        fresh.style.transition = 'none';
                        fresh.style.transform = 'translateX(' + (-outDir * 110) + '%)';
                        fresh.style.opacity = '0';
                        void fresh.offsetWidth;
                        fresh.style.transition = 'transform 0.18s cubic-bezier(0.22, 1, 0.36, 1), opacity 0.18s ease-out';
                        fresh.style.transform = 'translateX(0px)';
                        fresh.style.opacity = '1';
                    }
                }, 160);
                return;
            }

            el.style.transition = 'transform 0.2s cubic-bezier(0.22, 1, 0.36, 1), opacity 0.2s ease-out';
            el.style.transform = 'translateX(0px)';
            el.style.opacity = '1';
        };

        document.addEventListener('touchend', () => finishSwipe(true), { passive: true });
        document.addEventListener('touchcancel', () => finishSwipe(false), { passive: true });

        document.addEventListener('click', (e) => {
            if (Date.now() >= (window.__spMiniSwipeSuppressClickUntil || 0)) return;
            const target = e.target;
            if (!target || !target.closest) return;
            if (!target.closest('.mobile-mini-player')) return;
            e.stopPropagation();
            e.preventDefault();
        }, true);
    }

    function bindMobileNowPlayingSwipeDownOnce() {
        if (window.__spNpSwipeBound) return;
        window.__spNpSwipeBound = true;
        let npEl = null;
        let startX = 0;
        let startY = 0;
        let lastDy = 0;
        let dragging = false;

        document.addEventListener('touchstart', (e) => {
            if (!e.touches || e.touches.length !== 1) return;
            const t = e.target;
            if (!t || !t.closest) return;
            const ov = t.closest('.mob-np-overlay');
            if (!ov || ov.scrollTop > 4) return;
            if (t.closest('input, button, .mob-np-lyrics-scroll')) return;
            npEl = ov;
            startX = e.touches[0].clientX;
            startY = e.touches[0].clientY;
            lastDy = 0;
            dragging = false;
        }, { passive: true });

        document.addEventListener('touchmove', (e) => {
            if (!npEl || !e.touches || e.touches.length !== 1) return;
            const dy = e.touches[0].clientY - startY;
            const dx = e.touches[0].clientX - startX;
            if (!dragging) {
                if (dy > 14 && dy > Math.abs(dx) * 1.2) {
                    dragging = true;
                } else if (Math.abs(dx) > 14 || dy < -10) {
                    npEl = null;
                    return;
                } else {
                    return;
                }
            }
            if (dy <= 0) return;
            e.preventDefault();
            lastDy = dy;
            npEl.style.transition = 'none';
            npEl.style.transform = 'translateY(' + dy + 'px)';
        }, { passive: false });

        const finishNp = () => {
            if (!npEl) return;
            const el = npEl;
            const dy = lastDy;
            const wasDragging = dragging;
            npEl = null;
            dragging = false;
            lastDy = 0;
            if (!wasDragging) return;
            if (dy > 90) {
                window.__spHaptic?.('light');
                el.style.transition = 'transform 0.24s cubic-bezier(0.32, 0.72, 0, 1)';
                el.style.transform = 'translateY(100%)';
                setTimeout(() => {
                    const b = document.getElementById('sp-close-mob-np');
                    if (b) b.click();
                }, 220);
            } else {
                el.style.transition = 'transform 0.22s cubic-bezier(0.32, 0.72, 0, 1)';
                el.style.transform = 'translateY(0px)';
            }
        };

        document.addEventListener('touchend', finishNp, { passive: true });
        document.addEventListener('touchcancel', finishNp, { passive: true });
    }

    function bindUiPolishOnce() {
        if (window.__spUiPolishBound) return;
        window.__spUiPolishBound = true;
        // Haptic on scrubbing start
        document.addEventListener('touchstart', (e) => {
            const t = e.target;
            if (t && t.closest && t.closest('input.sp-range')) {
                window.__spHaptic?.('light');
            }
        }, { passive: true });

        // Smooth cover fade-in on load
        const markImg = (img) => {
            if (!img || img.tagName !== 'IMG' || img.dataset.spFadeInit) return;
            img.dataset.spFadeInit = '1';
            if (img.complete && img.naturalWidth > 0) {
                img.classList.add('sp-img-ready');
            } else {
                img.classList.add('sp-img-fade');
                img.addEventListener('load', () => img.classList.add('sp-img-ready'), { once: true });
                img.addEventListener('error', () => img.classList.add('sp-img-ready'), { once: true });
            }
        };
        document.querySelectorAll('img').forEach(markImg);
        try {
            const mo = new MutationObserver((muts) => {
                for (const m of muts) {
                    for (const n of m.addedNodes) {
                        if (n.nodeType !== 1) continue;
                        if (n.tagName === 'IMG') markImg(n);
                        else if (n.querySelectorAll) n.querySelectorAll('img').forEach(markImg);
                    }
                }
            });
            mo.observe(document.documentElement, { childList: true, subtree: true });
        } catch (_) {}
    }

    function applyMediaSessionHandlers() {
        if (IS_IOS) return;
        if (!('mediaSession' in navigator)) return;
        const bind = (act, fn) => {
            try { navigator.mediaSession.setActionHandler(act, fn); } catch (_) {}
        };
        // Явно отключаем перемотку ±10с, чтобы на экране блокировки (iOS/Android/Windows) были «|<» и «>|»
        bind('seekbackward', null);
        bind('seekforward', null);
        bind('play', () => window.__spDeck?.play());
        bind('pause', () => {
            if (deckState === 'loading') return;
            window.__spDeck?.pause();
        });
        bind('previoustrack', () => {
            postIosBridge({ type: 'beginBgTask', gen: currentReqId, trackId: activeTrackId });
            const b = document.getElementById('sp-ms-prev');
            if (b) b.click();
        });
        bind('nexttrack', () => {
            postIosBridge({ type: 'beginBgTask', gen: currentReqId, trackId: activeTrackId });
            const b = document.getElementById('sp-ms-next');
            if (b) b.click();
        });
        bind('seekto', (details) => {
            if (details && isFinite(Number(details.seekTime))) {
                window.__spDeck?.seekToSec(Number(details.seekTime));
            }
        });
    }

    function bindMediaSessionHandlersOnce() {
        applyMediaSessionHandlers();
    }

    function unlockDecks(_forceRefresh) {
        if (IS_IOS) return;
        resumeAnalyser();
        const activeEl = getAudio(activeDeck);
        if (activeEl) {
            ensureIosAudible(activeEl);
            if (IS_IOS) {
                try { activeEl.removeAttribute('crossorigin'); } catch (_) {}
            }
        }
        const activeSrc = activeEl ? (activeEl.getAttribute('src') || '') : '';
        const activeHasReal = !!(activeSrc && !activeSrc.startsWith('data:audio/wav'));
        if (activeHasReal) {
            if (activeEl && !activeEl.paused && !activeEl.ended) {
                deckUnlocked[activeDeck] = true;
            }
            return;
        }
        const alreadyUnlocked = IS_IOS ? !!deckUnlocked[activeDeck] : (deckUnlocked[0] && deckUnlocked[1]);
        // Разблокируем d0 строго ОДИН раз в состоянии 'idle' на пустой деке (с debounce 400мс),
        // чтобы никогда не конфликтовать с playNow / загрузкой реального трека!
        if (alreadyUnlocked || deckState !== 'idle' || playCallPending) {
            return;
        }
        const nowMs = Date.now();
        if (nowMs - lastUnlockGestureMs < 400) {
            return;
        }
        lastUnlockGestureMs = nowMs;
        if (!IS_IOS || !activeEl) return;
        try {
            if (activeSrc !== SILENT_WAV) {
                activeEl.src = SILENT_WAV;
            }
            const pr = activeEl.play();
            if (pr && typeof pr.then === 'function') {
                pr.then(() => {
                    deckUnlocked[activeDeck] = true;
                    try {
                        if (deckState === 'idle' && !iosKeepAliveActive && (activeEl.getAttribute('src') || '') === SILENT_WAV) {
                            suppressPauseNotify = true;
                            suppressPauseUntilMs = Date.now() + 250;
                            notePauseReason('unlock_silent');
                            activeEl.pause();
                            suppressPauseNotify = false;
                        }
                    } catch (_) {
                        suppressPauseNotify = false;
                    }
                }).catch(() => {});
            } else {
                deckUnlocked[activeDeck] = true;
            }
        } catch (_) {}
    }

    function confirmRealPlaybackStarted(el, reqId) {
        if (!el || el !== getAudio(activeDeck)) return false;
        if (reqId != null && reqId !== currentReqId) return false;
        if (activeTrackId && deckTrackIds[activeDeck] && deckTrackIds[activeDeck] !== activeTrackId) return false;
        const src = el.getAttribute('src') || '';
        if (!src || src.startsWith('data:audio/wav')) return false;
        if (el.paused || el.ended) return false;
        ensureIosAudible(el);
        const alreadyConfirmed = (deckState === 'playing' && loadingNotifiedReqId === currentReqId);
        deckState = 'playing';
        lastStep = 'playing';
        lastPlayErr = 'none';
        silentHangRetries = 0;
        clearLoadTimers();
        clearStallWatchdog();
        stopIosKeepAlive(el);
        deckUnlocked[activeDeck] = true;
        if (!alreadyConfirmed) {
            loadingNotifiedReqId = currentReqId;
            applyMediaSessionHandlers();
            applyMediaSessionMetadata();
            syncMediaSessionPlaybackState(true);
            syncMediaSessionPosition(true, true);
            pushNativeMediaSync(true, true, true, false);
            triggerState(true, true);

            const expectedGen = currentReqId;
            const expectedTid = activeTrackId;
            const reapplyPlayingState = () => {
                if (expectedGen !== currentReqId || expectedTid !== activeTrackId) return;
                if (deckState !== 'playing' || el !== getAudio(activeDeck)) return;
                if (el.paused || el.ended) return;
                const s = el.getAttribute('src') || '';
                if (!s || s.startsWith('data:audio/wav')) return;
                ensureIosAudible(el);
                applyMediaSessionHandlers();
                applyMediaSessionMetadata();
                syncMediaSessionPlaybackState(true);
                syncMediaSessionPosition(true, true);
                pushNativeMediaSync(true, true, false, false);
                triggerState(true);
            };
            setTimeout(reapplyPlayingState, 300);
            setTimeout(reapplyPlayingState, 900);
        }
        return true;
    }

    function markTrackStarted(el, reqId) {
        if (!el || el !== getAudio(activeDeck)) return false;
        if (reqId != null && reqId !== currentReqId) return false;
        const src = el.getAttribute('src') || '';
        if (!src || src.startsWith('data:audio/wav')) return false;
        if (el.paused || el.ended) return false;
        const cur = Number(el.currentTime) || 0;
        if (playingEventSeen && cur > playStartCurSec + 0.02) {
            return confirmRealPlaybackStarted(el, reqId != null ? reqId : currentReqId);
        }
        return false;
    }

    function reloadDeckAtCurrentTime(el, reqId, reason) {
        if (!el || el !== getAudio(activeDeck)) return false;
        const curSrc = el.getAttribute('src') || '';
        if (!curSrc || curSrc.startsWith('data:audio/wav')) return false;
        const resumePos = (isFinite(el.currentTime) && el.currentTime > 0.5)
            ? el.currentTime
            : ((isFinite(lastCurSec) && lastCurSec > 0.5) ? lastCurSec : 0);
        const freshUrl = rewriteLocalProxyUrl(curSrc, localProxyPort);
        logDeckLine('[Deck] reloadDeckAtCurrentTime (' + (reason || 'reload') + ', t=' + resumePos.toFixed(2) + 's, rs=' + el.readyState + ')');
        deckState = 'loading';
        playingEventSeen = false;
        playAttemptCount = 0;
        playLoadRetries = 0;
        lastStep = 'reload_' + (reason || 'src');
        lastPlayErr = 'none';
        playNowStartedAtMs = Date.now();
        playStartCurSec = resumePos;
        lastProgressCur = resumePos;
        lastProgressAtMs = Date.now();
        pendingSeekSec = resumePos > 0 ? resumePos : null;
        clearLoadTimers();
        clearStallWatchdog();
        clearUnexpectedPauseRetries();
        switchEpoch++;
        if (IS_IOS) {
            postIosBridge({ type: 'beginBgTask', gen: currentReqId, trackId: activeTrackId });
            stopIosKeepAlive(el);
        }
        suppressPauseNotify = true;
        suppressPauseUntilMs = Date.now() + 250;
        notePauseReason('stall_reload');
        try {
            if (!el.paused) el.pause();
        } catch (_) {
        } finally {
            suppressPauseNotify = false;
        }
        try { el.loop = false; } catch (_) {}
        ensureIosAudible(el);
        el.src = freshUrl;
        try { el.load(); } catch (_) {}
        if (resumePos > 0) {
            try { el.currentTime = resumePos; } catch (_) {}
        }
        applyRateToElement(el);
        armLoadDeadline(el, reqId != null ? reqId : currentReqId);
        startProgressWatchdog();
        ensurePlay(el, reqId != null ? reqId : currentReqId, 'reload_' + (reason || 'src'));
        return true;
    }

    function clearStallWatchdog() {
        if (stallTimer) {
            clearTimeout(stallTimer);
            stallTimer = null;
        }
        stallStartCur = null;
    }

    function fallbackOrRetryActiveDeck(el, reqId, reason, overrideResumeSec) {
        if (reqId != null && reqId !== currentReqId) return;
        const idx = activeDeck;
        if (!el || el !== getAudio(idx)) return;
        const nextFallback = (deckFallbacks[idx] || []).shift();
        if (nextFallback) {
            try { console.warn('[Audio] switching to fallback after ' + reason + ': ' + nextFallback); } catch (_) {}
            deckState = 'loading';
            playingEventSeen = false;
            playAttemptCount = 0;
            playLoadRetries = 0;
            lastStep = 'fallback_' + (reason || 'err');
            lastPlayErr = 'none';
            playNowStartedAtMs = Date.now();
            lastProgressAtMs = Date.now();
            clearLoadTimers();
            clearStallWatchdog();
            clearUnexpectedPauseRetries();
            switchEpoch++;
            if (IS_IOS) stopIosKeepAlive(el);
            suppressPauseNotify = true;
            suppressPauseUntilMs = Date.now() + 250;
            notePauseReason('playNow_replace');
            try { if (!el.paused) el.pause(); } catch (_) {}
            finally { suppressPauseNotify = false; }
            ensureIosAudible(el);
            el.src = rewriteLocalProxyUrl(nextFallback, localProxyPort);
            try { el.load(); } catch (_) {}
            applyRateToElement(el);
            armLoadDeadline(el, currentReqId);
            startProgressWatchdog();
            ensurePlay(el, currentReqId, 'fallback');
            return;
        }
        deckState = 'loading';
        playingEventSeen = false;
        clearLoadTimers();
        const curPos = (isFinite(el.currentTime) && el.currentTime > 1) ? el.currentTime : 0;
        const pendPos = (pendingSeekSec != null && isFinite(pendingSeekSec) && pendingSeekSec > 1) ? pendingSeekSec : 0;
        const ovrPos = (overrideResumeSec != null && isFinite(overrideResumeSec) && overrideResumeSec > 1) ? overrideResumeSec : 0;
        const fallbackLast = (el.readyState === 0 && isFinite(lastCurSec) && lastCurSec > 1) ? lastCurSec : 0;
        const resumeSec = Math.max(ovrPos, curPos, pendPos, fallbackLast);
        if (IS_IOS && shouldBePlaying && !userPaused) {
            postIosBridge({ type: 'beginBgTask', gen: currentReqId, trackId: activeTrackId });
            startIosKeepAlive(el, 'retry_' + reason);
        } else {
            resetAudioDeck(idx, IS_IOS);
        }
        triggerAudioRetry(2, currentReqId, resumeSec);
    }

    function armStallWatchdog(el, reqId, isMidPlaybackStall) {
        clearStallWatchdog();
        if (!el || deckState !== 'playing') return;
        const startCur = Number(el.currentTime) || 0;
        stallStartCur = startCur;
        const delayMs = isMidPlaybackStall ? 5500 : 6000;
        stallTimer = setTimeout(() => {
            stallTimer = null;
            if (deckState !== 'playing' || reqId !== currentReqId || !shouldBePlaying || userPaused || osInterrupted) return;
            if (el !== getAudio(activeDeck)) return;
            const src = el.getAttribute('src') || '';
            if (!src || src.startsWith('data:audio/wav')) return;
            const cur = Number(el.currentTime) || 0;
            if (stallStartCur !== null && cur > stallStartCur + 0.15 && !el.paused && !el.ended) {
                clearStallWatchdog();
                return;
            }
            if (el.paused && !el.ended && el.readyState >= 1 && !stallPausedKickDone) {
                stallPausedKickDone = true;
                logDeckLine('[Deck] watchdog: loaded stream was paused (rs=' + el.readyState + ', t=' + cur.toFixed(2) + 's), calling ensurePlay()');
                ensurePlay(el, reqId, 'stall_kick');
                armStallWatchdog(el, reqId, true);
                return;
            }
            if (stallReloadAttempts < 1 && cur > 0.5 && el.readyState >= 1) {
                stallReloadAttempts++;
                reloadDeckAtCurrentTime(el, reqId, 'lte_stall');
                return;
            }
            const stuckZero = el.readyState === 0;
            const stuckNoProgress = (cur <= startCur + 0.15) && (el.paused || el.readyState < 3 || isMidPlaybackStall);
            if (stuckZero || stuckNoProgress) {
                const resumePos = Math.max(cur, (pendingSeekSec != null && isFinite(pendingSeekSec)) ? pendingSeekSec : 0);
                fallbackOrRetryActiveDeck(el, reqId, stuckZero ? 'readyState=0 (6s)' : 'stalled (5.5s)', resumePos);
            }
        }, delayMs);
    }

    function ensurePlay(el, reqId, stepTag) {
        try {
            if (!el) return;
            const expectedReq = reqId != null ? reqId : currentReqId;
            const expectedSwitch = switchEpoch;
            const tag = String(stepTag || 'play');
            if (deckState === 'idle' || deckState === 'paused' || userPaused || osInterrupted || !shouldBePlaying || expectedReq !== currentReqId || el !== getAudio(activeDeck)) return;
            const preSrc = el.getAttribute('src') || '';
            if (!preSrc || preSrc.startsWith('data:audio/wav')) return;
            if (playCallPending) return;
            clearPlayRetry();
            lastStep = tag;
            ensureIosAudible(el);
            playCallPending = true;
            const pr = el.play();
            if (pr && typeof pr.then === 'function') {
                pr.then(() => {
                    if (expectedReq !== currentReqId || expectedSwitch !== switchEpoch || el !== getAudio(activeDeck)) return;
                    playCallPending = false;
                    lastPlayErr = 'none';
                    const src = el.getAttribute('src') || '';
                    if (!src || src.startsWith('data:audio/wav')) return;
                    ensureIosAudible(el);
                    if (!el.paused && !el.ended) {
                        if (el.readyState >= 3 && (stallStartCur === null || (el.currentTime || 0) > stallStartCur + 0.05)) {
                            clearStallWatchdog();
                        }
                        markTrackStarted(el, expectedReq);
                    }
                }).catch((err) => {
                    try {
                        if (expectedReq !== currentReqId || expectedSwitch !== switchEpoch || el !== getAudio(activeDeck)) return;
                        playCallPending = false;
                        if (!err) return;
                        const name = String(err.name || 'PlayError');
                        const msg = String(err.message || err);
                        lastPlayErr = name + (msg && msg !== name ? (':' + msg.slice(0, 64)) : '');
                        const rawSrc = String(el.currentSrc || el.getAttribute('src') || '');
                        const diagStr = formatDeckDiag(el, tag);
                        logDeckLine('[Deck] play() rejected: ' + name + ' ' + msg + ' (' + diagStr + ')');
                        if (deckState === 'idle' || deckState === 'paused' || !shouldBePlaying || userPaused || osInterrupted) {
                            return;
                        }
                        if (name === 'AbortError' && (!rawSrc || rawSrc.startsWith('data:audio/wav'))) {
                            return;
                        }
                        if (name === 'AbortError') {
                            // 1. Буфер уже готов (rs >= 2) — запускаем немедленно (или через 80мс при повторе)
                            if (el.readyState >= 2) {
                                if (playAttemptCount < 3) {
                                    playAttemptCount++;
                                    const delayMs = playAttemptCount === 1 ? 0 : 80;
                                    if (delayMs === 0) {
                                        ensurePlay(el, expectedReq, 'abort_rs' + el.readyState);
                                    } else {
                                        playRetryTimer = setTimeout(() => {
                                            playRetryTimer = null;
                                            if (expectedReq !== currentReqId || expectedSwitch !== switchEpoch || deckState === 'idle' || deckState === 'paused' || userPaused || osInterrupted) return;
                                            if (el.paused && !el.ended && !playCallPending) {
                                                ensurePlay(el, expectedReq, 'abort_rs' + el.readyState + '_r' + playAttemptCount);
                                            }
                                        }, delayMs);
                                    }
                                    return;
                                }
                                deckState = 'paused';
                                clearLoadTimers();
                                clearStallWatchdog();
                                triggerError('Не удалось запустить аудио (AbortError): ' + diagStr);
                                return;
                            }
                            // 2. Поток активно грузится (rs < 2, ns === 2) — ждём loadeddata/canplay (под 8с дедлайном)
                            if (el.networkState === 2) {
                                let fired = false;
                                const onReady = (ev) => {
                                    if (fired) return;
                                    fired = true;
                                    clearPlayRetry();
                                    if (expectedReq !== currentReqId || expectedSwitch !== switchEpoch || deckState === 'idle' || deckState === 'paused' || userPaused || osInterrupted || el !== getAudio(activeDeck)) return;
                                    const liveSrc = el.getAttribute('src') || '';
                                    if (!liveSrc || liveSrc.startsWith('data:audio/wav')) return;
                                    if (!el.paused && !el.ended) {
                                        markTrackStarted(el, expectedReq);
                                        return;
                                    }
                                    if (!playCallPending) {
                                        ensurePlay(el, expectedReq, 'on_' + (ev && ev.type ? ev.type : 'ready'));
                                    }
                                };
                                el.addEventListener('loadeddata', onReady, { once: true });
                                el.addEventListener('canplay', onReady, { once: true });
                                playRetryCleanup = () => {
                                    try { el.removeEventListener('loadeddata', onReady); } catch (_) {}
                                    try { el.removeEventListener('canplay', onReady); } catch (_) {}
                                };
                                // Исключаем гонку, если readyState успел стать >= 2 прямо до подписки
                                if (el.readyState >= 2) {
                                    onReady({ type: 'rs_now' });
                                }
                                return;
                            }
                            // 3. rs < 2 и ns !== 2 (загрузка НЕ идёт): не ждём вечно — делаем 1 повторный load() или ошибку
                            if (playLoadRetries < 1 && el.networkState !== 3) {
                                playLoadRetries++;
                                logDeckLine('[Deck] AbortError at rs=' + el.readyState + ' ns=' + el.networkState + ', retrying load()');
                                ensureIosAudible(el);
                                try { el.load(); } catch (_) {}
                                ensurePlay(el, expectedReq, 'abort_reload_ns' + el.networkState);
                                return;
                            }
                            if ((deckFallbacks[activeDeck] || []).length > 0) {
                                fallbackOrRetryActiveDeck(el, expectedReq, 'abort_ns' + el.networkState);
                                return;
                            }
                            deckState = 'paused';
                            clearLoadTimers();
                            clearStallWatchdog();
                            triggerError('Не удалось запустить аудио (AbortError): ' + diagStr);
                            return;
                        }
                        if (name === 'NotAllowedError') {
                            if (playAttemptCount < 1) {
                                playAttemptCount++;
                                playRetryTimer = setTimeout(() => {
                                    playRetryTimer = null;
                                    if (expectedReq !== currentReqId || expectedSwitch !== switchEpoch || deckState === 'idle' || deckState === 'paused' || userPaused || osInterrupted) return;
                                    if (el.paused && !el.ended && !playCallPending) {
                                        ensurePlay(el, expectedReq, 'notallowed_retry');
                                    }
                                }, 150);
                                return;
                            }
                            deckState = 'paused';
                            clearLoadTimers();
                            clearStallWatchdog();
                            triggerError('Автозапуск заблокирован (NotAllowedError): ' + diagStr);
                            return;
                        }
                        if (name === 'NotSupportedError') {
                            fallbackOrRetryActiveDeck(el, expectedReq, 'NotSupportedError');
                            return;
                        }
                        deckState = 'paused';
                        clearLoadTimers();
                        clearStallWatchdog();
                        triggerError('Ошибка аудио (' + name + '): ' + diagStr);
                    } catch (innerErr) {
                        playCallPending = false;
                        deckState = 'paused';
                        clearLoadTimers();
                        clearStallWatchdog();
                        triggerError('JS ensurePlay catch error: ' + String(innerErr && innerErr.message ? innerErr.message : innerErr));
                    }
                });
            } else {
                playCallPending = false;
                if (!el.paused && !el.ended) {
                    markTrackStarted(el, expectedReq);
                }
            }
        } catch (err) {
            playCallPending = false;
            deckState = 'paused';
            lastPlayErr = 'JS:' + String(err && err.message ? err.message : err);
            clearLoadTimers();
            clearStallWatchdog();
            triggerError('JS ensurePlay error: ' + formatDeckDiag(el, stepTag));
        }
    }

    function safePlay(el, reqId, stepTag) {
        ensurePlay(el, reqId, stepTag);
    }

    function resumeAnalyser() {
        try {
            if (audioCtx && audioCtx.state === 'suspended') {
                audioCtx.resume().catch(() => {});
            }
        } catch (_) {}
    }

    function hasActiveLoopAB() {
        return loopA != null && loopB != null && loopB > loopA + 0.35;
    }

    function getAudio(idx) {
        ensureDeckElements();
        if (IS_IOS && idx !== 0) return null;
        return deckEls[idx] || document.getElementById('sp-audio-' + idx);
    }

    function updateLoopBracketUi(dur) {
        const bar = document.getElementById('pb-ab-track');
        if (!bar) return;
        if (loopA != null && loopB != null && loopB > loopA && dur > 0) {
            const left = Math.max(0, Math.min(100, (loopA / dur) * 100));
            const right = Math.max(left, Math.min(100, (loopB / dur) * 100));
            bar.style.display = 'block';
            bar.style.left = left + '%';
            bar.style.width = Math.max(0.8, right - left) + '%';
        } else {
            bar.style.display = 'none';
        }
    }

    function checkLoopAB() {
        if (loopA == null || loopB == null || loopB <= loopA + 0.35) return;
        const cur = getAudio(activeDeck);
        if (!cur || cur.paused || !cur.getAttribute('src')) return;
        if (cur.currentTime >= loopB) {
            try { cur.currentTime = loopA; } catch (_) {}
        }
    }

    function ensureLoopTimer() {
        if (loopA != null && loopB != null && loopB > loopA + 0.35) {
            if (!loopPollTimer) {
                loopPollTimer = setInterval(checkLoopAB, 100);
            }
        } else if (loopPollTimer) {
            clearInterval(loopPollTimer);
            loopPollTimer = null;
        }
    }

    function resetDynamicAccentVars() {
        const root = document.documentElement;
        root.style.setProperty('--dynamic-accent', '#1db954');
        root.style.setProperty('--dynamic-accent-hover', '#1ed760');
        root.style.setProperty('--dynamic-hero-tint', 'rgba(29, 185, 84, 0.22)');
    }

    function rgbToHsl(r, g, b) {
        r /= 255; g /= 255; b /= 255;
        const max = Math.max(r, g, b), min = Math.min(r, g, b);
        let h = 0, s = 0, l = (max + min) / 2;
        if (max !== min) {
            const d = max - min;
            s = l > 0.5 ? d / (2 - max - min) : d / (max + min);
            switch (max) {
                case r: h = (g - b) / d + (g < b ? 6 : 0); break;
                case g: h = (b - r) / d + 2; break;
                case b: h = (r - g) / d + 4; break;
            }
            h /= 6;
        }
        return [h, s, l];
    }

    function hslToRgb(h, s, l) {
        function hue2rgb(p, q, t) {
            if (t < 0) t += 1;
            if (t > 1) t -= 1;
            if (t < 1 / 6) return p + (q - p) * 6 * t;
            if (t < 1 / 2) return q;
            if (t < 2 / 3) return p + (q - p) * (2 / 3 - t) * 6;
            return p;
        }
        let r, g, b;
        if (s === 0) { r = g = b = l; }
        else {
            const q = l < 0.5 ? l * (1 + s) : l + s - l * s;
            const p = 2 * l - q;
            r = hue2rgb(p, q, h + 1 / 3);
            g = hue2rgb(p, q, h);
            b = hue2rgb(p, q, h - 1 / 3);
        }
        return [Math.round(r * 255), Math.round(g * 255), Math.round(b * 255)];
    }

    function extractCoverColor(url) {
        if (!dynamicThemeOn || !url) {
            if (!dynamicThemeOn) resetDynamicAccentVars();
            return;
        }
        lastThemeCover = url;
        try {
            const img = new Image();
            img.crossOrigin = 'anonymous';
            img.onload = function() {
                if (!dynamicThemeOn || lastThemeCover !== url) return;
                try {
                    const canvas = document.createElement('canvas');
                    canvas.width = 24;
                    canvas.height = 24;
                    const ctx = canvas.getContext('2d', { willReadFrequently: true });
                    if (!ctx) return;
                    ctx.drawImage(img, 0, 0, 24, 24);
                    const data = ctx.getImageData(0, 0, 24, 24).data;
                    let bestR = 29, bestG = 185, bestB = 84;
                    let sumR = 0, sumG = 0, sumB = 0, wSum = 0;
                    for (let i = 0; i < data.length; i += 4) {
                        const r = data[i], g = data[i + 1], b = data[i + 2], a = data[i + 3];
                        if (a < 180) continue;
                        const [h, s, l] = rgbToHsl(r, g, b);
                        if (l < 0.12 || l > 0.90) continue;
                        const weight = 0.25 + s * s * 3.0 + (1 - Math.abs(l - 0.5)) * 0.8;
                        sumR += r * weight;
                        sumG += g * weight;
                        sumB += b * weight;
                        wSum += weight;
                    }
                    if (wSum > 0.1) {
                        bestR = sumR / wSum;
                        bestG = sumG / wSum;
                        bestB = sumB / wSum;
                    }
                    const [bh, bs, bl] = rgbToHsl(bestR, bestG, bestB);
                    const sAcc = Math.max(0.42, Math.min(0.82, bs * 1.15));
                    const lAcc = Math.max(0.46, Math.min(0.60, bl));
                    const [ar, ag, ab] = hslToRgb(bh, sAcc, lAcc);
                    const [hr, hg, hb] = hslToRgb(bh, Math.min(0.88, sAcc + 0.06), Math.min(0.68, lAcc + 0.08));
                    const hex = '#' + [ar, ag, ab].map(x => x.toString(16).padStart(2, '0')).join('');
                    const hexHover = '#' + [hr, hg, hb].map(x => x.toString(16).padStart(2, '0')).join('');
                    const root = document.documentElement;
                    root.style.setProperty('--dynamic-accent', hex);
                    root.style.setProperty('--dynamic-accent-hover', hexHover);
                    root.style.setProperty('--dynamic-hero-tint', `rgba(${ar}, ${ag}, ${ab}, 0.28)`);
                } catch (_) {}
            };
            img.src = url;
        } catch (_) {}
    }

    function bindLyricsScrollPause() {
        const col = document.querySelector('.imm-lyrics-col');
        if (!col || col.dataset.spScrollBound) return;
        col.dataset.spScrollBound = '1';
        const pauseAuto = () => { userScrollPauseUntil = Date.now() + 3000; };
        col.addEventListener('wheel', pauseAuto, { passive: true });
        col.addEventListener('touchstart', pauseAuto, { passive: true });
        col.addEventListener('touchmove', pauseAuto, { passive: true });
    }

    function syncClipVideo(cur, playing) {
        const videos = document.querySelectorAll('.sp-sync-clip-video, #sp-clip-video, #sp-global-bg-video');
        if (!videos.length) return;
        videos.forEach((v) => {
            v.muted = true;
            if (playing) {
                if (v.paused && v.readyState >= 1) {
                    const pr = v.play();
                    if (pr && typeof pr.catch === 'function') pr.catch(() => {});
                }
            } else {
                if (!v.paused) {
                    try { v.pause(); } catch (_) {}
                }
            }
            if (v.readyState >= 1 && isFinite(v.duration) && v.duration > 2) {
                const target = cur % v.duration;
                if (Math.abs(v.currentTime - target) > 0.75) {
                    try { v.currentTime = target; } catch (_) {}
                }
            }
        });
    }

    function fmt(sec) {
        if (!isFinite(sec) || sec < 0) return '0:00';
        const m = Math.floor(sec / 60);
        const s = Math.floor(sec % 60);
        return m + ':' + (s < 10 ? '0' : '') + s;
    }

    function updateSyncedLyrics(curSec, forceIdx) {
        bindLyricsScrollPause();
        const nodes = document.querySelectorAll('.lyric-line[data-ts]');
        if (!nodes.length) { lastActiveLyricIdx = -1; return; }
        let activeIdx = -1;
        if (forceIdx != null && isFinite(Number(forceIdx))) {
            const fi = Number(forceIdx) | 0;
            if (fi >= 0 && fi < nodes.length) activeIdx = fi;
        }
        if (activeIdx < 0) {
            const effectiveSec = (Number(curSec) || 0) + lyricsOffsetSec + 0.30;
            for (let i = 0; i < nodes.length; i++) {
                const ts = parseFloat(nodes[i].dataset.ts || '0');
                if (effectiveSec >= ts) activeIdx = i;
                else break;
            }
        }
        if (forceIdx == null && activeIdx === lastActiveLyricIdx) return;
        lastActiveLyricIdx = activeIdx;
        for (let i = 0; i < nodes.length; i++) {
            nodes[i].classList.toggle('active', i === activeIdx);
            nodes[i].classList.toggle('past', i < activeIdx);
        }
        if (activeIdx >= 0 && Date.now() > userScrollPauseUntil) {
            try {
                const node = nodes[activeIdx];
                const col = node.closest('.imm-lyrics-col') || node.closest('.imm-body');
                if (col) {
                    const colRect = col.getBoundingClientRect();
                    const nodeRect = node.getBoundingClientRect();
                    const targetTop = col.scrollTop + (nodeRect.top - colRect.top) - (col.clientHeight * 0.44) + (nodeRect.height * 0.5);
                    col.scrollTo({ top: Math.max(0, targetTop), behavior: 'smooth' });
                } else if (typeof node.scrollIntoView === 'function') {
                    node.scrollIntoView({ behavior: 'smooth', block: 'center' });
                }
            } catch (_) {}
        }
    }

    function updateImmersiveProgress(cur, dur) {
        const pct = dur > 0 ? Math.min(100, Math.max(0, (cur / dur) * 100)) : 0;
        const is_s = document.getElementById('imm-scrub');
        const ic = document.getElementById('imm-cur');
        const ir = document.getElementById('imm-rem');
        if (is_s && dur > 0) { is_s.value = pct; is_s.style.setProperty('--pct', pct + '%'); }
        if (ic) ic.textContent = fmt(cur);
        if (ir && dur > 0) ir.textContent = '-' + fmt(Math.max(0, dur - cur));
    }

    function updateProgressUi(cur, dur) {
        lastCurSec = cur || 0;
        lastDurSec = dur || 0;
        const pct = dur > 0 ? Math.min(100, Math.max(0, (cur / dur) * 100)) : 0;
        const curStr = fmt(cur);
        const durStr = fmt(dur);

        const s = document.getElementById('pb-scrub');
        const c = document.getElementById('pb-cur');
        const durEl = document.getElementById('pb-dur');
        if (s && dur > 0) { s.value = pct; s.style.setProperty('--pct', pct + '%'); }
        if (c) c.textContent = curStr;
        if (durEl && dur > 0) durEl.textContent = durStr;

        const ms = document.getElementById('mob-scrub');
        const mc = document.getElementById('mob-cur');
        const md = document.getElementById('mob-dur');
        const mf = document.getElementById('mob-mini-fill');
        if (!mobScrubActive) {
            if (ms && dur > 0) {
                const maxVal = Number(ms.max) || 100;
                ms.value = (pct / 100) * maxVal;
                ms.style.setProperty('--pct', pct + '%');
            }
            if (mc) mc.textContent = curStr;
        }
        if (md && dur > 0) md.textContent = durStr;
        if (mf) mf.style.width = pct + '%';

        updateLoopBracketUi(dur);
        updateImmersiveProgress(cur, dur);
        syncClipVideo(cur, lastPlaying);
        updateSyncedLyrics(cur);
    }

    function resetProgressUi() {
        lastCurSec = 0;
        lastDurSec = 0;
        listenAccumSec = 0;
        listenLastTime = 0;
        const s = document.getElementById('pb-scrub');
        const ms = document.getElementById('mob-scrub');
        const is_s = document.getElementById('imm-scrub');
        const c = document.getElementById('pb-cur');
        const ic = document.getElementById('imm-cur');
        const ir = document.getElementById('imm-rem');
        const mf = document.getElementById('mob-mini-fill');
        if (s) { s.value = 0; s.style.setProperty('--pct', '0%'); }
        if (ms) { ms.value = 0; ms.style.setProperty('--pct', '0%'); }
        if (is_s) { is_s.value = 0; is_s.style.setProperty('--pct', '0%'); }
        if (c) c.textContent = '0:00';
        if (ic) ic.textContent = '0:00';
        if (ir) ir.textContent = '-0:00';
        if (mf) mf.style.width = '0%';
        updateLoopBracketUi(0);
    }

    function clearFade() {
        if (fadeTimer) { clearInterval(fadeTimer); fadeTimer = null; }
        fading = false;
    }

    function stopTransitionMonitor() {
        if (transitionTimer) { clearInterval(transitionTimer); transitionTimer = null; }
    }

    function notePauseReason(reason) {
        lastPauseCaller = String(reason || 'unknown');
        try {
            const st = String((new Error()).stack || '');
            lastPauseStack = st.split('\n').slice(1, 5).map(s => s.trim()).join(' <- ');
        } catch (_) {
            lastPauseStack = '';
        }
    }

    function logDeckLine(line) {
        try { console.log(line); } catch (_) {}
        if (postIosBridge({ type: 'log', line: String(line || '') })) return;
        const pinp = document.getElementById('sp-perf-log');
        if (pinp) {
            pinp.value = line;
            pinp.dispatchEvent(new Event('input', { bubbles: true }));
        }
    }

    function resetAudioDeck(idx, _keepIosUnlock) {
        deckFallbacks[idx] = [];
        deckTrackIds[idx] = '';
        if (IS_IOS && idx !== activeDeck) return;
        setDeckGain(idx, 0, true);
        const a = getAudio(idx);
        if (!a) return;
        const hasSrc = !!(a.getAttribute('src') || '');
        if (!hasSrc && a.paused) return;
        const isActive = (idx === activeDeck);
        const prevSuppress = suppressPauseNotify;
        if (isActive) {
            suppressPauseNotify = true;
            suppressPauseUntilMs = Date.now() + 120;
            notePauseReason('resetAudioDeck_' + idx);
        }
        try {
            stopIosKeepAlive(a);
            if (!a.paused) a.pause();
            try { a.currentTime = 0; } catch (_) {}
            if (!IS_IOS && !wiredDecks[idx]) a.volume = 0;
            if (hasSrc) {
                a.removeAttribute('src');
                a.load();
            }
        } catch (_) {
        } finally {
            if (isActive) suppressPauseNotify = prevSuppress;
        }
    }

    function triggerState(playing, forceNotifyLoad, isExplicitUserPause) {
        const next = !!playing;
        lastPlaying = next;
        syncClipVideo(lastCurSec, lastPlaying);
        if (window.__spViz && window.__spViz.onPlayState) {
            window.__spViz.onPlayState(next);
        }
        // На iOS в фоне не дёргаем синхронный XHR в Dioxus DOM — КРОМЕ первичного подтверждения старта трека
        // (`forceNotifyLoad`), чтобы Rust гарантированно снял `is_loading_track = false` и не уронил 15с watchdog!
        if (IS_IOS && document.hidden && !forceNotifyLoad) {
            pendingUiStateSync = next;
            return;
        }
        pendingUiStateSync = null;
        const inp = document.getElementById('sp-deck-state-input');
        if (inp) {
            inp.value = String(currentReqId) + '|' + String(activeTrackId || '') + '|' + (next ? '1' : '0') + '|' + (isExplicitUserPause ? '1' : '0');
            inp.dispatchEvent(new Event('input', { bubbles: true }));
            return;
        }
        const btn = document.getElementById(next ? 'sp-state-playing' : 'sp-state-paused');
        if (btn) btn.click();
    }

    function triggerError(reason) {
        deckState = 'paused';
        playingEventSeen = false;
        clearLoadTimers();
        stopProgressWatchdog();
        const inp = document.getElementById('sp-audio-error-input');
        if (inp) {
            inp.value = String(currentReqId) + '|' + (reason || 'Не удалось воспроизвести аудиопоток.');
            inp.dispatchEvent(new Event('input', { bubbles: true }));
        }
    }

    function triggerAudioRetry(errCode, reqId, resumeSec) {
        const inp = document.getElementById('sp-audio-retry-input');
        if (inp) {
            const sec = (isFinite(resumeSec) && resumeSec > 3) ? resumeSec.toFixed(1) : '0';
            inp.value = String(errCode) + '|' + String(reqId) + '|' + sec;
            inp.dispatchEvent(new Event('input', { bubbles: true }));
        } else {
            triggerError('Ошибка воспроизведения потока (HTML5 код ' + errCode + ').');
        }
    }

    function triggerListen30s(secs) {
        const inp = document.getElementById('sp-listen-30s');
        if (inp) {
            inp.value = String(Math.max(30, Math.round(secs)));
            inp.dispatchEvent(new Event('input', { bubbles: true }));
        }
    }

    function clearOldDeckResetTimer() {
        if (oldDeckResetTimer) { clearTimeout(oldDeckResetTimer); oldDeckResetTimer = null; }
    }

    function finishAudioFadeNow() {
        if (!fading) return;
        clearFade();
        clearOldDeckResetTimer();
        const oldIdx = activeDeck;
        const newIdx = 1 - activeDeck;
        resetAudioDeck(oldIdx);
        activeDeck = newIdx;
        const nxt = getAudio(activeDeck);
        if (nxt) {
            setDeckGain(activeDeck, masterVol / 100, true);
            applyRateToElement(nxt);
        }
        if (pendingPreload) {
            const p = pendingPreload;
            pendingPreload = null;
            if (p.reqId == null || Number(p.reqId) === currentReqId) {
                loadPreloadIntoInactiveDeck(p.sourced, p.reqId, p.trackId);
            }
        }
    }

    function loadPreloadIntoInactiveDeck(sourced, reqId, trackId) {
        if (reqId == null || Number(reqId) !== currentReqId) return;
        if (!sourced || !sourced.streamUrl) return;
        const tid = String(trackId || sourced.trackId || '');
        if (!tid) return;
        if (activeTrackId && tid === activeTrackId) return;
        if (fading) {
            pendingPreload = { sourced, reqId, trackId: tid };
            return;
        }
        // На iOS WKWebView загрузка второго <audio> (preload="auto") во время игры активного
        // заставляет WebKit перехватить единственную медиа-сессию и поставить текущий трек на паузу (~1с).
        // Поэтому на iOS храним preloadedNextSourced в памяти JS (а Rust-кэш + 64KB уже прогреты!),
        // не трогая второй <audio> до момента реального переключения!
        if (IS_IOS) {
            preloadedNextSourced = sourced;
            preloadedTrackId = tid;
            nextAudioReady = true;
            logDeckLine('[Preload] ready track=' + tid + ' dir=next (ios)');
            return;
        }
        clearOldDeckResetTimer();
        const othIdx = 1 - activeDeck;
        const oth = getAudio(othIdx);
        if (!oth) return;
        resetAudioDeck(othIdx, false);
        deckFallbacks[othIdx] = Array.isArray(sourced.fallbackUrls) ? sourced.fallbackUrls.slice() : [];
        setDeckGain(othIdx, 0, true);
        oth.preload = 'auto';
        oth.src = sourced.streamUrl;
        oth.load();
        applyRateToElement(oth);
        deckTrackIds[othIdx] = tid;
        preloadedNextSourced = sourced;
        preloadedTrackId = tid;
        nextAudioReady = true;
        logDeckLine('[Preload] ready track=' + tid + ' dir=next');
    }

    function notifyCrossfadeAdvance(swappedTid) {
        const adv = document.getElementById('sp-crossfade-advance');
        if (adv) {
            adv.value = String(currentReqId) + '|' + String(swappedTid || '');
            adv.dispatchEvent(new Event('input', { bubbles: true }));
        }
    }

    function startGaplessSwap() {
        if (fading || !nextAudioReady || !preloadedTrackId || suppressAutoAdvance || hasActiveLoopAB()) return false;
        const swappedTid = preloadedTrackId;
        if (IS_IOS) {
            if (!preloadedNextSourced || !preloadedNextSourced.streamUrl) return false;
            if (preloadedNextSourced.trackId && preloadedNextSourced.trackId !== swappedTid) return false;
            currentReqId++;
            postIosBridge({ type: 'beginBgTask', gen: currentReqId, trackId: swappedTid });
            const nextSrcObj = preloadedNextSourced;
            preloadedNextSourced = null;
            preloadedTrackId = '';
            nextAudioReady = false;
            clearOldDeckResetTimer();
            pendingPreload = null;
            const cur = getAudio(activeDeck);
            if (!cur) return false;
            deckState = 'loading';
            playingEventSeen = false;
            playAttemptCount = 0;
            playLoadRetries = 0;
            lastStep = 'gapless_ios';
            lastPlayErr = 'none';
            playNowStartedAtMs = Date.now();
            playStartCurSec = 0;
            lastProgressCur = 0;
            lastProgressAtMs = Date.now();
            silentHangRetries = 0;
            osInterrupted = false;
            stallReloadAttempts = 0;
            stallPausedKickDone = false;
            unexpectedPauseRetryCount = 0;
            fgReloadGen = -1;
            pendingSeekSec = null;
            clearLoadTimers();
            clearFgVerifyTimer();
            clearStallWatchdog();
            clearUnexpectedPauseRetries();
            switchEpoch++;
            activeTrackId = swappedTid;
            deckTrackIds[activeDeck] = swappedTid;
            deckFallbacks[activeDeck] = Array.isArray(nextSrcObj.fallbackUrls) ? nextSrcObj.fallbackUrls.slice() : [];
            stopIosKeepAlive(cur);
            // Для бесшовного gapless-перехода на iOS НЕ вызываем промежуточный cur.pause():
            // прямая замена cur.src + cur.load() с уже прогретыми 256 KB в 127.0.0.1 стартует мгновенно!
            try { cur.loop = false; } catch (_) {}
            ensureIosAudible(cur);
            cur.src = rewriteLocalProxyUrl(nextSrcObj.streamUrl, localProxyPort);
            try { cur.load(); } catch (_) {}
            applyRateToElement(cur);
            lastActiveLyricIdx = -1;
            listenAccumSec = 0;
            listenLastTime = 0;
            listenTrackEpoch++;
            preloadAskedEpoch = -1;
            userPaused = false;
            shouldBePlaying = true;
            armLoadDeadline(cur, currentReqId);
            startProgressWatchdog();
            ensurePlay(cur, currentReqId, 'gapless_ios');
            notifyCrossfadeAdvance(swappedTid);
            return true;
        }
        const oldIdx = activeDeck;
        const nxtIdx = 1 - activeDeck;
        const nxt = getAudio(nxtIdx);
        if (!nxt || !nxt.getAttribute('src') || deckTrackIds[nxtIdx] !== swappedTid) return false;

        currentReqId++;
        clearOldDeckResetTimer();
        clearLoadTimers();
        pendingPreload = null;
        preloadedNextSourced = null;
        preloadedTrackId = '';
        nextAudioReady = false;
        activeDeck = nxtIdx;
        activeTrackId = swappedTid;
        deckTrackIds[activeDeck] = swappedTid;
        deckState = 'loading';
        playingEventSeen = false;
        playAttemptCount = 0;
        playLoadRetries = 0;
        lastStep = 'gapless';
        lastPlayErr = 'none';
        playNowStartedAtMs = Date.now();
        playStartCurSec = 0;
        lastProgressCur = 0;
        lastProgressAtMs = Date.now();
        silentHangRetries = 0;
        initAudioGraphOnce();
        resumeAnalyser();
        applyRateToElement(nxt);
        setDeckGain(nxtIdx, masterVol / 100, true);
        setDeckGain(oldIdx, 0, true);
        armLoadDeadline(nxt, currentReqId);
        startProgressWatchdog();
        safePlay(nxt, currentReqId, 'gapless');
        oldDeckResetTimer = setTimeout(() => {
            oldDeckResetTimer = null;
            if (activeDeck !== oldIdx && !nextAudioReady) resetAudioDeck(oldIdx, false);
        }, 25);

        lastActiveLyricIdx = -1;
        listenAccumSec = 0;
        listenLastTime = 0;
        listenTrackEpoch++;
        preloadAskedEpoch = -1;
        notifyCrossfadeAdvance(swappedTid);
        return true;
    }

    function startAudioCrossfade() {
        if (fading || !nextAudioReady || !preloadedTrackId || suppressAutoAdvance || hasActiveLoopAB()) return;
        const curIdx = activeDeck;
        const nxtIdx = 1 - activeDeck;
        const cur = getAudio(curIdx);
        const nxt = getAudio(nxtIdx);
        const swappedTid = preloadedTrackId;
        if (!cur || !nxt || !nxt.getAttribute('src') || deckTrackIds[nxtIdx] !== swappedTid) return;

        currentReqId++;
        fading = true;
        nextAudioReady = false;
        preloadedTrackId = '';
        preloadedNextSourced = null;
        activeTrackId = swappedTid;
        deckState = 'loading';
        playingEventSeen = false;
        playAttemptCount = 0;
        playLoadRetries = 0;
        lastStep = 'crossfade';
        lastPlayErr = 'none';
        playNowStartedAtMs = Date.now();
        playStartCurSec = 0;
        lastProgressCur = 0;
        lastProgressAtMs = Date.now();
        silentHangRetries = 0;
        initAudioGraphOnce();
        resumeAnalyser();
        applyRateToElement(nxt);
        setDeckGain(nxtIdx, 0, true);
        armLoadDeadline(nxt, currentReqId);
        safePlay(nxt, currentReqId, 'crossfade');

        const steps = Math.max(10, Math.round(crossfadeSec * 25));
        let step = 0;
        lastActiveLyricIdx = -1;
        listenAccumSec = 0;
        listenLastTime = 0;
        listenTrackEpoch++;
        preloadAskedEpoch = -1;
        notifyCrossfadeAdvance(swappedTid);

        fadeTimer = setInterval(() => {
            step++;
            const t = Math.min(1, step / steps);
            const vMax = Math.max(0, Math.min(1, masterVol / 100));
            setDeckGain(curIdx, Math.cos(t * Math.PI * 0.5) * vMax, false);
            setDeckGain(nxtIdx, Math.sin(t * Math.PI * 0.5) * vMax, false);
            if (step >= steps) {
                finishAudioFadeNow();
            }
        }, 40);
    }

    function checkAutoTransition() {
        if (deckState !== 'playing') return;
        const el = getAudio(activeDeck);
        if (!el || el.paused || !el.getAttribute('src')) return;
        const dur = el.duration;
        const cur = el.currentTime || 0;
        if (!isFinite(dur) || dur <= 0) return;
        const rem = dur - cur;

        // За 18–20 сек до конца трека заранее резолвим URL следующего трека в памяти (nextPrepared)
        if (!nextAudioReady && !fading && !suppressAutoAdvance && preloadAskedEpoch !== listenTrackEpoch && rem <= 20 && rem > 1.0) {
            preloadAskedEpoch = listenTrackEpoch;
            const preBtn = document.getElementById('sp-preload-next-trigger');
            if (preBtn) preBtn.click();
        }

        if (fading || !nextAudioReady || suppressAutoAdvance || hasActiveLoopAB()) return;

        if (crossfadeSec > 0 && !IS_IOS) {
            if (rem <= crossfadeSec && rem > 0.25) {
                startAudioCrossfade();
            } else if (rem <= 0.25 && rem >= 0.0) {
                startGaplessSwap();
            }
        } else if (gaplessEnabled || IS_IOS) {
            // Бесшовный Gapless: на iOS Single-Deck подменяем src за ~0.08с до конца трека (из прогретого 256 KB RAM-кэша),
            // на Desktop/Android вторая дека уже готова — старт за ~0.16с.
            const leadSec = IS_IOS ? 0.08 : 0.16;
            if (rem <= leadSec && rem >= 0.0) {
                startGaplessSwap();
            }
        }
    }

    function startTransitionMonitor() {
        if (!transitionTimer) {
            transitionTimer = setInterval(checkAutoTransition, 80);
        }
    }

    function resumeIfUnexpectedlyPaused(source) {
        if (userPaused || !shouldBePlaying) {
            clearFgVerifyTimer();
            if (lastPlaying) {
                triggerState(false);
                syncMediaSessionPlaybackState(false);
                pushNativeMediaSync(false, false);
            }
            return;
        }
        if (osInterrupted || deckState === 'loading' || deckState === 'idle') return;
        const now = Date.now();
        // Дебаунс 400мс склеивает visibilitychange + pageshow + didBecomeActive в один лёгкий проход
        if (now < resumeCoalesceUntilMs) return;
        resumeCoalesceUntilMs = now + 400;
        clearFgVerifyTimer();

        const expectedGen = currentReqId;
        const expectedSwitch = switchEpoch;
        const cur = getAudio(activeDeck);
        const src = cur ? (cur.getAttribute('src') || '') : '';
        if (!cur || !src || src.startsWith('data:audio/wav') || cur.ended) {
            if (lastPlaying) {
                triggerState(false);
            }
            return;
        }
        if (activeTrackId && deckTrackIds[activeDeck] && deckTrackIds[activeDeck] !== activeTrackId) return;

        const snapTime = Number(cur.currentTime) || 0;
        // КРИТИЧНО (фикс двойного фриза на iOS при возврате в foreground):
        // если музыка уже реально играет (!paused && readyState >= 3), НЕ трогаем AVAudioSession,
        // НЕ переписываем mediaSession/MPNowPlayingInfoCenter и НЕ вызываем play()/load()!
        // Делаем лишь пассивную проверку через 1.1с и вмешиваемся ТОЛЬКО если d0 реально на паузе или время стоит >1с.
        if (cur.paused) {
            logDeckLine('[Deck] fg resume (' + source + ', paused=true, rs=' + cur.readyState + ', t=' + snapTime.toFixed(2) + 's)');
            if (IS_IOS) {
                postIosBridge({ type: 'activateSession' });
            }
            ensureIosAudible(cur);
            if (cur.readyState < 2) {
                fgReloadGen = expectedGen;
                reloadDeckAtCurrentTime(cur, expectedGen, 'fg_paused_rs' + cur.readyState);
            } else {
                deckState = 'loading';
                ensurePlay(cur, expectedGen, 'fg_resume');
            }
        } else if (cur.readyState >= 3 && deckState === 'playing') {
            fgVerifyTimer = setTimeout(() => {
                fgVerifyTimer = null;
                if (userPaused || !shouldBePlaying || deckState !== 'playing' || osInterrupted || expectedGen !== currentReqId || expectedSwitch !== switchEpoch) return;
                const d = getAudio(activeDeck);
                const dSrc = d ? (d.getAttribute('src') || '') : '';
                if (!d || !dSrc || dSrc.startsWith('data:audio/wav') || d.ended) return;
                const nowT = Number(d.currentTime) || 0;
                // Время реально идёт вперёд -> полный no-op, ноль вмешательств и ноль фризов!
                if (!d.paused && nowT > snapTime + 0.05) {
                    return;
                }
                logDeckLine('[Deck] fg 1s verify stuck (' + source + ', paused=' + d.paused + ', rs=' + d.readyState + ', t=' + snapTime.toFixed(2) + '->' + nowT.toFixed(2) + 's)');
                if (IS_IOS) {
                    postIosBridge({ type: 'activateSession' });
                }
                if (fgReloadGen !== expectedGen) {
                    fgReloadGen = expectedGen;
                    reloadDeckAtCurrentTime(d, expectedGen, 'fg_stuck_1s');
                } else {
                    deckState = 'paused';
                    syncMediaSessionPlaybackState(false);
                    syncMediaSessionPosition(true, false);
                    pushNativeMediaSync(false, false, false, true);
                    triggerState(false);
                }
            }, 1100);
            return;
        }

        // Проверка через 1.1с для кейса восстановления после паузы / низкого readyState (< 3)
        fgVerifyTimer = setTimeout(() => {
            fgVerifyTimer = null;
            if (userPaused || !shouldBePlaying || deckState === 'loading' || osInterrupted || expectedGen !== currentReqId || expectedSwitch !== switchEpoch) return;
            const d = getAudio(activeDeck);
            const dSrc = d ? (d.getAttribute('src') || '') : '';
            if (!d || !dSrc || dSrc.startsWith('data:audio/wav') || d.ended) {
                if (lastPlaying) triggerState(false);
                return;
            }
            const nowT = Number(d.currentTime) || 0;
            const moved = nowT > snapTime + 0.08;
            if (!d.paused && moved) {
                if (deckState !== 'playing') {
                    confirmRealPlaybackStarted(d, expectedGen);
                }
                return;
            }
            logDeckLine('[Deck] fg 1s verify stuck (' + source + ', paused=' + d.paused + ', rs=' + d.readyState + ', t=' + snapTime.toFixed(2) + '->' + nowT.toFixed(2) + 's)');
            if (fgReloadGen !== expectedGen) {
                fgReloadGen = expectedGen;
                if (IS_IOS) {
                    postIosBridge({ type: 'activateSession' });
                }
                reloadDeckAtCurrentTime(d, expectedGen, 'fg_stuck_1s');
                const checkT = nowT;
                fgVerifyTimer = setTimeout(() => {
                    fgVerifyTimer = null;
                    if (userPaused || deckState === 'loading' || expectedGen !== currentReqId) return;
                    const d2 = getAudio(activeDeck);
                    if (!d2) return;
                    const t2 = Number(d2.currentTime) || 0;
                    if (d2.paused || (t2 <= checkT + 0.05 && d2.readyState < 3)) {
                        logDeckLine('[Deck] fg honesty sync -> paused (paused=' + d2.paused + ', rs=' + d2.readyState + ')');
                        deckState = 'paused';
                        syncMediaSessionPlaybackState(false);
                        syncMediaSessionPosition(true, false);
                        pushNativeMediaSync(false, false, false, true);
                        triggerState(false);
                    }
                }, 2200);
            } else {
                deckState = 'paused';
                syncMediaSessionPlaybackState(false);
                syncMediaSessionPosition(true, false);
                pushNativeMediaSync(false, false, false, true);
                triggerState(false);
            }
        }, 1100);
    }

    function ensureAudioListeners() {
        if (audioBound) return;
        if (IS_IOS) {
            audioBound = true;
            try {
                let vp = document.querySelector('meta[name="viewport"]');
                if (!vp) {
                    vp = document.createElement('meta');
                    vp.name = 'viewport';
                    document.head.appendChild(vp);
                }
                vp.content = 'width=device-width, initial-scale=1.0, maximum-scale=1.0, user-scalable=no, viewport-fit=cover';
            } catch (_) {}
            bindMobileMiniPlayerSwipeOnce();
            bindMobileNowPlayingSwipeDownOnce();
            bindUiPolishOnce();
            return;
        }
        ensureDeckElements();
        const a0 = getAudio(0);
        const a1 = getAudio(1);
        if (!a0 || !a1) return;
        audioBound = true;

        try {
            let vp = document.querySelector('meta[name="viewport"]');
            if (!vp) {
                vp = document.createElement('meta');
                vp.name = 'viewport';
                document.head.appendChild(vp);
            }
            vp.content = 'width=device-width, initial-scale=1.0, maximum-scale=1.0, user-scalable=no, viewport-fit=cover';
        } catch (_) {}

        const onFirstGesture = () => {
            unlockDecks();
            if (!IS_IOS || deckUnlocked[activeDeck]) {
                document.removeEventListener('touchstart', onFirstGesture, true);
                document.removeEventListener('click', onFirstGesture, true);
            }
        };
        document.addEventListener('touchstart', onFirstGesture, { capture: true, passive: true });
        document.addEventListener('click', onFirstGesture, { capture: true, passive: true });

        // Синхронный unlockDecks(false) на первом жесте (touchstart или click, с debounce 400ms,
        // без повторного вызова на click после touchstart и без перезаписи активного трека!) +
        // prepareSwitch() строго на click (фаза capture, ДО IPC в Rust и ДО async-резолвера).
        const handlePlayGesture = (e, isClick) => {
            const t = e.target;
            if (!t || !t.closest) return;
            const playHost = t.closest('[data-sp-play-track="1"]');
            if (!playHost) return;
            const nestedCtrl = t.closest('button, a, input, .artist-link, .track-album, .dl-btn, .row-action-btn, .icon-btn');
            if (nestedCtrl && nestedCtrl !== playHost && playHost.contains(nestedCtrl)) return;
            unlockDecks(false);
            if (isClick) {
                window.__spDeck?.prepareSwitch?.();
            }
        };
        document.addEventListener('touchstart', (e) => handlePlayGesture(e, false), { capture: true, passive: true });
        document.addEventListener('click', (e) => handlePlayGesture(e, true), true);

        // Восстановление Dioxus /__edits и воспроизведения при возврате из фона на iOS WKWebView
        document.addEventListener('visibilitychange', () => {
            if (document.visibilityState === 'visible') {
                if (window.__spKickDioxusEdits) window.__spKickDioxusEdits(false);
                if (pendingUiStateSync !== null) {
                    const st = pendingUiStateSync;
                    pendingUiStateSync = null;
                    triggerState(st);
                }
                resumeIfUnexpectedlyPaused('visibilitychange');
            }
        });
        window.addEventListener('pageshow', () => {
            if (document.visibilityState === 'visible') {
                if (window.__spKickDioxusEdits) window.__spKickDioxusEdits(false);
                resumeIfUnexpectedlyPaused('pageshow');
            }
        });
        if (!IS_IOS) {
            window.addEventListener('focus', () => {
                if (document.visibilityState === 'visible') {
                    resumeIfUnexpectedlyPaused('focus');
                }
            });
        }

        // Защита iOS от случайной паузы <audio> при переходе на вкладку «Поиск» или открытии экранной клавиатуры
        document.addEventListener('focusin', (e) => {
            const t = e.target;
            if (t && /^(INPUT|TEXTAREA|SELECT)$/.test(String(t.tagName || '').toUpperCase())) {
                lastInputFocusMs = Date.now();
            }
        }, true);
        const markNavTap = (e) => {
            const t = e.target;
            if (t && t.closest && (t.closest('.mobile-nav') || t.closest('.top-search-wrap') || t.closest('.home-circle'))) {
                lastNavInteractionMs = Date.now();
            }
        };
        document.addEventListener('touchstart', markNavTap, { capture: true, passive: true });
        document.addEventListener('mousedown', markNavTap, { capture: true, passive: true });

        bindMediaSessionHandlersOnce();
        bindMobileMiniPlayerSwipeOnce();
        bindMobileNowPlayingSwipeDownOnce();
        bindUiPolishOnce();

        (IS_IOS ? [0] : [0, 1]).forEach((idx) => {
            const el = getAudio(idx);
            if (!el) return;
            el.playsInline = true;
            el.setAttribute('playsinline', '');
            el.setAttribute('webkit-playsinline', 'true');
            if (IS_IOS) {
                try { el.removeAttribute('crossorigin'); } catch (_) {}
            }
            el.addEventListener('loadedmetadata', () => {
                if (el !== getAudio(activeDeck)) return;
                const src = el.getAttribute('src') || '';
                if (!src || src.startsWith('data:audio/wav')) return;
                if (perfFirstByteMs === null && perfStartMs > 0) {
                    perfFirstByteMs = Math.max(0, Math.round(performance.now() - perfStartMs));
                }
                if (pendingSeekSec != null && isFinite(pendingSeekSec) && isFinite(el.duration) && el.duration > 0) {
                    const target = Math.min(Math.max(0, el.duration - 0.1), Math.max(0, pendingSeekSec));
                    pendingSeekSec = null;
                    try { el.currentTime = target; } catch (_) {}
                }
                if (isFinite(el.duration) && el.duration > 0) {
                    updateProgressUi(el.currentTime || 0, el.duration);
                }
                // Не отправляем playbackRate = 1.0 в MPNowPlayingInfoCenter пока трек не подтвердил playing + движение currentTime
                applyMediaSessionHandlers();
                if (!el.paused && deckState === 'playing') {
                    syncMediaSessionPosition(true);
                    pushNativeMediaSync(true);
                } else if (deckState === 'loading' && !playCallPending && !playRetryTimer && !playRetryCleanup && shouldBePlaying && !userPaused && !osInterrupted && !el.ended && el.readyState >= 2) {
                    if (!activeTrackId || !deckTrackIds[activeDeck] || deckTrackIds[activeDeck] === activeTrackId) {
                        ensurePlay(el, currentReqId, 'loadedmetadata');
                    }
                }
            });
            el.addEventListener('durationchange', () => {
                if (el !== getAudio(activeDeck)) return;
                const src = el.getAttribute('src') || '';
                if (!src || src.startsWith('data:audio/wav')) return;
                if (!isFinite(el.duration) || el.duration <= 0) return;
                updateProgressUi(el.currentTime || 0, el.duration);
                if (deckState === 'loading' && !playCallPending && !playRetryTimer && !playRetryCleanup && shouldBePlaying && !userPaused && !osInterrupted && el.paused && !el.ended && el.readyState >= 2) {
                    if (!activeTrackId || !deckTrackIds[activeDeck] || deckTrackIds[activeDeck] === activeTrackId) {
                        logDeckLine('[Deck] durationchange while paused (userPaused=false), forcing play()');
                        ensurePlay(el, currentReqId, 'durationchange');
                    }
                }
            });
            el.addEventListener('loadeddata', () => {
                if (el !== getAudio(activeDeck)) return;
                const src = el.getAttribute('src') || '';
                if (!src || src.startsWith('data:audio/wav')) return;
                if (perfFirstByteMs === null && perfStartMs > 0) {
                    perfFirstByteMs = Math.max(0, Math.round(performance.now() - perfStartMs));
                }
                if (deckState === 'loading' && !playCallPending && !playRetryTimer && !playRetryCleanup && shouldBePlaying && !userPaused && !osInterrupted && el.paused && !el.ended) {
                    if (!activeTrackId || !deckTrackIds[activeDeck] || deckTrackIds[activeDeck] === activeTrackId) {
                        ensurePlay(el, currentReqId, 'loadeddata');
                    }
                }
            });
            el.addEventListener('canplay', () => {
                if (el !== getAudio(activeDeck)) return;
                const src = el.getAttribute('src') || '';
                if (!src || src.startsWith('data:audio/wav')) return;
                if (shouldBePlaying && !userPaused && !osInterrupted && (deckState === 'loading' || deckState === 'playing')) {
                    if (!el.paused && !el.ended) {
                        if (el.readyState >= 3 && (stallStartCur === null || (el.currentTime || 0) > stallStartCur + 0.05)) {
                            clearStallWatchdog();
                        }
                        markTrackStarted(el, currentReqId);
                    } else if (deckState === 'loading' && !playCallPending && !playRetryTimer && !playRetryCleanup && el.paused && !el.ended) {
                        logDeckLine('[Deck] canplay while paused (userPaused=false), forcing play()');
                        ensurePlay(el, currentReqId, 'canplay');
                    }
                }
            });
            el.addEventListener('stalled', () => {
                if (deckState !== 'playing') return;
                if (el !== getAudio(activeDeck)) return;
                if (!shouldBePlaying || userPaused || osInterrupted) return;
                const src = el.getAttribute('src') || '';
                if (!src || src.startsWith('data:audio/wav')) return;
                logDeckLine('[Deck] event=stalled (time=' + (Number(el.currentTime) || 0).toFixed(2) + 's, rs=' + el.readyState + ', paused=' + el.paused + ')');
                if (!stallTimer) {
                    armStallWatchdog(el, currentReqId, true);
                }
            });
            el.addEventListener('waiting', () => {
                if (deckState !== 'playing') return;
                if (el !== getAudio(activeDeck)) return;
                if (!shouldBePlaying || userPaused || osInterrupted) return;
                const src = el.getAttribute('src') || '';
                if (!src || src.startsWith('data:audio/wav')) return;
                logDeckLine('[Deck] event=waiting (time=' + (Number(el.currentTime) || 0).toFixed(2) + 's, rs=' + el.readyState + ', paused=' + el.paused + ')');
                if (!stallTimer) {
                    armStallWatchdog(el, currentReqId, true);
                }
            });
            el.addEventListener('abort', () => {
                if (el !== getAudio(activeDeck)) return;
                if (!shouldBePlaying) {
                    clearStallWatchdog();
                }
            });
            el.addEventListener('seeked', () => {
                if (el !== getAudio(activeDeck)) return;
                const src = el.getAttribute('src') || '';
                if (!src || src.startsWith('data:audio/wav')) return;
                syncMediaSessionPosition(true);
                pushNativeMediaSync(true);
            });
            el.addEventListener('play', () => {
                if (el !== getAudio(activeDeck)) {
                    if (!fading) {
                        try { el.pause(); } catch (_) {}
                    }
                    return;
                }
                const src = el.getAttribute('src') || '';
                if (src.startsWith('data:audio/wav')) return;
                ensureIosAudible(el);
                userPaused = false;
                shouldBePlaying = true;
                lastPauseCaller = 'external/os';
                lastPauseStack = '';
                applyMediaSessionHandlers();
                applyMediaSessionMetadata();
                if (deckState === 'playing') {
                    syncMediaSessionPlaybackState(true);
                    syncMediaSessionPosition(true, true);
                    pushNativeMediaSync(true, true, false, false);
                }
            });
            el.addEventListener('playing', () => {
                if (el !== getAudio(activeDeck)) {
                    if (!fading) {
                        try { el.pause(); } catch (_) {}
                    }
                    return;
                }
                const src = el.getAttribute('src') || '';
                if (src.startsWith('data:audio/wav')) return;
                ensureIosAudible(el);
                userPaused = false;
                shouldBePlaying = true;
                osInterrupted = false;
                playingEventSeen = true;
                playCallPending = false;
                stallPausedKickDone = false;
                unexpectedPauseRetryCount = 0;
                clearUnexpectedPauseRetries();
                suppressPauseUntilMs = 0;
                autoResumeTimestamps = [];
                lastPauseCaller = 'external/os';
                lastPauseStack = '';
                deckUnlocked[idx] = true;
                applyMediaSessionHandlers();
                applyMediaSessionMetadata();
                resumeAnalyser();
                applyRateToElement(el);
                if (!fading) {
                    setDeckGain(idx, masterVol / 100, true);
                }
                startTransitionMonitor();
                lastProgressCur = Number(el.currentTime) || 0;
                lastProgressAtMs = Date.now();
                startProgressWatchdog();

                const expectedGen = currentReqId;
                const expectedTid = activeTrackId;
                const curAtPlaying = Number(el.currentTime) || 0;
                if (curAtPlaying > playStartCurSec + 0.02) {
                    confirmRealPlaybackStarted(el, expectedGen);
                } else {
                    clearConfirmPoll();
                    let ticks = 0;
                    confirmPollTimer = setInterval(() => {
                        ticks++;
                        if (expectedGen !== currentReqId || expectedTid !== activeTrackId || el !== getAudio(activeDeck) || el.paused || el.ended || ticks > 70) {
                            clearConfirmPoll();
                            return;
                        }
                        const nowCur = Number(el.currentTime) || 0;
                        if (nowCur > playStartCurSec + 0.02) {
                            clearConfirmPoll();
                            confirmRealPlaybackStarted(el, expectedGen);
                        }
                    }, 60);
                }

                // На foreground (и Desktop) страхуем предзагрузку через 2с ТОЛЬКО если ни next, ни prev ещё не готовы
                // (не затирая уже готовый кэш на первом/последнем треке!); на iOS в фоне 2с таймер держит сам Rust Tokio.
                if (postPlayPreloadTimer) { clearTimeout(postPlayPreloadTimer); postPlayPreloadTimer = null; }
                const expectedPreloadEpoch = listenTrackEpoch;
                const expectedPreloadGen = currentReqId;
                if (!(IS_IOS && document.hidden)) {
                    postPlayPreloadTimer = setTimeout(() => {
                        postPlayPreloadTimer = null;
                        if (expectedPreloadEpoch !== listenTrackEpoch || expectedPreloadGen !== currentReqId) return;
                        if (deckState !== 'playing' || fading || (IS_IOS && document.hidden)) return;
                        if (!nextAudioReady && !prevAudioReady && preloadTriggeredForGen !== currentReqId) {
                            preloadTriggeredForGen = currentReqId;
                            preloadAskedEpoch = listenTrackEpoch;
                            const preBtn = document.getElementById('sp-preload-next-trigger');
                            if (preBtn) preBtn.click();
                        }
                    }, 2000);
                }
                if (!perfReported && perfStartMs > 0) {
                    perfReported = true;
                    const playingMs = Math.max(0, Math.round(performance.now() - perfStartMs));
                    const fbMs = perfFirstByteMs != null ? perfFirstByteMs : playingMs;
                    logDeckLine('[Perf] resolve: ' + perfResolveMs + 'ms | first_byte: ' + fbMs + 'ms | playing: ' + playingMs + 'ms');
                }
            });
            el.addEventListener('pause', () => {
                if (deckState === 'loading' || deckState === 'idle') return;
                if (el !== getAudio(activeDeck)) return;
                if (!el.paused) return;
                const src = el.getAttribute('src') || '';
                if (!src || src.startsWith('data:audio/wav')) return;
                const nearEnd = isFinite(el.duration) && el.duration > 0 && (el.duration - (el.currentTime || 0)) < 1.5;
                if (el.ended || nearEnd || fading) return;

                const curT = isFinite(el.currentTime) ? el.currentTime.toFixed(2) : '0.00';
                const callerSnapshot = lastPauseCaller;
                const isInternalSwitchPause = suppressPauseNotify
                    || Date.now() < suppressPauseUntilMs
                    || callerSnapshot === 'stopAll'
                    || callerSnapshot === 'playNow_replace'
                    || callerSnapshot === 'prepareSwitch'
                    || callerSnapshot === 'prepareForNewTrack'
                    || callerSnapshot === 'stall_reload'
                    || callerSnapshot === 'unlock_silent'
                    || callerSnapshot.startsWith('resetAudioDeck_');
                logDeckLine(
                    '[Deck] pause event (state=' + deckState + ', userPaused=' + userPaused + ', osInt=' + osInterrupted + ', tab=' + currentTab + ', active=' + activeDeck + ', gen=' + currentReqId + ', time=' + curT + 's, shouldPlay=' + shouldBePlaying + ', reason=' + callerSnapshot + ', internal=' + isInternalSwitchPause + ')'
                );
                lastPauseCaller = 'external/os';
                lastPauseStack = '';
                if (isInternalSwitchPause) return;

                // ЕДИНЫЙ ИСТОЧНИК ПРАВДЫ: если пользователь НЕ нажимал Pause (userPaused === false),
                // системный onpause НИКОГДА не выставляет userPaused=true и не сбрасывает UI в паузу!
                if (!userPaused) {
                    if (!shouldBePlaying || osInterrupted) return;
                    if (!iosSpuriousPauseGuardActive && unexpectedPauseRetryCount < 8) {
                        iosSpuriousPauseGuardActive = true;
                        unexpectedPauseRetryCount++;
                        const expectedGen = currentReqId;
                        const expectedSwitch = switchEpoch;
                        const attemptNum = unexpectedPauseRetryCount;
                        logDeckLine('[Deck] auto-recovering unexpected pause (attempt=' + attemptNum + ', userPaused=false, rs=' + el.readyState + ', time=' + curT + 's, tab=' + currentTab + ', gen=' + expectedGen + ')');
                        [100, 350, 900, 2000].forEach((delayMs, stepIdx) => {
                            const tId = setTimeout(() => {
                                unexpectedPauseTimers = unexpectedPauseTimers.filter(id => id !== tId);
                                if (delayMs === 350) {
                                    iosSpuriousPauseGuardActive = false;
                                }
                                if (userPaused || osInterrupted || deckState === 'loading' || deckState === 'idle' || !shouldBePlaying || expectedGen !== currentReqId || expectedSwitch !== switchEpoch || el !== getAudio(activeDeck)) return;
                                if (el.paused && !el.ended && !playCallPending) {
                                    ensurePlay(el, expectedGen, 'recover_pause_' + attemptNum);
                                    if (stepIdx === 3 && !stallTimer) {
                                        armStallWatchdog(el, expectedGen, true);
                                    }
                                }
                            }, delayMs);
                            unexpectedPauseTimers.push(tId);
                        });
                    }
                    return;
                }

                deckState = 'paused';
                playingEventSeen = false;
                clearConfirmPoll();
                stopTransitionMonitor();
                syncMediaSessionPlaybackState(false);
                syncMediaSessionPosition(true, false);
                pushNativeMediaSync(false, false, false, true);
                triggerState(false, false, true);
            });
            el.addEventListener('timeupdate', () => {
                if (el !== getAudio(activeDeck)) return;
                if (deckState === 'idle') return;
                const dur = el.duration;
                const cur = el.currentTime || 0;
                const src = el.getAttribute('src') || '';
                const hasRealSrc = !!(src && !src.startsWith('data:audio/wav'));
                const realPlaying = !!(hasRealSrc && !el.paused && !el.ended);
                if (realPlaying) {
                    ensureIosAudible(el);
                    if (Math.abs(cur - lastProgressCur) > 0.02) {
                        lastProgressCur = cur;
                        lastProgressAtMs = Date.now();
                        silentHangRetries = 0;
                    }
                    if (stallTimer && stallStartCur !== null && cur > stallStartCur + 0.15) {
                        clearStallWatchdog();
                        stallReloadAttempts = 0;
                        stallPausedKickDone = false;
                    } else if (!stallTimer && cur > 0.5 && cur - listenLastTime > 0.05) {
                        stallReloadAttempts = 0;
                        stallPausedKickDone = false;
                    }
                    if (deckState !== 'playing' && (playingEventSeen || el.readyState >= 3) && (cur > playStartCurSec + 0.02 || (cur > 0.02 && cur > listenLastTime))) {
                        confirmRealPlaybackStarted(el, currentReqId);
                    }
                    const delta = cur - listenLastTime;
                    if (delta > 0 && delta < 2.2) {
                        listenAccumSec += delta;
                        if (listenAccumSec >= 30 && reportedListenEpoch !== listenTrackEpoch) {
                            reportedListenEpoch = listenTrackEpoch;
                            triggerListen30s(listenAccumSec);
                        }
                    }
                    // Раз в ~1.2с сверяем реальное подтверждённое состояние с Dioxus UI и mediaSession/MPNowPlayingInfoCenter
                    const nowMs = Date.now();
                    if (deckState === 'playing' && nowMs - lastStateReconcileMs >= 1200) {
                        lastStateReconcileMs = nowMs;
                        const msDesynced = ('mediaSession' in navigator) && navigator.mediaSession.playbackState !== 'playing';
                        if (!lastPlaying || msDesynced) {
                            applyMediaSessionHandlers();
                            applyMediaSessionMetadata();
                            syncMediaSessionPlaybackState(true);
                            syncMediaSessionPosition(true, true);
                            pushNativeMediaSync(true, true, false, false);
                            triggerState(true);
                        } else {
                            pushNativeMediaSync(false, true, false, false);
                        }
                    }
                }
                if (hasRealSrc) {
                    listenLastTime = cur;
                    checkLoopAB();
                    if (isFinite(dur) && dur > 0) {
                        updateProgressUi(cur, dur);
                        if (deckState === 'playing') {
                            syncMediaSessionPosition(false);
                            pushNativeMediaSync(false);
                        }
                        checkAutoTransition();
                    }
                }
            });
            el.addEventListener('ended', () => {
                if (el !== getAudio(activeDeck)) return;
                if (deckState === 'idle') return;
                const src = el.getAttribute('src') || '';
                if (!src || src.startsWith('data:audio/wav')) return;
                if (hasActiveLoopAB()) {
                    try { el.currentTime = loopA; } catch (_) {}
                    ensurePlay(el, currentReqId, 'loop_ab');
                    return;
                }
                if (fading) {
                    finishAudioFadeNow();
                    return;
                }
                if (IS_IOS && !suppressAutoAdvance) {
                    postIosBridge({ type: 'beginBgTask', gen: currentReqId, trackId: activeTrackId });
                }
                if (!suppressAutoAdvance && nextAudioReady) {
                    if (startGaplessSwap()) return;
                }
                deckState = 'loading';
                playingEventSeen = false;
                clearLoadTimers();
                stopTransitionMonitor();
                lastActiveLyricIdx = -1;
                if (IS_IOS && !suppressAutoAdvance) {
                    startIosKeepAlive(el, 'ended_miss');
                    pushNativeMediaSync(true, false, false, false);
                }
                const btn = document.getElementById('sp-ended-trigger');
                if (btn) btn.click();
            });
            el.addEventListener('error', () => {
                if (el !== getAudio(activeDeck)) {
                    const nextFb = (deckFallbacks[idx] || []).shift();
                    if (nextFb) {
                        el.src = nextFb;
                        el.load();
                        applyRateToElement(el);
                    } else {
                        nextAudioReady = false;
                        resetAudioDeck(idx);
                    }
                    return;
                }
                if (!el.getAttribute('src')) return;
                clearStallWatchdog();
                const nextFallback = (deckFallbacks[idx] || []).shift();
                if (nextFallback) {
                    deckState = 'loading';
                    playingEventSeen = false;
                    playAttemptCount = 0;
                    playLoadRetries = 0;
                    lastStep = 'error_fallback';
                    lastPlayErr = 'none';
                    playNowStartedAtMs = Date.now();
                    lastProgressAtMs = Date.now();
                    clearLoadTimers();
                    switchEpoch++;
                    if (IS_IOS) stopIosKeepAlive(el);
                    suppressPauseNotify = true;
                    suppressPauseUntilMs = Date.now() + 250;
                    notePauseReason('playNow_replace');
                    try { if (!el.paused) el.pause(); } catch (_) {}
                    finally { suppressPauseNotify = false; }
                    ensureIosAudible(el);
                    el.src = rewriteLocalProxyUrl(nextFallback, localProxyPort);
                    try { el.load(); } catch (_) {}
                    applyRateToElement(el);
                    armLoadDeadline(el, currentReqId);
                    startProgressWatchdog();
                    safePlay(el, currentReqId, 'error_fallback');
                } else {
                    playingEventSeen = false;
                    clearLoadTimers();
                    const errCode = el.error ? el.error.code : 0;
                    const errNames = { 1: 'MEDIA_ERR_ABORTED', 2: 'MEDIA_ERR_NETWORK', 3: 'MEDIA_ERR_DECODE', 4: 'MEDIA_ERR_SRC_NOT_SUPPORTED' };
                    const errLabel = errNames[errCode] || ('MEDIA_ERR_' + errCode);
                    lastPlayErr = errLabel;
                    const badSrc = String(el.currentSrc || el.getAttribute('src') || '');
                    if (badSrc.startsWith('data:audio/wav')) return;
                    const resumeSec = Math.max(
                        (pendingSeekSec != null && isFinite(pendingSeekSec)) ? pendingSeekSec : 0,
                        (isFinite(el.currentTime) && el.currentTime > 1) ? el.currentTime : (lastCurSec > 1 ? lastCurSec : 0)
                    );
                    if (errCode === 2 || errCode === 4) {
                        deckState = 'loading';
                        if (IS_IOS && shouldBePlaying && !userPaused) {
                            postIosBridge({ type: 'beginBgTask', gen: currentReqId, trackId: activeTrackId });
                            startIosKeepAlive(el, 'err_' + errCode);
                        } else {
                            resetAudioDeck(idx, IS_IOS);
                        }
                        triggerAudioRetry(errCode, currentReqId, resumeSec);
                    } else {
                        deckState = 'paused';
                        resetAudioDeck(idx, IS_IOS);
                        triggerError(errLabel + ' (код ' + errCode + '): ' + formatDeckDiag(el, 'media_error'));
                    }
                }
            });
        });
    }
    ensureAudioListeners();

    return {
        get gen() {
            return currentReqId;
        },
        get userPaused() {
            return userPaused;
        },
        unlock(forceRefresh) {
            ensureAudioListeners();
            unlockDecks(!!forceRefresh);
        },
        prepareSwitch(fromLockScreen) {
            if (IS_IOS) return;
            ensureAudioListeners();
            userPaused = false;
            shouldBePlaying = true;
            osInterrupted = false;
            deckState = 'loading';
            playingEventSeen = false;
            lastStep = 'prepareSwitch';
            lastPlayErr = 'none';
            playNowStartedAtMs = Date.now();
            clearLoadTimers();
            switchEpoch++;
            resumeAnalyser();
            const cur = getAudio(activeDeck);
            if (!cur) return;
            const curSrc = cur.getAttribute('src') || '';
            try {
                if (!cur.paused && curSrc && !curSrc.startsWith('data:audio/wav')) {
                    suppressPauseNotify = true;
                    suppressPauseUntilMs = Date.now() + 600;
                    notePauseReason('prepareSwitch');
                    cur.pause();
                    suppressPauseNotify = false;
                }
                if (IS_IOS && document.hidden) {
                    startIosKeepAlive(cur, typeof fromLockScreen === 'string' ? ('lock_' + fromLockScreen) : (fromLockScreen ? 'lock_skip' : 'prepareSwitch'));
                }
            } catch (_) {
                suppressPauseNotify = false;
            }
        },
        prepareForNewTrack() {
            this.prepareSwitch();
        },
        clearPreload() {
            preloadedTrackId = '';
            preloadedNextSourced = null;
            nextAudioReady = false;
            preloadedPrevTrackId = '';
            preloadedPrevSourced = null;
            prevAudioReady = false;
            pendingPreload = null;
            // На iOS вторая дека не используется — НИКОГДА не вызываем resetAudioDeck(1) / load()!
            if (!IS_IOS && !fading) {
                resetAudioDeck(1 - activeDeck, false);
            }
        },
        preloadPrev(sourced, reqId, trackId) {
            if (reqId != null && Number(reqId) !== currentReqId) return;
            if (!sourced || !sourced.streamUrl) return;
            const tid = String(trackId || sourced.trackId || '');
            if (!tid || (activeTrackId && tid === activeTrackId)) return;
            preloadedPrevSourced = sourced;
            preloadedPrevTrackId = tid;
            prevAudioReady = true;
            logDeckLine('[Preload] ready track=' + tid + ' dir=prev');
        },
        stopAll(reqId, expectedTrackId) {
            if (IS_IOS) {
                resetProgressUi();
                return;
            }
            ensureAudioListeners();
            const id = reqId != null ? Number(reqId) : (currentReqId + 1);
            if (reqId != null && id < currentReqId) return;
            const nextTid = String(expectedTrackId || '');
            // Сначала глушим предыдущий трек ДО обновления currentReqId, чтобы ни одно асинхронное
            // событие pause от старого трека никогда не привязалось к новому play_gen!
            const d0Pre = getAudio(0);
            if (IS_IOS && nextTid && d0Pre) {
                const preSrc = d0Pre.getAttribute('src') || '';
                if (!d0Pre.paused && preSrc && !preSrc.startsWith('data:audio/wav')) {
                    suppressPauseNotify = true;
                    suppressPauseUntilMs = Date.now() + 600;
                    notePauseReason('stopAll');
                    try { d0Pre.pause(); } catch (_) {}
                    finally { suppressPauseNotify = false; }
                }
            }
            currentReqId = id;
            activeTrackId = nextTid;
            playingEventSeen = false;
            playStartCurSec = 0;
            lastProgressCur = 0;
            lastProgressAtMs = 0;
            silentHangRetries = 0;
            clearLoadTimers();
            stopProgressWatchdog();
            clearFgVerifyTimer();
            fgReloadGen = -1;
            clearStallWatchdog();
            loadingNotifiedReqId = -1;
            perfStartMs = performance.now();
            perfResolveMs = 0;
            perfFirstByteMs = null;
            perfReported = false;
            preloadedTrackId = '';
            preloadedNextSourced = null;
            preloadedPrevTrackId = '';
            preloadedPrevSourced = null;
            prevAudioReady = false;
            if (postPlayPreloadTimer) { clearTimeout(postPlayPreloadTimer); postPlayPreloadTimer = null; }
            if (activeTrackId) {
                userPaused = false;
                shouldBePlaying = true;
                osInterrupted = false;
                deckState = 'loading';
                lastStep = 'stopAll_resolve';
                lastPlayErr = 'none';
                playNowStartedAtMs = Date.now();
                clearUnexpectedPauseRetries();
            } else {
                deckState = 'idle';
                shouldBePlaying = false;
                osInterrupted = false;
                lastStep = 'stopAll_idle';
                clearUnexpectedPauseRetries();
            }
            switchEpoch++;
            lastActiveLyricIdx = -1;
            listenTrackEpoch++;
            preloadAskedEpoch = -1;
            clearFade();
            clearOldDeckResetTimer();
            pendingPreload = null;
            stopTransitionMonitor();
            nextAudioReady = false;
            deckTrackIds = ['', ''];
            deckFallbacks = [[], []];
            const keepIosSessionAlive = IS_IOS && !!activeTrackId;
            if (keepIosSessionAlive) {
                const d0 = getAudio(0);
                if (d0) {
                    if (document.hidden) {
                        startIosKeepAlive(d0, 'stopAll_switch');
                    } else {
                        stopIosKeepAlive(d0);
                    }
                    ensureIosAudible(d0);
                }
            } else {
                suppressPauseNotify = true;
                suppressPauseUntilMs = Date.now() + 120;
                notePauseReason('stopAll');
                try {
                    const d0 = getAudio(0);
                    const d1 = IS_IOS ? null : getAudio(1);
                    if (d0) {
                        try {
                            stopIosKeepAlive(d0);
                            const d0Src = d0.getAttribute('src') || '';
                            d0.muted = false;
                            if (!d0.paused) d0.pause();
                            try { d0.currentTime = 0; } catch (_) {}
                            if (d0Src) {
                                d0.removeAttribute('src');
                                d0.load();
                            }
                        } catch (_) {}
                    }
                    if (d1) {
                        try {
                            const d1Src = d1.getAttribute('src') || '';
                            if (!d1.paused) d1.pause();
                            try { d1.currentTime = 0; } catch (_) {}
                            if (d1Src) {
                                d1.removeAttribute('src');
                                d1.load();
                            }
                        } catch (_) {}
                    }
                    setDeckGain(0, 0, true);
                    if (!IS_IOS) setDeckGain(1, 0, true);
                } finally {
                    suppressPauseNotify = false;
                }
                if (!activeTrackId) {
                    syncMediaSessionPlaybackState(false);
                    pushNativeMediaSync(false, false);
                }
            }
            resetProgressUi();
        },
        beginRequest(reqId, expectedTrackId) {
            this.stopAll(reqId, expectedTrackId);
            unlockDecks();
        },
        swapPreloadedNow(reqId, requestedTrackId) {
            ensureAudioListeners();
            const id = Number(reqId) || (currentReqId + 1);
            const reqTid = String(requestedTrackId || '');
            const matchesNext = !!(nextAudioReady && reqTid && preloadedTrackId && preloadedTrackId === reqTid);
            const matchesPrev = !!(prevAudioReady && reqTid && preloadedPrevTrackId && preloadedPrevTrackId === reqTid);
            // Жёсткая проверка: переключаться на предзагруженный трек можно ТОЛЬКО при точном совпадении trackId (next или prev)!
            if (!matchesNext && !matchesPrev) {
                logDeckLine('[LockSkip] swapPreloadedNow miss track=' + reqTid + ' (cachedNext=' + preloadedTrackId + ', cachedPrev=' + preloadedPrevTrackId + ')');
                this.stopAll(id, reqTid);
                return false;
            }
            if (IS_IOS || matchesPrev) {
                const srcObj = matchesNext ? preloadedNextSourced : preloadedPrevSourced;
                if (
                    !srcObj
                    || !srcObj.streamUrl
                    || (srcObj.trackId && srcObj.trackId !== reqTid)
                ) {
                    logDeckLine('[LockSkip] swapPreloadedNow invalid_obj track=' + reqTid);
                    this.stopAll(id, reqTid);
                    return false;
                }
                logDeckLine('[LockSkip] swapPreloadedNow hit=' + (matchesNext ? 'next' : 'prev') + ' track=' + reqTid);
                currentReqId = id;
                activeTrackId = reqTid;
                this.playNow(srcObj, id, 0, 0, reqTid);
                return true;
            }
            const oldIdx = activeDeck;
            const nxtIdx = 1 - activeDeck;
            const nxt = getAudio(nxtIdx);
            const nxtSrc = nxt ? (nxt.getAttribute('src') || '') : '';
            if (!nxt || !nxtSrc || nxtSrc.startsWith('data:audio/wav') || deckTrackIds[nxtIdx] !== reqTid) {
                this.stopAll(id, reqTid);
                return false;
            }

            currentReqId = id;
            activeTrackId = reqTid;
            clearStallWatchdog();
            loadingNotifiedReqId = -1;
            perfStartMs = performance.now();
            perfResolveMs = 0;
            perfFirstByteMs = nxt.readyState >= 2 ? 0 : null;
            perfReported = false;
            preloadedTrackId = '';
            preloadedNextSourced = null;
            clearFade();
            clearOldDeckResetTimer();
            pendingPreload = null;
            stopTransitionMonitor();
            nextAudioReady = false;
            resetProgressUi();

            const old = getAudio(oldIdx);
            deckFallbacks[oldIdx] = [];
            deckTrackIds[oldIdx] = '';
            setDeckGain(oldIdx, 0, true);
            // Переключаем activeDeck СТРОГО ДО old.pause(), чтобы событие pause от old отфильтровалось!
            activeDeck = nxtIdx;
            deckTrackIds[activeDeck] = reqTid;
            if (old) {
                try {
                    old.pause();
                    old.currentTime = 0;
                    old.removeAttribute('src');
                    old.load();
                } catch (_) {}
            }

            initAudioGraphOnce();
            resumeAnalyser();
            applyRateToElement(nxt);
            setDeckGain(activeDeck, masterVol / 100, true);
            lastActiveLyricIdx = -1;
            listenTrackEpoch++;
            preloadAskedEpoch = -1;
            userPaused = false;
            shouldBePlaying = true;
            osInterrupted = false;
            deckState = 'loading';
            playingEventSeen = false;
            playAttemptCount = 0;
            playLoadRetries = 0;
            lastStep = 'swapPreloaded';
            lastPlayErr = 'none';
            playNowStartedAtMs = Date.now();
            playStartCurSec = 0;
            lastProgressCur = 0;
            lastProgressAtMs = Date.now();
            clearLoadTimers();
            switchEpoch++;
            armLoadDeadline(nxt, currentReqId);
            startProgressWatchdog();
            safePlay(nxt, currentReqId, 'swapPreloaded');
            return true;
        },
        playUrl(url, gen, trackId) {
            this.playNow({ streamUrl: url, fallbackUrls: [], trackId: trackId || '' }, gen, 0, 0, trackId);
        },
        playNow(sourced, reqId, resumeSec, resolveMs, requestedTrackId) {
            if (IS_IOS) return;
            try {
                ensureAudioListeners();
                const id = reqId != null ? Number(reqId) : (currentReqId + 1);
                if (reqId != null && id !== currentReqId) return;
                const tid = String(requestedTrackId || (sourced && sourced.trackId) || '');
                if (activeTrackId && tid && tid !== activeTrackId) return;
                currentReqId = id;
                if (tid) activeTrackId = tid;
                if (perfStartMs <= 0) perfStartMs = performance.now();
                perfResolveMs = resolveMs != null ? Math.max(0, Math.round(Number(resolveMs) || 0)) : Math.max(0, Math.round(performance.now() - perfStartMs));
                perfFirstByteMs = null;
                perfReported = false;
                preloadedTrackId = '';
                preloadedNextSourced = null;
                preloadedPrevTrackId = '';
                preloadedPrevSourced = null;
                prevAudioReady = false;
                if (postPlayPreloadTimer) { clearTimeout(postPlayPreloadTimer); postPlayPreloadTimer = null; }
                lastActiveLyricIdx = -1;
                listenTrackEpoch++;
                preloadAskedEpoch = -1;
                clearFade();
                clearOldDeckResetTimer();
                pendingPreload = null;
                stopTransitionMonitor();
                nextAudioReady = false;
                const seekAfter = (resumeSec != null && isFinite(Number(resumeSec)) && Number(resumeSec) > 3) ? Number(resumeSec) : 0;
                if (seekAfter <= 0) {
                    resetProgressUi();
                }

                // На Desktop/Android останавливаем неактивную деку; на iOS деки 1 нет вообще.
                if (!IS_IOS) {
                    const inactive = getAudio(1 - activeDeck);
                    deckFallbacks[1 - activeDeck] = [];
                    deckTrackIds[1 - activeDeck] = '';
                    setDeckGain(1 - activeDeck, 0, true);
                    if (inactive) {
                        const inactSrc = inactive.getAttribute('src') || '';
                        if (!inactive.paused || inactSrc) {
                            try {
                                if (!inactive.paused) inactive.pause();
                                inactive.currentTime = 0;
                                if (inactSrc) {
                                    inactive.removeAttribute('src');
                                    inactive.load();
                                }
                            } catch (_) {}
                        }
                    }
                }

                if (!sourced || !sourced.streamUrl) {
                    deckState = 'paused';
                    resetAudioDeck(activeDeck, false);
                    triggerError('Нет доступного аудиопотока для этого трека.');
                    return;
                }
                const cur = getAudio(activeDeck);
                if (!cur) {
                    deckState = 'paused';
                    triggerError('Аудио-элемент d0 не найден.');
                    return;
                }
                initAudioGraphOnce();
                resumeAnalyser();
                deckState = 'loading';
                userPaused = false;
                shouldBePlaying = true;
                osInterrupted = false;
                playingEventSeen = false;
                playAttemptCount = 0;
                playLoadRetries = 0;
                lastStep = 'playNow';
                lastPlayErr = 'none';
                playNowStartedAtMs = Date.now();
                playStartCurSec = seekAfter;
                lastProgressCur = seekAfter;
                lastProgressAtMs = Date.now();
                silentHangRetries = 0;
                stallReloadAttempts = 0;
                stallPausedKickDone = false;
                unexpectedPauseRetryCount = 0;
                fgReloadGen = -1;
                clearLoadTimers();
                clearFgVerifyTimer();
                clearStallWatchdog();
                clearUnexpectedPauseRetries();
                switchEpoch++;
                // Останавливаем фоновый AVAudioPlayer ДО загрузки d0.src (только если был активен)
                if (IS_IOS) {
                    postIosBridge({ type: 'beginBgTask', gen: currentReqId, trackId: activeTrackId });
                    stopIosKeepAlive(cur);
                }
                suppressPauseNotify = true;
                suppressPauseUntilMs = Date.now() + 500;
                notePauseReason('playNow_replace');
                try {
                    const prevPlaySrc = cur.getAttribute('src') || '';
                    if (!cur.paused && prevPlaySrc && !prevPlaySrc.startsWith('data:audio/wav')) cur.pause();
                } catch (_) {
                } finally {
                    suppressPauseNotify = false;
                }
                try { cur.loop = false; } catch (_) {}
                deckFallbacks[activeDeck] = Array.isArray(sourced.fallbackUrls) ? sourced.fallbackUrls.slice() : [];
                deckTrackIds[activeDeck] = activeTrackId;
                setDeckGain(activeDeck, masterVol / 100, true);
                ensureIosAudible(cur);
                pendingSeekSec = seekAfter > 0 ? seekAfter : null;
                const nextPlayUrl = rewriteLocalProxyUrl(sourced.streamUrl, localProxyPort);
                cur.src = nextPlayUrl;
                try { cur.load(); } catch (_) {}
                if (seekAfter > 0) {
                    try { cur.currentTime = seekAfter; } catch (_) {}
                }
                applyRateToElement(cur);
                armLoadDeadline(cur, currentReqId);
                startProgressWatchdog();
                ensurePlay(cur, currentReqId, 'playNow');
            } catch (err) {
                deckState = 'paused';
                lastPlayErr = 'JS:' + String(err && err.message ? err.message : err);
                clearLoadTimers();
                clearStallWatchdog();
                triggerError('JS playNow error: ' + formatDeckDiag(getAudio(activeDeck), 'playNow_catch'));
            }
        },
        preloadNext(sourced, reqId, trackId) {
            ensureAudioListeners();
            loadPreloadIntoInactiveDeck(sourced, reqId, trackId);
        },
        setActiveTab(tabName) {
            ensureAudioListeners();
            const prevTab = currentTab;
            currentTab = String(tabName || 'Home');
            lastTabSwitchMs = Date.now();
            if (prevTab === 'Cinema' && currentTab !== 'Cinema') {
                // При возврате из «Кино» на музыкальную вкладку восстанавливаем ползунок и время в нижней панели
                setTimeout(() => {
                    const cur = getAudio(activeDeck);
                    const c = (cur && isFinite(cur.currentTime)) ? cur.currentTime : lastCurSec;
                    const d = (cur && isFinite(cur.duration) && cur.duration > 0) ? cur.duration : lastDurSec;
                    updateProgressUi(c, d);
                }, 40);
            }
            if (IS_IOS && !userPaused && shouldBePlaying && deckState === 'playing' && !osInterrupted) {
                const expectedGen = currentReqId;
                const guardTabResume = (delayLabel) => {
                    if (userPaused || !shouldBePlaying || deckState !== 'playing' || osInterrupted || playCallPending || expectedGen !== currentReqId) return;
                    const cur = getAudio(activeDeck);
                    const src = cur ? (cur.getAttribute('src') || '') : '';
                    if (cur && src && !src.startsWith('data:audio/wav') && cur.paused && !cur.ended) {
                        if (!canAutoResumeNow()) return;
                        recordAutoResume();
                        logDeckLine('[Deck] tab-switch guard resume (' + currentTab + '/' + delayLabel + ')');
                        safePlay(cur, expectedGen, 'tab_guard');
                    }
                };
                setTimeout(() => guardTabResume('80ms'), 80);
                setTimeout(() => guardTabResume('250ms'), 250);
            }
        },
        onAppDidBecomeActive() {
            ensureAudioListeners();
            installDioxusEditsKeepAlive();
            if (window.__spKickDioxusEdits) window.__spKickDioxusEdits(false);
            if (pendingUiStateSync !== null) {
                const st = pendingUiStateSync;
                pendingUiStateSync = null;
                triggerState(st);
            }
            resumeIfUnexpectedlyPaused('didBecomeActive');
        },
        osInterruptPause() {
            ensureAudioListeners();
            // КРИТИЧНО: никогда не прерываем активный запуск трека (deckState === 'loading' или первые 2.5с
            // после старта playNow) — host AVAudioSession может получить самопрерывание от WKWebView GPUProcess!
            if (deckState === 'loading' || (playNowStartedAtMs > 0 && (Date.now() - playNowStartedAtMs) < 2500)) {
                logDeckLine('[Deck] ignoring osInterruptPause during track start (state=' + deckState + ')');
                return;
            }
            osInterrupted = true;
            deckState = 'paused';
            playingEventSeen = false;
            fgReloadGen = -1;
            switchEpoch++;
            clearLoadTimers();
            stopProgressWatchdog();
            clearFgVerifyTimer();
            clearUnexpectedPauseRetries();
            notePauseReason('os_interrupt');
            clearStallWatchdog();
            if (fading) finishAudioFadeNow();
            stopTransitionMonitor();
            const cur = getAudio(activeDeck);
            stopIosKeepAlive(cur);
            if (cur && !cur.paused) {
                suppressPauseNotify = true;
                suppressPauseUntilMs = Date.now() + 120;
                try { cur.pause(); } catch (_) {}
                finally { suppressPauseNotify = false; }
            }
            syncMediaSessionPlaybackState(false);
            syncMediaSessionPosition(true, false);
            pushNativeMediaSync(false, false, false, true);
        },
        osInterruptResume() {
            ensureAudioListeners();
            osInterrupted = false;
            if (userPaused || !shouldBePlaying) return;
            const cur = getAudio(activeDeck);
            const src = cur ? (cur.getAttribute('src') || '') : '';
            if (!cur || !src || cur.ended) return;
            if (src.startsWith('data:audio/wav')) {
                if (iosKeepAliveActive && cur.paused) {
                    try {
                        const pr = cur.play();
                        if (pr && typeof pr.catch === 'function') pr.catch(() => {});
                    } catch (_) {}
                }
                return;
            }
            initAudioGraphOnce();
            resumeAnalyser();
            applyRateToElement(cur);
            setDeckGain(activeDeck, masterVol / 100, true);
            ensureIosAudible(cur);
            deckState = 'loading';
            playStartCurSec = Number(cur.currentTime) || 0;
            lastProgressCur = playStartCurSec;
            lastProgressAtMs = Date.now();
            logDeckLine('[Deck] osInterruptResume (userPaused=false, paused=' + cur.paused + ')');
            armLoadDeadline(cur, currentReqId);
            startProgressWatchdog();
            ensurePlay(cur, currentReqId, 'os_resume');
        },
        play() {
            if (IS_IOS) return;
            ensureAudioListeners();
            cancelSleepFade(true);
            osInterrupted = false;
            clearUnexpectedPauseRetries();
            const cur = getAudio(activeDeck);
            const src = cur ? (cur.getAttribute('src') || '') : '';
            if (!cur || !src || src.startsWith('data:audio/wav')) {
                const reloadBtn = document.getElementById('sp-reload-current-trigger');
                if (reloadBtn) reloadBtn.click();
                return;
            }
            if (activeTrackId && deckTrackIds[activeDeck] && deckTrackIds[activeDeck] !== activeTrackId) return;
            initAudioGraphOnce();
            resumeAnalyser();
            applyRateToElement(cur);
            setDeckGain(activeDeck, masterVol / 100, true);
            ensureIosAudible(cur);
            userPaused = false;
            shouldBePlaying = true;
            deckState = 'loading';
            playAttemptCount = 0;
            playLoadRetries = 0;
            lastPlayErr = 'none';
            playNowStartedAtMs = Date.now();
            playStartCurSec = Number(cur.currentTime) || 0;
            lastProgressCur = playStartCurSec;
            lastProgressAtMs = Date.now();
            armLoadDeadline(cur, currentReqId);
            startProgressWatchdog();
            ensurePlay(cur, currentReqId, 'user_play');
        },
        pause() {
            if (IS_IOS) return;
            ensureAudioListeners();
            cancelSleepFade(true);
            userPaused = true;
            shouldBePlaying = false;
            osInterrupted = false;
            deckState = 'paused';
            playingEventSeen = false;
            fgReloadGen = -1;
            switchEpoch++;
            clearLoadTimers();
            stopProgressWatchdog();
            clearFgVerifyTimer();
            clearUnexpectedPauseRetries();
            notePauseReason('user_pause');
            clearStallWatchdog();
            if (fading) finishAudioFadeNow();
            stopTransitionMonitor();
            const cur = getAudio(activeDeck);
            stopIosKeepAlive(cur);
            if (cur) { try { cur.pause(); } catch (_) {} }
            syncMediaSessionPlaybackState(false);
            syncMediaSessionPosition(true, false);
            pushNativeMediaSync(false, false, false, true);
            triggerState(false, false, true);
        },
        sleepFadeOutAndPause() {
            ensureAudioListeners();
            cancelSleepFade(true);
            const cur = getAudio(activeDeck);
            const src = cur ? (cur.getAttribute('src') || '') : '';
            if (!cur || !src || cur.paused || cur.ended) {
                this.pause();
                return;
            }
            const origVol = masterVol;
            sleepSavedVol = origVol;
            const steps = 30;
            let step = 0;
            sleepFadeTimer = setInterval(() => {
                step++;
                const frac = Math.max(0, 1 - step / steps);
                const curV = origVol * frac;
                if (IS_IOS) {
                    try { cur.volume = Math.max(0, Math.min(1, curV / 100)); } catch (_) {}
                } else {
                    setDeckGain(activeDeck, curV / 100, true);
                }
                if (step >= steps) {
                    clearInterval(sleepFadeTimer);
                    sleepFadeTimer = null;
                    userPaused = true;
                    shouldBePlaying = false;
                    osInterrupted = false;
                    deckState = 'paused';
                    playingEventSeen = false;
                    switchEpoch++;
                    clearLoadTimers();
                    clearUnexpectedPauseRetries();
                    notePauseReason('sleep_timer_fade');
                    clearStallWatchdog();
                    if (fading) finishAudioFadeNow();
                    stopTransitionMonitor();
                    stopIosKeepAlive(cur);
                    try { cur.pause(); } catch (_) {}
                    masterVol = origVol;
                    sleepSavedVol = null;
                    if (IS_IOS) {
                        try { cur.volume = 1; } catch (_) {}
                    } else {
                        setDeckGain(activeDeck, masterVol / 100, true);
                    }
                    syncMediaSessionPlaybackState(false);
                    syncMediaSessionPosition(true, false);
                    pushNativeMediaSync(true, false, false, true);
                    triggerState(false, false, true);
                }
            }, 100);
        },
        stopAndReset() {
            currentReqId++;
            activeTrackId = '';
            deckTrackIds = ['', ''];
            userPaused = true;
            shouldBePlaying = false;
            osInterrupted = false;
            deckState = 'idle';
            playingEventSeen = false;
            fgReloadGen = -1;
            switchEpoch++;
            clearLoadTimers();
            stopProgressWatchdog();
            clearFgVerifyTimer();
            clearUnexpectedPauseRetries();
            notePauseReason('stopAndReset');
            clearStallWatchdog();
            loadingNotifiedReqId = -1;
            preloadedNextSourced = null;
            preloadedTrackId = '';
            if (fadeTimer) { clearInterval(fadeTimer); fadeTimer = null; }
            if (oldDeckResetTimer) { clearTimeout(oldDeckResetTimer); oldDeckResetTimer = null; }
            stopTransitionMonitor();
            fading = false;
            nextAudioReady = false;
            pendingPreload = null;
            deckFallbacks = [[], []];
            loopA = null;
            loopB = null;
            lastCurSec = 0;
            lastDurSec = 0;
            lastPlaying = false;
            lastActiveLyricIdx = -1;
            (IS_IOS ? [0] : [0, 1]).forEach((d) => {
                const el = getAudio(d);
                if (el) {
                    try {
                        stopIosKeepAlive(el);
                        el.pause();
                        el.currentTime = 0;
                        el.removeAttribute('src');
                        el.load();
                    } catch (_) {}
                }
            });
            syncMediaSessionPlaybackState(false);
            updateImmersiveProgress(0, 0);
            syncClipVideo(0, false);
        },
        toggle() {
            if (IS_IOS) return;
            ensureAudioListeners();
            if (fading) finishAudioFadeNow();
            const cur = getAudio(activeDeck);
            const src = cur ? (cur.getAttribute('src') || '') : '';
            if (iosKeepAliveActive || deckState === 'loading') {
                this.pause();
                return;
            }
            if (!cur || !src || src.startsWith('data:audio/wav')) {
                const reloadBtn = document.getElementById('sp-reload-current-trigger');
                if (reloadBtn) reloadBtn.click();
                return;
            }
            if (activeTrackId && deckTrackIds[activeDeck] && deckTrackIds[activeDeck] !== activeTrackId) return;
            if (cur.paused) {
                initAudioGraphOnce();
                resumeAnalyser();
                applyRateToElement(cur);
                setDeckGain(activeDeck, masterVol / 100, true);
                ensureIosAudible(cur);
                osInterrupted = false;
                clearUnexpectedPauseRetries();
                userPaused = false;
                shouldBePlaying = true;
                deckState = 'loading';
                playAttemptCount = 0;
                playLoadRetries = 0;
                lastPlayErr = 'none';
                playNowStartedAtMs = Date.now();
                playStartCurSec = Number(cur.currentTime) || 0;
                lastProgressCur = playStartCurSec;
                lastProgressAtMs = Date.now();
                armLoadDeadline(cur, currentReqId);
                startProgressWatchdog();
                safePlay(cur, currentReqId, 'user_toggle_play');
            } else {
                userPaused = true;
                shouldBePlaying = false;
                osInterrupted = false;
                deckState = 'paused';
                playingEventSeen = false;
                fgReloadGen = -1;
                switchEpoch++;
                clearLoadTimers();
                stopProgressWatchdog();
                clearFgVerifyTimer();
                clearUnexpectedPauseRetries();
                notePauseReason('user_toggle_pause');
                clearStallWatchdog();
                stopTransitionMonitor();
                stopIosKeepAlive(cur);
                cur.pause();
                syncMediaSessionPlaybackState(false);
                syncMediaSessionPosition(true, false);
                pushNativeMediaSync(false, false, false, true);
                triggerState(false, false, true);
            }
        },
        seek(pct) {
            const p = Number(pct);
            if (fading) finishAudioFadeNow();
            const cur = getAudio(activeDeck);
            if (cur && isFinite(cur.duration) && cur.duration > 0) {
                const target = (p / 100) * cur.duration;
                cur.currentTime = target;
                playStartCurSec = target;
                lastProgressCur = target;
                lastProgressAtMs = Date.now();
                silentHangRetries = 0;
                syncClipVideo(cur.currentTime, deckState === 'playing' && !cur.paused);
                syncMediaSessionPosition(true);
                pushNativeMediaSync(true, deckState === 'playing' && !cur.paused, false, false);
                checkAutoTransition();
            }
        },
        seekToSec(sec, lineIdx) {
            const rawTarget = Math.max(0, Number(sec) || 0);
            if (fading) finishAudioFadeNow();
            const cur = getAudio(activeDeck);
            if (cur && cur.getAttribute('src')) {
                ensureIosAudible(cur);
                initAudioGraphOnce();
                resumeAnalyser();
                const hasDur = isFinite(cur.duration) && cur.duration > 0;
                const target = hasDur ? Math.min(Math.max(0, cur.duration - 0.1), rawTarget) : rawTarget;
                if (cur.readyState >= 1) {
                    pendingSeekSec = null;
                    try { cur.currentTime = target; } catch (_) {}
                } else {
                    pendingSeekSec = target;
                }
                userScrollPauseUntil = 0;
                lastCurSec = target;
                playStartCurSec = target;
                lastProgressCur = target;
                lastProgressAtMs = Date.now();
                silentHangRetries = 0;
                updateProgressUi(target, hasDur ? cur.duration : lastDurSec);
                updateSyncedLyrics(target, lineIdx);
                syncClipVideo(target, deckState === 'playing');
                userPaused = false;
                shouldBePlaying = true;
                if (deckState === 'paused' || deckState === 'idle') deckState = 'loading';
                startProgressWatchdog();
                ensurePlay(cur, currentReqId, 'seek');
                syncMediaSessionPosition(true, deckState === 'playing');
                pushNativeMediaSync(true, deckState === 'playing', false, false);
                checkAutoTransition();
            }
        },
        setLyricsOffset(sec) {
            lyricsOffsetSec = isFinite(Number(sec)) ? Number(sec) : 0;
            lastActiveLyricIdx = -1;
            updateSyncedLyrics(lastCurSec);
        },
        setVolume(vol) {
            cancelSleepFade(false);
            sleepSavedVol = null;
            masterVol = Math.max(0, Math.min(100, Number(vol)));
            if (!fading) {
                setDeckGain(activeDeck, masterVol / 100, false);
            }
        },
        setCrossfade(sec) {
            crossfadeSec = IS_IOS ? 0 : Math.max(0, Math.min(12, Number(sec) | 0));
        },
        setGapless(enabled) {
            gaplessEnabled = !!enabled;
        },
        setSuppressAutoAdvance(flag) {
            suppressAutoAdvance = !!flag;
        },
        setNormalization(enabled) {
            normEnabled = !!enabled;
            const cur = getAudio(activeDeck);
            if (cur && cur.getAttribute('src')) initAudioGraphOnce();
            rewireDspGraph();
        },
        setEq(enabled, gainsArr) {
            eqEnabled = !!enabled;
            if (Array.isArray(gainsArr) && gainsArr.length === 10) {
                eqGains = gainsArr.map(v => Math.max(-12, Math.min(12, Number(v) || 0)));
            }
            const cur = getAudio(activeDeck);
            if (cur && cur.getAttribute('src')) initAudioGraphOnce();
            applyEqNodes();
        },
        setPlaybackRate(rate, preserve) {
            playbackRate = Math.max(0.5, Math.min(1.5, Number(rate) || 1.0));
            preservesPitch = !!preserve;
            applyRateToElement(getAudio(0));
            applyRateToElement(getAudio(1));
        },
        setReverb(pct) {
            reverbPct = Math.max(0, Math.min(100, Number(pct) || 0));
            const cur = getAudio(activeDeck);
            if (cur && cur.getAttribute('src') && (reverbPct > 0 || audio8dOn)) initAudioGraphOnce();
            applyReverbAnd8dNodes();
        },
        set8dAudio(enabled) {
            audio8dOn = !!enabled;
            const cur = getAudio(activeDeck);
            if (cur && cur.getAttribute('src') && (reverbPct > 0 || audio8dOn)) initAudioGraphOnce();
            applyReverbAnd8dNodes();
        },
        setLoopAB(aSec, bSec) {
            loopA = (aSec != null && isFinite(Number(aSec))) ? Math.max(0, Number(aSec)) : null;
            loopB = (bSec != null && isFinite(Number(bSec))) ? Math.max(0, Number(bSec)) : null;
            updateLoopBracketUi(lastDurSec);
            ensureLoopTimer();
        },
        captureLoopPoint(which) {
            const cur = getAudio(activeDeck);
            const sec = (cur && isFinite(cur.currentTime)) ? cur.currentTime : lastCurSec;
            const inp = document.getElementById('sp-loop-point-input');
            if (inp) {
                inp.value = which + ':' + sec.toFixed(2);
                inp.dispatchEvent(new Event('input', { bubbles: true }));
            }
        },
        setDynamicTheme(enabled, coverUrl) {
            dynamicThemeOn = !!enabled;
            document.body.classList.toggle('dynamic-theme', dynamicThemeOn);
            if (!dynamicThemeOn) {
                resetDynamicAccentVars();
            } else if (coverUrl) {
                extractCoverColor(coverUrl);
            }
        },
        setUiTheme(themeId, coverUrl) {
            const t = String(themeId || 'classic');
            document.documentElement.dataset.theme = t;
            try { localStorage.setItem('spotirust_theme', t); } catch (_) {}
            const isDyn = t === 'dynamic';
            dynamicThemeOn = isDyn;
            document.body.classList.toggle('dynamic-theme', isDyn);
            if (!isDyn) {
                resetDynamicAccentVars();
            } else if (coverUrl) {
                extractCoverColor(coverUrl);
            }
        },
        getAnalyserData() {
            if (!lastPlaying || !analyser || !analyserBins) {
                return { active: false, playing: !!lastPlaying, bass: 0, mid: 0, high: 0, bins: null, wave: null };
            }
            try {
                analyser.getByteFrequencyData(analyserBins);
                if (analyserWaveBins) analyser.getByteTimeDomainData(analyserWaveBins);
                let b = 0, m = 0, h = 0;
                for (let i = 0; i < 8; i++) b += analyserBins[i];
                for (let i = 8; i < 32; i++) m += analyserBins[i];
                for (let i = 32; i < 72; i++) h += analyserBins[i];
                const bn = b / (8 * 255);
                const mn = m / (24 * 255);
                const hn = h / (40 * 255);
                return { active: (bn + mn + hn) > 0.008, playing: true, bass: bn, mid: mn, high: hn, bins: analyserBins, wave: analyserWaveBins };
            } catch (_) {
                return { active: false, playing: !!lastPlaying, bass: 0, mid: 0, high: 0, bins: null, wave: null };
            }
        },
        isPlaying() {
            return !!lastPlaying;
        },
        updateLocalProxyPort(newPort) {
            const p = Number(newPort) || 0;
            if (!p) return;
            localProxyPort = p;
            const d0 = getAudio(activeDeck);
            if (!d0) return;
            const curSrc = d0.getAttribute('src') || '';
            if (!curSrc || curSrc.startsWith('data:audio/wav')) return;
            const rewritten = rewriteLocalProxyUrl(curSrc, p);
            if (rewritten !== curSrc && !userPaused && shouldBePlaying && deckState === 'playing' && (d0.paused || d0.readyState < 3)) {
                reloadDeckAtCurrentTime(d0, currentReqId, 'proxy_port_updated');
            }
        },
        getAudioTimeoutDiag(expectedGen) {
            const d0 = getAudio(activeDeck);
            if (!d0) return 'step=' + lastStep + ' d0=none lastErr=' + lastPlayErr;
            const src = d0.getAttribute('src') || '';
            const hasReal = !!(src && !src.startsWith('data:audio/wav'));
            const cur = isFinite(d0.currentTime) ? d0.currentTime : 0;
            const activelyPlaying = !!(
                hasReal
                && deckState === 'playing'
                && !d0.paused
                && !d0.ended
                && (expectedGen == null || Number(expectedGen) === currentReqId)
                && (cur > playStartCurSec + 0.02 || cur > 0.05)
            );
            if (activelyPlaying) {
                confirmRealPlaybackStarted(d0, currentReqId);
                return 'PLAYING';
            }
            return formatDeckDiag(d0, lastStep) + ' state=' + deckState + ' cur=' + cur.toFixed(2);
        },
        setMediaSession(title, artist, album, coverUrl, playing, gen, trackId) {
            if (IS_IOS) return;
            if (gen != null) {
                const g = Number(gen);
                if (isFinite(g) && g > 0) {
                    if (g < currentReqId) return;
                    if (g > currentReqId) {
                        currentReqId = g;
                        deckState = 'loading';
                        playingEventSeen = false;
                    }
                }
            }
            if (trackId != null && String(trackId)) {
                activeTrackId = String(trackId);
            }
            if (title) {
                lastMediaMeta = {
                    title: String(title),
                    artist: String(artist || ''),
                    album: String(album || ''),
                    coverUrl: String(coverUrl || '')
                };
            } else {
                lastMediaMeta = null;
            }
            if (!('mediaSession' in navigator)) return;
            try {
                applyMediaSessionHandlers();
                if (title) {
                    applyMediaSessionMetadata();
                    const el = getAudio(activeDeck);
                    const elSrc = el ? (el.getAttribute('src') || '') : '';
                    const hasRealEl = !!(el && elSrc && !elSrc.startsWith('data:audio/wav'));
                    const realPlaying = !!(deckState === 'playing' && hasRealEl && !el.paused && !el.ended && playing);
                    navigator.mediaSession.playbackState = realPlaying ? 'playing' : 'paused';
                    if (!iosKeepAliveActive && deckState !== 'loading') {
                        syncMediaSessionPosition(true, realPlaying);
                    }
                } else {
                    navigator.mediaSession.metadata = null;
                    navigator.mediaSession.playbackState = 'none';
                }
            } catch (_) {}
        },
        setMobScrubbing(active) {
            mobScrubActive = !!active;
        },
        previewMobScrub(pct, sec) {
            mobScrubActive = true;
            const safePct = Math.min(100, Math.max(0, Number(pct) || 0));
            const ms = document.getElementById('mob-scrub');
            const mc = document.getElementById('mob-cur');
            const mf = document.getElementById('mob-mini-fill');
            if (ms) {
                const maxVal = Number(ms.max) || 1000;
                ms.value = (safePct / 100) * maxVal;
                ms.style.setProperty('--pct', safePct + '%');
            }
            if (mc && isFinite(Number(sec)) && Number(sec) >= 0) {
                mc.textContent = fmt(Number(sec));
            }
            if (mf) mf.style.width = safePct + '%';
        },
        commitMobScrub(targetSec, durSec) {
            const c = (isFinite(Number(targetSec)) && Number(targetSec) >= 0) ? Number(targetSec) : 0;
            const d = (isFinite(Number(durSec)) && Number(durSec) > 0) ? Number(durSec) : lastDurSec;
            mobScrubActive = false;
            nativeTickIgnoreUntil = Date.now() + 400;
            lastCurSec = c;
            if (d > 0) lastDurSec = d;
            if (d > 0) {
                updateProgressUi(c, d);
            }
            updateSyncedLyrics(c);
        },
        syncNativeProgress(curSec, durSec, playing, lineIdx) {
            const c = (isFinite(Number(curSec)) && Number(curSec) >= 0) ? Number(curSec) : 0;
            const d = (isFinite(Number(durSec)) && Number(durSec) > 0) ? Number(durSec) : lastDurSec;
            const isPl = !!playing;
            if (mobScrubActive || Date.now() < nativeTickIgnoreUntil) {
                if (d > 0) lastDurSec = d;
                lastPlaying = isPl;
                return;
            }
            if (c < 1.0 && lastCurSec > 3.0) {
                listenAccumSec = 0;
                listenLastTime = c;
                listenTrackEpoch++;
            } else if (isPl) {
                const delta = c - listenLastTime;
                if (delta > 0 && delta < 3.0) {
                    listenAccumSec += delta;
                    if (listenAccumSec >= 30 && reportedListenEpoch !== listenTrackEpoch) {
                        reportedListenEpoch = listenTrackEpoch;
                        triggerListen30s(listenAccumSec);
                    }
                }
                listenLastTime = c;
            }
            lastCurSec = c;
            if (d > 0) lastDurSec = d;
            lastPlaying = isPl;
            if (d > 0) {
                updateProgressUi(c, d);
            } else if (c === 0) {
                resetProgressUi();
            }
            updateSyncedLyrics(c, lineIdx);
            syncClipVideo(c, isPl);
            if (window.__spViz && window.__spViz.onPlayState) {
                window.__spViz.onPlayState(isPl);
            }
        },
        syncNativePlayState(playing) {
            const isPl = !!playing;
            lastPlaying = isPl;
            syncClipVideo(lastCurSec, isPl);
            if (window.__spViz && window.__spViz.onPlayState) {
                window.__spViz.onPlayState(isPl);
            }
        },
        syncImmersiveUi() {
            lastActiveLyricIdx = -1;
            updateImmersiveProgress(lastCurSec, lastDurSec);
            syncClipVideo(lastCurSec, lastPlaying);
            updateSyncedLyrics(lastCurSec);
        }
    };
})();

window.__spViz = window.__spViz || (function() {
    let rafId = null;
    let accent = '#1db954';
    let intensity = 75;
    let bgClipActive = false;
    let mode = 'bars';
    let t = 0;
    let particles = [];
    for (let i = 0; i < 70; i++) {
        particles.push({
            x: Math.random(),
            y: Math.random(),
            r: 0.7 + Math.random() * 1.9,
            vx: (Math.random() - 0.5) * 0.00028,
            vy: -0.00018 - Math.random() * 0.00035,
            a: 0.18 + Math.random() * 0.52,
            phase: Math.random() * Math.PI * 2
        });
    }

    function hexToRgb(hex) {
        const clean = String(hex || '').replace('#', '');
        if (clean.length !== 6) return [29, 185, 84];
        const n = parseInt(clean, 16);
        if (isNaN(n)) return [29, 185, 84];
        return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
    }

    function clearEl(id) {
        const canvas = document.getElementById(id);
        if (!canvas) return;
        const ctx = canvas.getContext('2d');
        if (ctx) {
            ctx.setTransform(1, 0, 0, 1, 0, 0);
            ctx.clearRect(0, 0, canvas.width, canvas.height);
        }
    }

    function resetCoverPulse() {
        const el = document.querySelector('.imm-cover-wrap');
        if (el) {
            el.style.transform = '';
            el.style.boxShadow = '';
        }
    }

    function clearAll() {
        clearEl('sp-viz-canvas');
        resetCoverPulse();
    }

    function frame() {
        const playing = window.__spDeck && window.__spDeck.isPlaying ? window.__spDeck.isPlaying() : false;
        if (document.hidden || mode === 'off' || !playing) {
            rafId = null;
            clearAll();
            return;
        }
        const data = (window.__spDeck && window.__spDeck.getAnalyserData)
            ? window.__spDeck.getAnalyserData()
            : { active: false, playing: false, bass: 0, mid: 0, high: 0, bins: null, wave: null };

        t += 0.016 + (data.active ? data.bass * 0.02 : 0);

        const canvas = document.getElementById('sp-viz-canvas');
        const rawScale = Math.max(0, Math.min(1, intensity / 100));
        if (canvas && rawScale > 0.005) {
            const rect = canvas.getBoundingClientRect();
            const dpr = Math.min(2, window.devicePixelRatio || 1);
            const w = Math.max(1, Math.floor(rect.width));
            const h = Math.max(1, Math.floor(rect.height));
            if (canvas.width !== Math.floor(w * dpr) || canvas.height !== Math.floor(h * dpr)) {
                canvas.width = Math.floor(w * dpr);
                canvas.height = Math.floor(h * dpr);
            }
            const ctx = canvas.getContext('2d');
            if (ctx) {
                ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
                ctx.clearRect(0, 0, w, h);

                const eff = rawScale * (bgClipActive ? 0.55 : 1.0);
                const ampScale = 0.45 + 0.55 * eff;
                const bass = (data.active ? data.bass : 0.12 + 0.05 * Math.sin(t * 1.1)) * ampScale;
                const mid = (data.active ? data.mid : 0.08 + 0.04 * Math.cos(t * 0.9)) * ampScale;
                const high = (data.active ? data.high : 0.06 + 0.03 * Math.sin(t * 1.7)) * ampScale;
                const [cr, cg, cb] = hexToRgb(accent);

                if (mode === 'bars' && data.bins) {
                    const count = 48;
                    const gap = 6;
                    const totalW = Math.min(w * 0.88, 960);
                    const startX = (w - totalW) * 0.5;
                    const bw = Math.max(4, (totalW - gap * (count - 1)) / count);
                    const baseY = h - 22;
                    const maxH = h * 0.34 * eff;
                    for (let i = 0; i < count; i++) {
                        const bi = Math.min(data.bins.length - 1, Math.floor((i / count) * 72));
                        const v = data.bins[bi] / 255;
                        const bh = Math.max(4, v * maxH);
                        const x = startX + i * (bw + gap);
                        const grad = ctx.createLinearGradient(x, baseY - bh, x, baseY);
                        grad.addColorStop(0, `rgba(${Math.min(255, cr + 70)}, ${Math.min(255, cg + 70)}, ${Math.min(255, cb + 70)}, ${0.72 * eff})`);
                        grad.addColorStop(1, `rgba(${cr}, ${cg}, ${cb}, ${0.14 * eff})`);
                        ctx.fillStyle = grad;
                        ctx.beginPath();
                        if (ctx.roundRect) ctx.roundRect(x, baseY - bh, bw, bh, 4);
                        else ctx.rect(x, baseY - bh, bw, bh);
                        ctx.fill();
                    }
                } else if (mode === 'wave' && data.wave) {
                    ctx.save();
                    ctx.globalCompositeOperation = 'lighter';
                    for (let layer = 0; layer < 2; layer++) {
                        ctx.beginPath();
                        const len = data.wave.length;
                        for (let i = 0; i < len; i++) {
                            const x = (i / (len - 1)) * w;
                            const v = (data.wave[i] - 128) / 128;
                            const y = h * (0.55 + layer * 0.04) + v * (h * 0.24 * eff) * (layer === 0 ? 1 : -0.65);
                            if (i === 0) ctx.moveTo(x, y);
                            else ctx.lineTo(x, y);
                        }
                        ctx.strokeStyle = layer === 0
                            ? `rgba(${Math.min(255, cr + 75)}, ${Math.min(255, cg + 60)}, ${Math.min(255, cb + 75)}, ${0.65 * eff})`
                            : `rgba(${cr}, ${cg}, ${cb}, ${0.34 * eff})`;
                        ctx.lineWidth = layer === 0 ? 2.6 : 1.6;
                        ctx.stroke();
                    }
                    ctx.restore();
                } else {
                    const cx = w * 0.62;
                    const cy = h * 0.50;
                    const baseR = Math.min(w, h) * (0.29 + bass * 0.11);
                    const glow = ctx.createRadialGradient(cx, cy, baseR * 0.08, cx, cy, baseR * 2.15);
                    glow.addColorStop(0, `rgba(${Math.min(255, cr + 40)}, ${Math.min(255, cg + 35)}, ${Math.min(255, cb + 45)}, ${(0.22 + bass * 0.18) * eff})`);
                    glow.addColorStop(0.55, `rgba(${cr}, ${cg}, ${cb}, ${(0.09 + mid * 0.08) * eff})`);
                    glow.addColorStop(1, 'rgba(0, 0, 0, 0)');
                    ctx.fillStyle = glow;
                    ctx.fillRect(0, 0, w, h);

                    ctx.save();
                    ctx.globalCompositeOperation = 'lighter';
                    const rings = 5;
                    const segs = 120;
                    for (let rIdx = 0; rIdx < rings; rIdx++) {
                        const p = rIdx / (rings - 1);
                        const alpha = (0.22 + (1 - p) * 0.34 + bass * 0.18) * eff;
                        const width = 1.0 + (rIdx % 2 === 0 ? 1.1 : 0.45) + bass * 0.85;
                        const rBase = baseR * (0.78 + p * 0.42);
                        const rr = Math.min(255, cr + Math.round(65 + p * 35));
                        const gg = Math.min(255, cg + Math.round(28 + (1 - p) * 40));
                        const bb = Math.min(255, cb + Math.round(52 + p * 30));
                        ctx.beginPath();
                        for (let i = 0; i <= segs; i++) {
                            const a = (i / segs) * Math.PI * 2;
                            const w1 = Math.sin(a * (3 + (rIdx % 3)) + t * (0.9 + rIdx * 0.18)) * (12 * ampScale + bass * 42);
                            const w2 = Math.cos(a * (5 + rIdx) - t * (1.25 - rIdx * 0.12)) * (8 * ampScale + mid * 30);
                            const w3 = Math.sin(a * 9 + t * 2.1 + rIdx) * (high * 18);
                            const rad = rBase + w1 + w2 + w3;
                            const x = cx + Math.cos(a) * rad * 1.16;
                            const y = cy + Math.sin(a) * rad * 0.94;
                            if (i === 0) ctx.moveTo(x, y);
                            else ctx.lineTo(x, y);
                        }
                        ctx.closePath();
                        ctx.strokeStyle = `rgba(${rr}, ${gg}, ${bb}, ${Math.min(0.85, alpha)})`;
                        ctx.lineWidth = width;
                        ctx.stroke();
                    }
                    ctx.restore();
                }

                // Пульсация обложки в такт басу (в режиме 'pulse')
                const coverEl = document.querySelector('.imm-cover-wrap');
                if (coverEl) {
                    if (mode === 'pulse') {
                        const sc = (1.0 + bass * 0.10).toFixed(3);
                        coverEl.style.transform = `scale(${sc})`;
                        coverEl.style.boxShadow = `0 12px ${Math.round(24 + bass * 38)}px rgba(${cr}, ${cg}, ${cb}, ${(0.35 + bass * 0.45).toFixed(2)})`;
                    } else {
                        coverEl.style.transform = '';
                        coverEl.style.boxShadow = '';
                    }
                }
            }
        } else {
            clearEl('sp-viz-canvas');
            resetCoverPulse();
        }

        rafId = requestAnimationFrame(frame);
    }

    function maybeKick() {
        const playing = window.__spDeck && window.__spDeck.isPlaying ? window.__spDeck.isPlaying() : false;
        if (document.hidden || mode === 'off' || !playing) {
            if (rafId) {
                cancelAnimationFrame(rafId);
                rafId = null;
            }
            clearAll();
            return;
        }
        if (!rafId && document.getElementById('sp-viz-canvas')) {
            rafId = requestAnimationFrame(frame);
        }
    }

    document.addEventListener('visibilitychange', maybeKick);

    return {
        ensureStarted(newAccent, newIntensity, newBgClip) {
            if (newAccent) accent = newAccent;
            if (typeof newIntensity === 'number' && !isNaN(newIntensity)) {
                intensity = Math.max(0, Math.min(100, newIntensity));
            }
            if (typeof newBgClip === 'boolean') {
                bgClipActive = newBgClip;
            }
            maybeKick();
        },
        onPlayState() {
            maybeKick();
        },
        setIntensity(pct) {
            intensity = Math.max(0, Math.min(100, Number(pct) || 0));
            maybeKick();
        },
        setBgClipActive(flag) {
            bgClipActive = !!flag;
        },
        setMode(newMode) {
            mode = String(newMode || 'bars');
            maybeKick();
        }
    };
})();

window.__spShareCard = window.__spShareCard || {
    async renderAndCopy(payload) {
        try {
            const W = 960, H = 500;
            const canvas = document.createElement('canvas');
            canvas.width = W;
            canvas.height = H;
            const ctx = canvas.getContext('2d');
            if (!ctx) return;

            const accent = payload.accent || '#1db954';
            const loadImg = (src) => new Promise((resolve) => {
                if (!src) return resolve(null);
                const img = new Image();
                img.crossOrigin = 'anonymous';
                const timer = setTimeout(() => resolve(null), 2600);
                img.onload = () => { clearTimeout(timer); resolve(img); };
                img.onerror = () => { clearTimeout(timer); resolve(null); };
                img.src = src;
            });

            const coverImg = await loadImg(payload.coverUrl);

            // 1. Размытый фон из обложки или богатый градиент
            const bgGrad = ctx.createLinearGradient(0, 0, W, H);
            bgGrad.addColorStop(0, accent);
            bgGrad.addColorStop(0.55, '#18181c');
            bgGrad.addColorStop(1, '#09090b');
            ctx.fillStyle = bgGrad;
            ctx.fillRect(0, 0, W, H);

            if (coverImg) {
                ctx.save();
                ctx.filter = 'blur(42px) saturate(1.4) brightness(0.45)';
                ctx.drawImage(coverImg, -60, -60, W + 120, H + 120);
                ctx.restore();
            }

            const scrim = ctx.createLinearGradient(0, 0, W, H);
            scrim.addColorStop(0, 'rgba(10,10,14,0.38)');
            scrim.addColorStop(1, 'rgba(6,6,8,0.78)');
            ctx.fillStyle = scrim;
            ctx.fillRect(0, 0, W, H);

            // 2. Стеклянная карточка внутри
            ctx.save();
            ctx.fillStyle = 'rgba(20,20,24,0.52)';
            ctx.strokeStyle = 'rgba(255,255,255,0.14)';
            ctx.lineWidth = 2;
            if (ctx.roundRect) {
                ctx.beginPath();
                ctx.roundRect(36, 36, W - 72, H - 72, 26);
                ctx.fill();
                ctx.stroke();
            } else {
                ctx.fillRect(36, 36, W - 72, H - 72);
            }
            ctx.restore();

            // 3. Чёткая обложка с тенью
            const covX = 76, covY = 86, covS = 290;
            ctx.save();
            ctx.shadowColor = 'rgba(0,0,0,0.55)';
            ctx.shadowBlur = 32;
            ctx.shadowOffsetY = 14;
            if (ctx.roundRect) {
                ctx.beginPath();
                ctx.roundRect(covX, covY, covS, covS, 18);
                ctx.clip();
            }
            if (coverImg) {
                ctx.drawImage(coverImg, covX, covY, covS, covS);
            } else {
                const cg = ctx.createLinearGradient(covX, covY, covX + covS, covY + covS);
                cg.addColorStop(0, '#1db954');
                cg.addColorStop(1, '#121212');
                ctx.fillStyle = cg;
                ctx.fillRect(covX, covY, covS, covS);
            }
            ctx.restore();

            // 4. Текст: название, артист, цитата из текста
            const tx = covX + covS + 44;
            const maxW = W - tx - 72;
            const drawWrapped = (text, x, y, maxWidth, lineH, maxLines, font, color) => {
                ctx.font = font;
                ctx.fillStyle = color;
                const words = String(text || '').split(/\s+/);
                let line = '';
                let cy = y;
                let lines = 0;
                for (let i = 0; i < words.length; i++) {
                    const test = line ? (line + ' ' + words[i]) : words[i];
                    if (ctx.measureText(test).width > maxWidth && line) {
                        lines++;
                        if (lines >= maxLines) {
                            ctx.fillText(line + '…', x, cy);
                            return cy + lineH;
                        }
                        ctx.fillText(line, x, cy);
                        line = words[i];
                        cy += lineH;
                    } else {
                        line = test;
                    }
                }
                if (line) {
                    ctx.fillText(line, x, cy);
                    cy += lineH;
                }
                return cy;
            };

            let yPos = drawWrapped(payload.title || 'Без названия', tx, 148, maxW, 46, 2, '900 38px "Segoe UI", Inter, sans-serif', '#ffffff');
            yPos = drawWrapped(payload.artist || '', tx, yPos + 10, maxW, 30, 1, '600 23px "Segoe UI", Inter, sans-serif', 'rgba(255,255,255,0.78)');

            if (payload.lyric && String(payload.lyric).trim()) {
                ctx.fillStyle = 'rgba(29, 185, 84, 0.9)';
                ctx.fillRect(tx, yPos + 20, 4, 72);
                drawWrapped('«' + String(payload.lyric).trim() + '»', tx + 18, yPos + 46, maxW - 18, 28, 3, 'italic 600 20px "Segoe UI", Inter, sans-serif', 'rgba(255,255,255,0.92)');
            }

            // 5. Логотип SpotiRust внизу
            ctx.beginPath();
            ctx.arc(92, H - 64, 13, 0, Math.PI * 2);
            ctx.fillStyle = '#1db954';
            ctx.fill();
            ctx.font = '800 18px "Segoe UI", Inter, sans-serif';
            ctx.fillStyle = '#ffffff';
            ctx.fillText('SpotiRust', 114, H - 58);

            const dataUrl = canvas.toDataURL('image/png');
            const out = document.getElementById('sp-share-card-out');
            if (out) {
                out.value = dataUrl;
                out.dispatchEvent(new Event('input', { bubbles: true }));
            }
        } catch (e) {
            console.error('shareCard error', e);
        }
    }
};

window.__spCinemaPlayer = window.__spCinemaPlayer || (function() {
    let hlsInst = null;
    let activeVideo = null;
    let progressTimer = null;
    let loadWatchdog = null;
    let hudTimer = null;
    let hlsScriptPromise = null;
    let activeUrlForLog = '';
    const IS_IOS_C = /iPad|iPhone|iPod/.test(navigator.userAgent || '')
        || (navigator.platform === 'MacIntel' && (navigator.maxTouchPoints || 0) > 1);
    const HLS_CDNS = [
        'https://cdn.jsdelivr.net/npm/hls.js@1.5.15/dist/hls.min.js',
        'https://unpkg.com/hls.js@1.5.15/dist/hls.min.js',
        'https://cdnjs.cloudflare.com/ajax/libs/hls.js/1.5.15/hls.min.js'
    ];

    function loadScriptUrl(src, timeoutMs) {
        return new Promise((resolve) => {
            let done = false;
            const finish = (ok) => { if (!done) { done = true; resolve(ok); } };
            const s = document.createElement('script');
            s.src = src;
            s.async = true;
            const t = setTimeout(() => finish(false), timeoutMs || 4000);
            s.onload = () => { clearTimeout(t); finish(!!window.Hls); };
            s.onerror = () => { clearTimeout(t); finish(false); };
            document.head.appendChild(s);
        });
    }

    function loadHlsJs() {
        if (window.Hls) return Promise.resolve(window.Hls);
        if (hlsScriptPromise) return hlsScriptPromise;
        hlsScriptPromise = (async () => {
            for (const cdn of HLS_CDNS) {
                const ok = await loadScriptUrl(cdn, 4000);
                if (ok && window.Hls) return window.Hls;
            }
            return null;
        })();
        return hlsScriptPromise;
    }

    function dispatchHiddenInput(id, val) {
        const inp = document.getElementById(id);
        if (!inp) return;
        inp.value = String(val);
        inp.dispatchEvent(new Event('input', { bubbles: true }));
    }

    function clearWatchdog() {
        if (loadWatchdog) {
            clearTimeout(loadWatchdog);
            loadWatchdog = null;
        }
    }

    function armWatchdog(video, url, reasonPrefix) {
        clearWatchdog();
        loadWatchdog = setTimeout(() => {
            loadWatchdog = null;
            if (activeVideo !== video) return;
            if (video.readyState >= 2 && !video.error) return;
            const msg = (reasonPrefix || 'timeout_11s');
            try { console.warn('[Cinema] provider=player url=' + url + ' status=' + msg); } catch (_) {}
            dispatchHiddenInput('sp-cinema-stream-error', msg + '|' + Date.now());
        }, 11500);
    }

    function bumpHud(pausedNow) {
        const ov = document.querySelector('.cinema-player-overlay');
        if (!ov) return;
        ov.classList.add('hud-visible');
        ov.classList.toggle('is-paused', !!pausedNow);
        if (hudTimer) { clearTimeout(hudTimer); hudTimer = null; }
        if (!pausedNow) {
            hudTimer = setTimeout(() => {
                hudTimer = null;
                const el = document.querySelector('.cinema-player-overlay');
                if (el && activeVideo && !activeVideo.paused) {
                    el.classList.remove('hud-visible');
                }
            }, 3200);
        }
    }

    function reportProgress(v) {
        if (!v || !isFinite(v.currentTime) || v.currentTime < 2) return;
        const dur = (isFinite(v.duration) && v.duration > 0) ? v.duration : 0;
        dispatchHiddenInput('sp-cinema-progress-input', v.currentTime.toFixed(1) + '|' + dur.toFixed(1));
    }

    function formatHeightLabel(h, idx) {
        if (h >= 2160) return '2160p (4K)';
        if (h >= 1440) return '1440p';
        if (h >= 1080) return '1080p';
        if (h >= 720) return '720p';
        if (h >= 480) return '480p';
        if (h > 0) return h + 'p';
        return 'Качество ' + (idx + 1);
    }

    function reportHlsLevels(levels) {
        try {
            const raw = (levels || []).map((l, idx) => {
                const h = Number(l && l.height) || 0;
                const br = Number(l && l.bitrate) || 0;
                return { idx, h, br, label: formatHeightLabel(h, idx) };
            });
            const byHeight = new Map();
            for (const item of raw) {
                const key = item.h > 0 ? ('h' + item.h) : ('i' + item.idx);
                const prev = byHeight.get(key);
                if (!prev || item.br > prev.br) {
                    byHeight.set(key, item);
                }
            }
            const sorted = Array.from(byHeight.values()).sort((a, b) => (b.h - a.h) || (b.br - a.br));
            const mapped = sorted.map((x) => [x.idx, x.label]);
            dispatchHiddenInput('sp-cinema-hls-levels', JSON.stringify(mapped));
        } catch (_) {}
    }

    function reportHlsAudioTracks(tracks, activeIdx) {
        try {
            const mapped = (tracks || []).map((t, idx) => {
                const label = String((t && (t.name || t.lang)) || ('Дорожка ' + (idx + 1)));
                const lang = String((t && t.lang) || '');
                return [idx, label, lang];
            });
            dispatchHiddenInput('sp-cinema-hls-audio', JSON.stringify({
                active: (typeof activeIdx === 'number') ? activeIdx : 0,
                tracks: mapped
            }));
        } catch (_) {}
    }

    function applySubtitleSelection(v, idx) {
        if (!v || !v.textTracks) return;
        const target = Number(idx);
        for (let i = 0; i < v.textTracks.length; i++) {
            try { v.textTracks[i].mode = (i === target) ? 'showing' : 'disabled'; } catch (_) {}
        }
    }

    function cleanupHls() {
        clearWatchdog();
        if (progressTimer) {
            clearInterval(progressTimer);
            progressTimer = null;
        }
        if (hlsInst) {
            try { hlsInst.destroy(); } catch (_) {}
            hlsInst = null;
        }
    }

    function attachSource(video, url, isHls, seekSec, autoPlayFlag, defaultSubIdx) {
        cleanupHls();
        if (!video || !url) return;
        activeVideo = video;
        activeUrlForLog = url;
        const startAt = (isFinite(Number(seekSec)) && Number(seekSec) > 1.5) ? Number(seekSec) : 0;
        const shouldPlay = (autoPlayFlag !== false);
        const subIdx = (typeof defaultSubIdx === 'number') ? defaultSubIdx : -1;

        dispatchHiddenInput('sp-cinema-hls-levels', '');
        dispatchHiddenInput('sp-cinema-hls-active-info', '');
        dispatchHiddenInput('sp-cinema-hls-audio', '');
        bumpHud(true);

        // Всегда ставим музыкальный плеер на паузу (`userPaused = true`), не сбрасывая очередь
        try { window.__spDeck?.pause(); } catch (_) {}
        try { video.removeAttribute('disablepictureinpicture'); video.disablePictureInPicture = false; } catch (_) {}
        try { console.log('[Cinema] provider=player url=' + url + ' status=loading isHls=' + (!!isHls)); } catch (_) {}

        let seekApplied = false;
        const applyStartAndPlay = () => {
            clearWatchdog();
            if (!seekApplied && startAt > 1.5) {
                seekApplied = true;
                try {
                    if (!isFinite(video.duration) || startAt < video.duration - 2) {
                        video.currentTime = startAt;
                    }
                } catch (_) {}
            }
            if (subIdx >= 0) {
                setTimeout(() => applySubtitleSelection(video, subIdx), 80);
            }
            if (shouldPlay) {
                try {
                    const pr = video.play();
                    if (pr && pr.catch) pr.catch(() => {});
                } catch (_) {}
            }
        };

        video.onplaying = () => {
            clearWatchdog();
            bumpHud(false);
            try { console.log('[Cinema] provider=player url=' + activeUrlForLog + ' status=playing'); } catch (_) {}
        };
        video.onloadeddata = () => clearWatchdog();
        video.onplay = () => {
            try {
                if (window.__spDeck && window.__spDeck.isPlaying && window.__spDeck.isPlaying()) {
                    window.__spDeck.pause();
                }
            } catch (_) {}
        };
        video.onpause = () => {
            bumpHud(true);
            reportProgress(video);
        };
        video.onerror = () => {
            if (activeVideo !== video) return;
            clearWatchdog();
            const code = (video.error && video.error.code) ? video.error.code : 0;
            try { console.warn('[Cinema] provider=video url=' + activeUrlForLog + ' status=media_err_' + code); } catch (_) {}
            dispatchHiddenInput('sp-cinema-stream-error', 'media_err_' + code + '|' + Date.now());
        };
        progressTimer = setInterval(() => {
            if (activeVideo && !activeVideo.paused && !activeVideo.ended) {
                reportProgress(activeVideo);
            }
        }, 5000);

        armWatchdog(video, url, 'timeout_11s');

        const wantsHls = !!isHls || /\.m3u8(\?|$)/i.test(url);
        const nativeHls = !!(video.canPlayType && video.canPlayType('application/vnd.apple.mpegurl'));

        if (wantsHls && !IS_IOS_C && !nativeHls) {
            loadHlsJs().then((HlsLib) => {
                if (activeVideo !== video) return;
                if (HlsLib && HlsLib.isSupported()) {
                    const hls = new HlsLib({ enableWorker: true, lowLatencyMode: false, startLevel: -1 });
                    hlsInst = hls;
                    hls.loadSource(url);
                    hls.attachMedia(video);
                    hls.on(HlsLib.Events.MANIFEST_PARSED, (_ev, data) => {
                        const lvls = (data && data.levels) || hls.levels || [];
                        reportHlsLevels(lvls);
                        const aTracks = hls.audioTracks || [];
                        if (aTracks.length > 0) {
                            const ruIdx = aTracks.findIndex((t) => {
                                const l = String((t && t.lang) || '').toLowerCase();
                                const n = String((t && t.name) || '').toLowerCase();
                                return l.startsWith('ru') || n.includes('rus') || n.includes('рус') || n.includes('дубл');
                            });
                            if (ruIdx >= 0) {
                                try { hls.audioTrack = ruIdx; } catch (_) {}
                            }
                            reportHlsAudioTracks(aTracks, ruIdx >= 0 ? ruIdx : hls.audioTrack);
                        }
                        applyStartAndPlay();
                    });
                    hls.on(HlsLib.Events.LEVEL_SWITCHED, (_ev, data) => {
                        const idx = data && typeof data.level === 'number' ? data.level : -1;
                        const lvl = (hls.levels && idx >= 0) ? hls.levels[idx] : null;
                        if (lvl && lvl.height) {
                            dispatchHiddenInput('sp-cinema-hls-active-info', formatHeightLabel(lvl.height, idx));
                        }
                    });
                    hls.on(HlsLib.Events.AUDIO_TRACKS_UPDATED, () => {
                        if (hls.audioTracks && hls.audioTracks.length > 0) {
                            reportHlsAudioTracks(hls.audioTracks, hls.audioTrack);
                        }
                    });
                    hls.on(HlsLib.Events.ERROR, (_ev, data) => {
                        if (data && data.fatal) {
                            clearWatchdog();
                            const det = String(data.details || data.type || 'hls_fatal');
                            try { console.warn('[Cinema] provider=hls.js url=' + activeUrlForLog + ' status=' + det); } catch (_) {}
                            dispatchHiddenInput('sp-cinema-stream-error', 'hls_' + det + '|' + Date.now());
                        }
                    });
                } else {
                    clearWatchdog();
                    try { console.warn('[Cinema] provider=hls.js url=' + url + ' status=hls_unavailable'); } catch (_) {}
                    dispatchHiddenInput('sp-cinema-stream-error', 'hls_unavailable|' + Date.now());
                }
            });
        } else {
            video.src = url;
            video.load();
            video.addEventListener('loadedmetadata', applyStartAndPlay, { once: true });
            video.addEventListener('canplay', () => {
                clearWatchdog();
                if (!seekApplied && startAt > 1.5) applyStartAndPlay();
            }, { once: true });
        }
    }

    return {
        attach(elId, url, isHls, seekSec, defaultSubIdx) {
            const v = document.getElementById(elId || 'sp-cinema-video');
            if (!v) return;
            attachSource(v, String(url || ''), !!isHls, seekSec || 0, true, (typeof defaultSubIdx === 'number') ? defaultSubIdx : -1);
        },
        switchSource(url, isHls, defaultSubIdx) {
            const v = activeVideo || document.getElementById('sp-cinema-video');
            if (!v) return;
            const curPos = isFinite(v.currentTime) ? v.currentTime : 0;
            const shouldPlay = !v.paused;
            attachSource(v, String(url || ''), !!isHls, curPos, shouldPlay, (typeof defaultSubIdx === 'number') ? defaultSubIdx : -1);
        },
        pokeHud() {
            bumpHud(activeVideo ? !!activeVideo.paused : true);
        },
        setHlsLevel(idx) {
            if (hlsInst) {
                const target = Number(idx);
                try {
                    hlsInst.currentLevel = target;
                    hlsInst.nextLevel = target;
                } catch (_) {}
            }
        },
        setAudioTrack(idx) {
            if (hlsInst && hlsInst.audioTracks && hlsInst.audioTracks.length > idx) {
                try { hlsInst.audioTrack = Number(idx); } catch (_) {}
            }
        },
        setSubtitleTrack(idx) {
            const v = activeVideo || document.getElementById('sp-cinema-video');
            applySubtitleSelection(v, idx);
        },
        requestPip(isIframe) {
            if (isIframe) {
                const fr = document.getElementById('sp-cinema-iframe') || document.querySelector('.cinema-iframe-el');
                try {
                    if (fr && fr.contentWindow) {
                        fr.contentWindow.postMessage('spotirust-enter-pip', '*');
                    }
                } catch (_) {}
                return;
            }
            const v = activeVideo || document.getElementById('sp-cinema-video');
            if (!v) return;
            try { v.removeAttribute('disablepictureinpicture'); v.disablePictureInPicture = false; } catch (_) {}
            try {
                if (typeof v.webkitSupportsPresentationMode === 'function' &&
                    v.webkitSupportsPresentationMode('picture-in-picture') &&
                    typeof v.webkitSetPresentationMode === 'function') {
                    v.webkitSetPresentationMode(
                        v.webkitPresentationMode === 'picture-in-picture' ? 'inline' : 'picture-in-picture'
                    );
                    return;
                }
            } catch (_) {}
            try {
                if (document.pictureInPictureElement && typeof document.exitPictureInPicture === 'function') {
                    document.exitPictureInPicture().catch(() => {});
                    return;
                }
                if (typeof v.requestPictureInPicture === 'function') {
                    v.requestPictureInPicture().catch(() => {});
                    return;
                }
            } catch (_) {}
            if (IS_IOS_C && activeUrlForLog) {
                try {
                    if (window.webkit && window.webkit.messageHandlers && window.webkit.messageHandlers.spBridge) {
                        const pos = isFinite(v.currentTime) ? v.currentTime : 0;
                        try { v.pause(); } catch (_) {}
                        window.webkit.messageHandlers.spBridge.postMessage({
                            type: 'cinemaNativePip',
                            url: String(activeUrlForLog),
                            pos: pos
                        });
                        return;
                    }
                } catch (_) {}
            }
            try {
                if (typeof v.webkitEnterFullscreen === 'function') {
                    v.webkitEnterFullscreen();
                }
            } catch (_) {}
        },
        detach() {
            if (hudTimer) { clearTimeout(hudTimer); hudTimer = null; }
            if (IS_IOS_C) {
                try {
                    if (window.webkit && window.webkit.messageHandlers && window.webkit.messageHandlers.spBridge) {
                        window.webkit.messageHandlers.spBridge.postMessage({ type: 'cinemaNativePipStop' });
                    }
                } catch (_) {}
            }
            if (activeVideo) {
                reportProgress(activeVideo);
                try {
                    activeVideo.onerror = null;
                    activeVideo.onplaying = null;
                    activeVideo.onpause = null;
                    activeVideo.pause();
                    activeVideo.removeAttribute('src');
                    activeVideo.load();
                } catch (_) {}
                activeVideo = null;
            }
            cleanupHls();
        }
    };
})();

if (!window.__spEscFsBound) {
    window.__spEscFsBound = true;
    document.addEventListener('keydown', (e) => {
        const t = e.target;
        const tag = t ? String(t.tagName || '').toUpperCase() : '';
        const isTyping = tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT' || !!(t && t.isContentEditable);
        if (e.key === 'Escape') {
            const cinemaClose = document.getElementById('sp-cinema-close-trigger');
            if (cinemaClose) {
                e.preventDefault();
                cinemaClose.click();
                return;
            }
            const btn = document.getElementById('sp-exit-lyrics-fs');
            if (btn) btn.click();
            return;
        }
        if ((e.code === 'Space' || e.key === ' ') && !isTyping && !e.ctrlKey && !e.altKey && !e.metaKey) {
            const cv = document.getElementById('sp-cinema-video');
            if (cv) {
                if (tag !== 'BUTTON' && tag !== 'A' && tag !== 'VIDEO') {
                    e.preventDefault();
                    if (cv.paused) { cv.play().catch(() => {}); } else { cv.pause(); }
                }
                return;
            }
            // В iframe-режиме плеера «Кино» Space не должен случайно возобновлять фоновую музыку!
            if (document.getElementById('sp-cinema-close-trigger')) {
                return;
            }
            // Если фокус на обычной кнопке/ссылке — не перехватываем, а в полях ввода Space всегда печатает пробел!
            if (tag !== 'BUTTON' && tag !== 'A') {
                e.preventDefault();
                window.__spDeck?.toggle();
            }
        }
    });
}
"#
        );

        // Инициализация сохранённых параметров аудиодвижка, темы, Discord RPC и Windows SMTC
        let init_cf = *state.crossfade_secs.read();
        let init_gl = if *state.gapless_enabled.read() { "true" } else { "false" };
        let init_vol = *state.volume_pct.read();
        let _ = document::eval(&format!(
            "window.__spDeck?.setCrossfade({init_cf}); window.__spDeck?.setGapless({init_gl}); window.__spDeck?.setVolume({init_vol});"
        ));
        state.apply_dsp_to_js();
        let init_theme = { state.ui_theme.read().clone() };
        if let Ok(t_json) = serde_json::to_string(&init_theme) {
            let _ = document::eval(&format!("window.__spDeck?.setUiTheme({t_json}, '')"));
        }
        let init_vmode = { state.visualizer_mode.read().clone() };
        if let Ok(vm_json) = serde_json::to_string(&init_vmode) {
            let _ = document::eval(&format!("window.__spViz?.setMode({vm_json})"));
        }

        discord_rpc::init(*state.discord_rpc_enabled.read());
        media_controls::init();
        desktop_tray::init_tray_and_hotkeys(state.current_hotkey_bindings());

        // Фоновое обновление удалённого списка провайдеров «Кино» при старте приложения
        {
            let providers_url = state.cinema_providers_url.read().clone();
            webview_guard::install_windows_webview2_guard();
            spawn(async move {
                let _ = cinema::resolver::refresh_remote_providers(&providers_url).await;
            });
        }
        if *state.local_files_enabled.read() && !state.local_files_dirs.read().is_empty() {
            state.rescan_local_files();
        }

        // Фоновый цикл (120 мс): медиа-клавиши iOS/Windows SMTC + System Tray + Глобальные хоткеи + таймер сна
        spawn_forever(async move {
            let mut sleep_sig = state.sleep_timer;
            let mut rem_sig = state.sleep_remaining_secs;
            let mut playing_sig = state.is_playing;
            loop {
                tokio::time::sleep(std::time::Duration::from_millis(120)).await;

                for act in desktop_tray::poll_tray_actions() {
                    match act {
                        desktop_tray::TrayAction::ShowWindow => {
                            #[cfg(feature = "desktop")]
                            {
                                let win = dioxus::desktop::window();
                                win.set_visible(true);
                                win.set_minimized(false);
                                win.set_focus();
                            }
                        }
                        desktop_tray::TrayAction::TogglePlay => state.toggle_play(),
                        desktop_tray::TrayAction::NextTrack => state.play_next_track(),
                        desktop_tray::TrayAction::PrevTrack => state.play_prev_track(),
                        desktop_tray::TrayAction::QuitApp => {
                            discord_rpc::clear();
                            media_controls::set_stopped();
                            std::process::exit(0);
                        }
                    }
                }

                for hk in desktop_tray::poll_hotkey_actions() {
                    match hk {
                        desktop_tray::HotkeyAction::PlayPause => state.toggle_play(),
                        desktop_tray::HotkeyAction::Next => state.play_next_track(),
                        desktop_tray::HotkeyAction::Prev => state.play_prev_track(),
                        desktop_tray::HotkeyAction::Like => {
                            if let Some(tr) = state.current_track.read().clone() {
                                state.toggle_like(tr);
                            }
                        }
                        desktop_tray::HotkeyAction::VolUp => {
                            let cur_v = *state.volume_pct.read();
                            state.set_volume((cur_v + 5).min(100));
                        }
                        desktop_tray::HotkeyAction::VolDown => {
                            let cur_v = *state.volume_pct.read();
                            state.set_volume(cur_v.saturating_sub(5));
                        }
                    }
                }

                for ev in media_controls::poll_events() {
                    match ev {
                        media_controls::MediaKeyEvent::Play => {
                            #[cfg(target_os = "ios")]
                            {
                                let mut p = state.is_playing;
                                p.set(true);
                                ios_audio_engine::resume();
                                let _ = document::eval("window.__spDeck?.syncNativePlayState?.(true)");
                            }
                            #[cfg(not(target_os = "ios"))]
                            {
                                let _ = document::eval("window.__spDeck?.play()");
                            }
                        }
                        media_controls::MediaKeyEvent::Pause | media_controls::MediaKeyEvent::Stop => {
                            #[cfg(target_os = "ios")]
                            {
                                let mut p = state.is_playing;
                                let mut l = state.is_loading_track;
                                p.set(false);
                                l.set(false);
                                ios_audio_engine::pause();
                                let _ = document::eval("window.__spDeck?.syncNativePlayState?.(false)");
                            }
                            #[cfg(not(target_os = "ios"))]
                            {
                                let _ = document::eval("window.__spDeck?.pause()");
                            }
                        }
                        media_controls::MediaKeyEvent::OsInterruptPause => {
                            #[cfg(target_os = "ios")]
                            {
                                let mut p = state.is_playing;
                                p.set(false);
                                ios_audio_engine::sync_external_pause_state(true);
                                let _ = document::eval("window.__spDeck?.syncNativePlayState?.(false)");
                            }
                            #[cfg(not(target_os = "ios"))]
                            {
                                let _ = document::eval("window.__spDeck?.osInterruptPause()");
                            }
                        }
                        media_controls::MediaKeyEvent::OsInterruptResume => {
                            #[cfg(target_os = "ios")]
                            {
                                let mut p = state.is_playing;
                                p.set(true);
                                ios_audio_engine::sync_external_pause_state(false);
                                let _ = document::eval("window.__spDeck?.syncNativePlayState?.(true)");
                            }
                            #[cfg(not(target_os = "ios"))]
                            {
                                let _ = document::eval("window.__spDeck?.osInterruptResume()");
                            }
                        }
                        media_controls::MediaKeyEvent::AppDidBecomeActive => {
                            spawn_forever(async move {
                                if let Ok(port) = audio_source::ensure_proxy_server_alive().await {
                                    #[cfg(not(target_os = "ios"))]
                                    let _ = document::eval(&format!(
                                        "window.__spDeck?.updateLocalProxyPort?.({port})"
                                    ));
                                    #[cfg(target_os = "ios")]
                                    let _ = port;
                                }
                            });
                        }
                        media_controls::MediaKeyEvent::AvTime { gen, cur_sec, dur_sec } => {
                            let cur_gen = { *state.play_gen.read() };
                            if gen == cur_gen {
                                let is_pl = if *state.is_playing.read() { "true" } else { "false" };
                                let _ = document::eval(&format!(
                                    "window.__spDeck?.syncNativeProgress?.({cur_sec:.2}, {dur_sec:.2}, {is_pl})"
                                ));
                            }
                        }
                        media_controls::MediaKeyEvent::AvPlaying(ev_gen) => {
                            let cur_gen = { *state.play_gen.read() };
                            if ev_gen > 0 && ev_gen == cur_gen {
                                let mut p = state.is_playing;
                                let mut l = state.is_loading_track;
                                p.set(true);
                                l.set(false);
                                let _ = document::eval("window.__spDeck?.syncNativePlayState?.(true)");
                            }
                        }
                        media_controls::MediaKeyEvent::AvWaiting(ev_gen) => {
                            let cur_gen = { *state.play_gen.read() };
                            if ev_gen > 0 && ev_gen == cur_gen && !*state.is_playing.read() {
                                let mut l = state.is_loading_track;
                                l.set(true);
                            }
                        }
                        media_controls::MediaKeyEvent::AvPaused { gen: ev_gen, user_paused } => {
                            let cur_gen = { *state.play_gen.read() };
                            if ev_gen > 0 && ev_gen == cur_gen {
                                let mut p = state.is_playing;
                                p.set(false);
                                if user_paused {
                                    let mut l = state.is_loading_track;
                                    l.set(false);
                                }
                                let _ = document::eval("window.__spDeck?.syncNativePlayState?.(false)");
                            }
                        }
                        media_controls::MediaKeyEvent::AvGaplessAdvanced { gen: next_gen, track_id } => {
                            state.on_native_gapless_advance(next_gen, track_id);
                        }
                        media_controls::MediaKeyEvent::AvTrackEnded { gen: ev_gen, track_id: _ } => {
                            let cur_gen = { *state.play_gen.read() };
                            if ev_gen == 0 || ev_gen == cur_gen {
                                state.on_track_ended();
                            }
                        }
                        media_controls::MediaKeyEvent::AvError { gen: ev_gen, message } => {
                            state.on_native_av_error(ev_gen, message);
                        }
                        media_controls::MediaKeyEvent::DeckPlaying(ev_gen) => {
                            let cur_gen = { *state.play_gen.read() };
                            if ev_gen > 0 && ev_gen == cur_gen {
                                let mut p = state.is_playing;
                                let mut l = state.is_loading_track;
                                p.set(true);
                                l.set(false);
                            }
                        }
                        media_controls::MediaKeyEvent::DeckPaused(ev_gen) => {
                            let cur_gen = { *state.play_gen.read() };
                            if ev_gen > 0 && ev_gen == cur_gen {
                                let mut p = state.is_playing;
                                let mut l = state.is_loading_track;
                                p.set(false);
                                l.set(false);
                            }
                        }
                        media_controls::MediaKeyEvent::Toggle => {
                            state.toggle_play();
                        }
                        media_controls::MediaKeyEvent::Next => {
                            state.play_next_from_lock_screen();
                        }
                        media_controls::MediaKeyEvent::Previous => {
                            state.play_prev_from_lock_screen();
                        }
                        media_controls::MediaKeyEvent::SeekTo(sec) => {
                            state.seek_to_sec(sec, None);
                        }
                    }
                }

                #[cfg(target_os = "ios")]
                for aev in ios_audio_engine::poll_events() {
                    match aev {
                        ios_audio_engine::EngineEvent::Time { gen, cur_sec, dur_sec } => {
                            let cur_gen = { *state.play_gen.read() };
                            if gen == cur_gen {
                                let is_pl = if *state.is_playing.read() { "true" } else { "false" };
                                let _ = document::eval(&format!(
                                    "window.__spDeck?.syncNativeProgress?.({cur_sec:.2}, {dur_sec:.2}, {is_pl})"
                                ));
                            }
                        }
                        ios_audio_engine::EngineEvent::Playing(ev_gen) => {
                            let cur_gen = { *state.play_gen.read() };
                            if ev_gen > 0 && ev_gen == cur_gen {
                                let mut p = state.is_playing;
                                let mut l = state.is_loading_track;
                                p.set(true);
                                l.set(false);
                                let _ = document::eval("window.__spDeck?.syncNativePlayState?.(true)");
                            }
                        }
                        ios_audio_engine::EngineEvent::Paused { gen: ev_gen, user_paused } => {
                            let cur_gen = { *state.play_gen.read() };
                            if ev_gen > 0 && ev_gen == cur_gen {
                                let mut p = state.is_playing;
                                p.set(false);
                                if user_paused {
                                    let mut l = state.is_loading_track;
                                    l.set(false);
                                }
                                let _ = document::eval("window.__spDeck?.syncNativePlayState?.(false)");
                            }
                        }
                        ios_audio_engine::EngineEvent::CrossfadeAdvanced { next_gen, track_id } => {
                            state.on_native_gapless_advance(next_gen, track_id);
                        }
                        ios_audio_engine::EngineEvent::TrackEnded { gen: ev_gen, track_id: _ } => {
                            let cur_gen = { *state.play_gen.read() };
                            if ev_gen == 0 || ev_gen == cur_gen {
                                state.on_track_ended();
                            }
                        }
                        ios_audio_engine::EngineEvent::Error { gen: ev_gen, message } => {
                            state.on_native_av_error(ev_gen, message);
                        }
                    }
                }

                while let Some(wcmd) = ios_widget::poll_command() {
                    match wcmd.as_str() {
                        "playpause" => state.toggle_play(),
                        "next" => state.play_next_track(),
                        "prev" => state.play_prev_track(),
                        "open" => {
                            if state.current_track.read().is_some() {
                                let mut mnp = state.show_mobile_now_playing;
                                mnp.set(true);
                            }
                        }
                        other => {
                            if let Some(idx_s) = other.strip_prefix("recent:") {
                                if let Ok(idx) = idx_s.parse::<usize>() {
                                    state.open_recent_by_index(idx);
                                }
                            }
                        }
                    }
                }

                let sleep_mode = *sleep_sig.read();
                if let SleepTimerMode::UntilUnix(deadline) = sleep_mode {
                    let now = now_unix_secs();
                    if now >= deadline {
                        sleep_sig.set(SleepTimerMode::Off);
                        rem_sig.set(0);
                        playing_sig.set(false);
                        #[cfg(target_os = "ios")]
                        state.pause_audio();
                        #[cfg(not(target_os = "ios"))]
                        let _ = document::eval("window.__spDeck?.sleepFadeOutAndPause()");
                        state.sync_external_presence(0.0);
                        state.show_toast("Таймер сна: плавная остановка воспроизведения", false);
                    } else {
                        let left = deadline - now;
                        if *rem_sig.read() != left {
                            rem_sig.set(left);
                        }
                    }
                }
            }
        });

        spawn_forever(async move {
            audio_source::prewarm_audio_engines().await;
        });

        let boot_provider = *state.active_provider.read();
        state.restore_provider_session(boot_provider, true);

        let mut available_update = state.available_update;
        let mut update_status = state.update_status;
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

    let start_pkce_login = move |_| {
        let mut show_login_modal = state.show_login_modal;
        let mut is_err = state.is_err;
        let mut status = state.status;
        let mut token = state.token;
        let mut ap = state.active_provider;
        let cid = state.client_id_input.read().clone();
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
                    ap.set(ActiveProvider::Spotify);
                    state.persist_config();
                    let sess = library::Session::OAuth(sess);
                    token.set(Some(sess.clone()));
                    state.sync_all(sess);
                }
                Err(e) => {
                    is_err.set(true);
                    status.set(e);
                }
            }
        });
    };

    let mut web_login_busy = use_signal(|| false);
    let start_web_auto_login = move |_| {
        if *web_login_busy.read() {
            return;
        }
        web_login_busy.set(true);
        let mut show_login_modal = state.show_login_modal;
        let mut is_err = state.is_err;
        let mut status = state.status;
        let mut token = state.token;
        let mut user_name = state.user_name;
        let mut spdc_sig = state.spdc_input;
        let mut ap = state.active_provider;
        is_err.set(false);
        status.set("Открываю сайт Spotify для автоматического входа...".into());
        spawn(async move {
            let res = webapi::connect_auto_with_status(|msg| status.set(msg)).await;
            web_login_busy.set(false);
            match res {
                Ok((sess, name)) => {
                    ap.set(ActiveProvider::Spotify);
                    state.persist_config();
                    spdc_sig.set(sess.sp_dc.clone());
                    user_name.set(Some(name));
                    let sess = library::Session::Web(sess);
                    token.set(Some(sess.clone()));
                    show_login_modal.set(false);
                    state.sync_all(sess);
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
        let mut show_login_modal = state.show_login_modal;
        let mut is_err = state.is_err;
        let mut status = state.status;
        let mut token = state.token;
        let mut user_name = state.user_name;
        let mut ap = state.active_provider;
        let raw = state.spdc_input.read().clone();
        if raw.trim().is_empty() {
            is_err.set(true);
            status.set("Вставь значение cookie sp_dc (или нажми «Войти через Spotify»).".into());
            return;
        }
        show_login_modal.set(false);
        is_err.set(false);
        status.set("Проверяю сессию Spotify...".into());
        spawn(async move {
            match webapi::connect_with_sp_dc(&raw).await {
                Ok((sess, name)) => {
                    ap.set(ActiveProvider::Spotify);
                    state.persist_config();
                    user_name.set(Some(name));
                    let sess = library::Session::Web(sess);
                    token.set(Some(sess.clone()));
                    state.sync_all(sess);
                }
                Err(e) => {
                    is_err.set(true);
                    status.set(e);
                    show_login_modal.set(true);
                }
            }
        });
    };

    let mut yandex_login_busy = use_signal(|| false);
    let start_yandex_auto_login = move |_| {
        if *yandex_login_busy.read() {
            return;
        }
        yandex_login_busy.set(true);
        let mut show_login_modal = state.show_login_modal;
        let mut is_err = state.is_err;
        let mut status = state.status;
        let mut token = state.token;
        let mut user_name = state.user_name;
        let mut ap = state.active_provider;
        let mut ym_inp = state.yandex_token_input;
        is_err.set(false);
        status.set("Открываю окно входа Яндекс Музыки...".into());
        spawn(async move {
            let res = yandex::connect_auto_with_status(|msg| status.set(msg)).await;
            yandex_login_busy.set(false);
            match res {
                Ok(sess) => {
                    ap.set(ActiveProvider::Yandex);
                    state.persist_config();
                    ym_inp.set(String::new());
                    user_name.set(Some(sess.display_name.clone()));
                    let sess = library::Session::Yandex(sess);
                    token.set(Some(sess.clone()));
                    show_login_modal.set(false);
                    state.sync_all(sess);
                }
                Err(e) => {
                    is_err.set(true);
                    status.set(e);
                    show_login_modal.set(true);
                }
            }
        });
    };

    let connect_yandex_token = move |_| {
        let mut show_login_modal = state.show_login_modal;
        let mut is_err = state.is_err;
        let mut status = state.status;
        let mut token = state.token;
        let mut user_name = state.user_name;
        let mut ap = state.active_provider;
        let raw = state.yandex_token_input.read().clone();
        if raw.trim().is_empty() {
            is_err.set(true);
            status.set("Вставь OAuth-токен Яндекс Музыки (или нажми «Войти через Яндекс Музыку»).".into());
            return;
        }
        show_login_modal.set(false);
        is_err.set(false);
        status.set("Проверяю аккаунт Яндекс Музыки...".into());
        spawn(async move {
            match yandex::connect_with_token(&raw).await {
                Ok(sess) => {
                    ap.set(ActiveProvider::Yandex);
                    state.persist_config();
                    user_name.set(Some(sess.display_name.clone()));
                    let sess = library::Session::Yandex(sess);
                    token.set(Some(sess.clone()));
                    state.sync_all(sess);
                }
                Err(e) => {
                    is_err.set(true);
                    status.set(e);
                    show_login_modal.set(true);
                }
            }
        });
    };

    let mut show_login_modal = state.show_login_modal;
    let mut show_update_modal = state.show_update_modal;
    let mut spdc_input = state.spdc_input;
    let mut yandex_token_input = state.yandex_token_input;
    let mut client_id_input = state.client_id_input;
    let mut update_repo_input = state.update_repo_input;
    let mut auto_check_updates = state.auto_check_updates;
    let mut context_menu = state.context_menu;
    let modal_provider = *state.active_provider.read();

    let cur_page = state.current_page();
    let is_cinema = cur_page == Page::Cinema;
    let is_cinema_player = *state.cinema_player_open.read();
    let cur_theme = state.ui_theme.read().clone();
    let bg_clip_on = *state.bg_clip_ui_enabled.read();
    let ui_trans = (*state.ui_transparency_pct.read()).min(85);
    let is_lyrics_fs = *state.lyrics_fullscreen.read() && cur_page == Page::Lyrics;
    let cur_track_bg = state.current_track.read().clone();
    let global_clip_url = state
        .current_clip
        .read()
        .as_ref()
        .and_then(|c| c.stream_url.clone());

    let glass_active = bg_clip_on && ui_trans > 0 && !is_cinema;
    let surface_alpha: f32 = if glass_active {
        ((100 - ui_trans) as f32 / 100.0).clamp(0.15, 1.0)
    } else {
        1.0
    };
    let blur_px: f32 = if glass_active {
        6.0 + (ui_trans as f32) * 0.22
    } else {
        0.0
    };
    let mut shell_class = String::from("shell");
    if glass_active {
        shell_class.push_str(" glass-ui");
    }
    if is_lyrics_fs {
        shell_class.push_str(" lyrics-fs");
    }
    if is_cinema {
        shell_class.push_str(" cinema-mode");
    }
    if is_cinema_player {
        shell_class.push_str(" cinema-player-open");
    }

    rsx! {
        document::Meta {
            name: "viewport",
            content: "width=device-width, initial-scale=1.0, maximum-scale=1.0, user-scalable=no, viewport-fit=cover",
        }
        style { "{STYLE}" }
        div {
            class: "{shell_class}",
            "data-theme": "{cur_theme}",
            style: "--ui-surface-alpha: {surface_alpha:.2}; --ui-backdrop-blur: {blur_px:.0}px;",
            // ГЛОБАЛЬНЫЙ ФОН-КЛИП (ИЛИ АНИМИРОВАННАЯ РАЗМЫТАЯ ОБЛОЖКА) ПОД ВСЕМ ИНТЕРФЕЙСОМ
            if bg_clip_on {
                if let Some(ref tr_bg) = cur_track_bg {
                    div { class: "global-bg-stage",
                        if let Some(ref vid_url) = global_clip_url {
                            video {
                                id: "sp-global-bg-video",
                                class: "global-bg-video sp-sync-clip-video",
                                src: "{vid_url}",
                                autoplay: true,
                                muted: true,
                                r#loop: true,
                                playsinline: true,
                                "webkit-playsinline": "true",
                            }
                        } else if !tr_bg.cover_url.is_empty() {
                            div {
                                class: "global-bg-cover-fallback",
                                style: "background-image: url('{tr_bg.cover_url}');",
                            }
                        }
                        div { class: "global-bg-scrim" }
                    }
                }
            }

            // 1. ВЕРХНЯЯ ПАНЕЛЬ (64px) — полностью скрыта при открытом видеоплеере «Кино»
            if !is_cinema_player {
                Topbar {}
            }

            // 2. 3-КОЛОНОЧНОЕ РАБОЧЕЕ ПРОСТРАНСТВО (gap 8px на #000000)
            div { class: "workspace",
                Sidebar {}

                div { class: "center-col",
                    match cur_page {
                        Page::Home => rsx! { HomeView {} },
                        Page::Search => rsx! { SearchView {} },
                        Page::Library => rsx! { MobileLibraryView {} },
                        Page::Cinema => rsx! { CinemaView {} },
                        Page::Playlist => rsx! { PlaylistView {} },
                        Page::Artist => rsx! { ArtistView {} },
                        Page::Album => rsx! { AlbumView {} },
                        Page::Lyrics => rsx! { LyricsView {} },
                        Page::Settings => rsx! { SettingsView {} },
                        Page::Stats => rsx! { StatsView {} },
                    }
                }

                if !is_cinema {
                    RightPanel {}
                }
            }

            // ВСПЛЫВАЮЩИЙ ТОСТ (без зелёных отладочных баннеров над контентом!)
            if !state.status.read().is_empty() {
                div {
                    class: if *state.is_err.read() { "sp-toast err" } else { "sp-toast info" },
                    "{state.status}"
                }
            }

            // 3. НИЖНЯЯ ПАНЕЛЬ ПЛЕЕРА (80px, десктоп) + МОБИЛЬНЫЙ ХРОМ (< 900px)
            // Во вкладке «Кино» нижний музыкальный плеер полностью скрывается, отдавая всю высоту контенту.
            if !is_cinema {
                PlayerBar {}
            }
            MobileChrome {}

            // КОНТЕКСТНОЕ МЕНЮ ТРЕКА (... и ПКМ)
            {
                let ctx_opt = { context_menu.read().clone() };
                if let Some(ctx) = ctx_opt {
                    let left = ctx.x.clamp(12.0, 1140.0);
                    let top = ctx.y.clamp(12.0, 520.0);
                    let liked = state.is_liked(&ctx.track.id);
                    let cached = state.is_track_cached(&ctx.track.id);
                    let tr_next = ctx.track.clone();
                    let tr_q = ctx.track.clone();
                    let tr_dl = ctx.track.clone();
                    let tr_rad = ctx.track.clone();
                    let tr_art = ctx.track.artist.clone();
                    let tr_aid = Some(ctx.track.artist_id.clone());
                    let tr_alb = ctx.track.clone();
                    let tr_like = ctx.track.clone();
                    let tr_share = ctx.track.clone();
                    rsx! {
                        div {
                            class: "ctx-backdrop",
                            onclick: move |_| context_menu.set(None),
                        }
                        div {
                            class: "ctx-menu",
                            style: "left:{left}px;top:{top}px;",
                            div { class: "sheet-grabber" }
                            button {
                                class: "menu-item",
                                onclick: move |_| {
                                    context_menu.set(None);
                                    state.play_next(tr_next.clone());
                                },
                                span { "Включить следующим" }
                                AddToQueueIcon { size: 15 }
                            }
                            button {
                                class: "menu-item",
                                onclick: move |_| {
                                    context_menu.set(None);
                                    state.add_to_queue(tr_q.clone());
                                },
                                span { "Добавить в очередь" }
                                QueueIcon { size: 15 }
                            }
                            button {
                                class: "menu-item",
                                onclick: move |_| {
                                    context_menu.set(None);
                                    state.download_track(tr_dl.clone());
                                },
                                span { if cached { "Сохранено офлайн" } else { "Скачать офлайн" } }
                                DownloadCircleIcon { size: 15, downloaded: cached }
                            }
                            div { class: "menu-sep" }
                            button {
                                class: "menu-item",
                                onclick: move |_| {
                                    context_menu.set(None);
                                    state.start_radio_for_track(tr_rad.clone());
                                },
                                span { "К радио по треку" }
                                RadioIcon { size: 15 }
                            }
                            button {
                                class: "menu-item",
                                onclick: move |_| {
                                    context_menu.set(None);
                                    state.open_artist(tr_art.clone(), tr_aid.clone());
                                },
                                span { "К исполнителю" }
                            }
                            button {
                                class: "menu-item",
                                onclick: move |_| {
                                    context_menu.set(None);
                                    state.open_album_for_track(tr_alb.clone());
                                },
                                span { "К альбому" }
                            }
                            div { class: "menu-sep" }
                            button {
                                class: "menu-item",
                                onclick: move |_| {
                                    context_menu.set(None);
                                    state.copy_share_card(tr_share.clone(), None);
                                },
                                span { "Скопировать карточку трека" }
                                ShareCardIcon { size: 15 }
                            }
                            button {
                                class: "menu-item",
                                onclick: move |_| {
                                    context_menu.set(None);
                                    state.toggle_like(tr_like.clone());
                                },
                                span { if liked { "Удалить из любимых треков" } else { "Добавить в любимые треки" } }
                                HeartIcon { size: 15, filled: liked }
                            }
                        }
                    }
                } else {
                    rsx! {}
                }
            }

            // МОДАЛКА РУЧНОГО ВЫБОРА ИСТОЧНИКА ТРЕКА (Фича 5: JioSaavn / YouTube + track_overrides.json)
            if *state.show_source_modal.read() {
                {
                    let mut show_src = state.show_source_modal;
                    let cur_tr_opt = state.current_track.read().clone();
                    let loading = *state.source_candidates_loading.read();
                    let cands = state.source_candidates.read().clone();
                    let has_override = cur_tr_opt
                        .as_ref()
                        .and_then(|t| audio_source::get_track_override(&t.id))
                        .is_some();
                    rsx! {
                        div {
                            class: "modal-bg",
                            onclick: move |_| show_src.set(false),
                            div {
                                class: "source-modal",
                                onclick: move |ev| ev.stop_propagation(),
                                div { class: "sheet-grabber" }
                                div { class: "source-modal-head",
                                    div {
                                        h3 { style: "margin:0;font-size:18px;font-weight:800;", "Выбрать другую версию" }
                                        if let Some(ref tr) = cur_tr_opt {
                                            div { style: "font-size:12px;color:#b3b3b3;margin-top:3px;",
                                                "{tr.artist} — {tr.title}"
                                            }
                                        }
                                    }
                                    button {
                                        class: "icon-btn",
                                        onclick: move |_| show_src.set(false),
                                        CloseIcon { size: 16 }
                                    }
                                }

                                if loading {
                                    div { style: "padding:28px 8px;text-align:center;color:#b3b3b3;font-size:13px;",
                                        "Ищу доступные версии на JioSaavn и YouTube..."
                                    }
                                } else if cands.is_empty() {
                                    div { style: "padding:24px 8px;text-align:center;color:#a7a7a7;font-size:13px;",
                                        "Альтернативные источники не найдены."
                                    }
                                } else {
                                    div { class: "source-cand-list",
                                        for (ci, cand) in cands.into_iter().enumerate() {
                                            {
                                                let cand_click = cand.clone();
                                                let dur_m = cand.duration_sec / 60;
                                                let dur_s = cand.duration_sec % 60;
                                                let prov_lbl = cand.provider.badge_label();
                                                let sub_txt = if !cand.channel.is_empty() {
                                                    cand.channel.clone()
                                                } else {
                                                    cand.artist.clone()
                                                };
                                                rsx! {
                                                    button {
                                                        key: "src-cand-{cand.id}-{ci}",
                                                        class: "source-cand-row",
                                                        onclick: move |_| state.select_audio_candidate(cand_click.clone()),
                                                        div { class: "source-cand-meta",
                                                            div { class: "source-cand-title", "{cand.title}" }
                                                            div { class: "source-cand-sub", "{sub_txt}" }
                                                        }
                                                        div { class: "source-cand-badges",
                                                            span { class: "source-pill provider", "{prov_lbl}" }
                                                            span { class: "source-pill kbps", "{cand.bitrate_kbps} kbps" }
                                                            span { class: "source-pill", "{dur_m}:{dur_s:02}" }
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }

                                div { class: "modal-actions", style: "margin-top:8px;",
                                    if has_override {
                                        button {
                                            class: "pill",
                                            onclick: move |_| state.clear_current_source_override(),
                                            "Сбросить на Авто"
                                        }
                                    }
                                    button {
                                        class: "pill",
                                        onclick: move |_| show_src.set(false),
                                        "Закрыть"
                                    }
                                }
                            }
                        }
                    }
                }
            }

            // Двухдековый HTML5 <audio> движок (#sp-audio-0 / #sp-audio-1) создаётся один раз
            // в document.body внутри window.__spDeck (вне DOM-дерева Dioxus rsx!), чтобы
            // переключение вкладок никогда не перерисовывало и не размонтировало <audio>.

            // СКРЫТЫЕ ТРИГГЕРЫ СИНХРОНИЗАЦИИ UI С ДВУХДЕКОВЫМ ДВИЖКОМ (без display:none!)
            input {
                id: "sp-deck-state-input",
                style: "{HIDDEN_ENGINE_STYLE}",
                oninput: move |ev| {
                    let raw = ev.value();
                    let mut parts = raw.split('|');
                    let ev_gen = parts.next().and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);
                    let ev_tid = parts.next().unwrap_or("").trim();
                    let playing = parts.next().map(|s| s == "1").unwrap_or(false);
                    let explicit_user_pause = parts.next().map(|s| s == "1").unwrap_or(false);
                    let cur_gen = { *state.play_gen.read() };
                    if cur_gen > 0 && ev_gen != cur_gen {
                        return;
                    }
                    if !ev_tid.is_empty() {
                        let cur_tid_matches = state
                            .current_track
                            .read()
                            .as_ref()
                            .map(|t| t.id == ev_tid)
                            .unwrap_or(true);
                        if !cur_tid_matches {
                            return;
                        }
                    }
                    // Не даём системному/переходному pause сбросить спиннер загрузки в ▶
                    // без явной паузы пользователя!
                    if !playing && !explicit_user_pause && *state.is_loading_track.read() {
                        return;
                    }
                    let mut p = state.is_playing;
                    let mut l = state.is_loading_track;
                    p.set(playing);
                    l.set(false);
                }
            }
            button {
                id: "sp-reload-current-trigger",
                style: "{HIDDEN_ENGINE_STYLE}",
                onclick: move |_| state.retry_or_play_current_track(),
            }
            button {
                id: "sp-state-playing",
                style: "{HIDDEN_ENGINE_STYLE}",
                onclick: move |_| {
                    let mut p = state.is_playing;
                    let mut l = state.is_loading_track;
                    p.set(true);
                    l.set(false);
                }
            }
            button {
                id: "sp-state-paused",
                style: "{HIDDEN_ENGINE_STYLE}",
                onclick: move |_| {
                    let mut p = state.is_playing;
                    let mut l = state.is_loading_track;
                    p.set(false);
                    l.set(false);
                }
            }
            input {
                id: "sp-perf-log",
                style: "{HIDDEN_ENGINE_STYLE}",
                oninput: move |ev| {
                    let line = ev.value();
                    if !line.trim().is_empty() {
                        eprintln!("{line}");
                    }
                }
            }
            input {
                id: "sp-haptic",
                style: "{HIDDEN_ENGINE_STYLE}",
                oninput: move |ev| {
                    let raw = ev.value();
                    let style = raw
                        .split(':')
                        .next()
                        .and_then(|s| s.parse::<u8>().ok())
                        .unwrap_or(0);
                    media_controls::trigger_haptic(style);
                }
            }
            input {
                id: "sp-media-sync",
                style: "{HIDDEN_ENGINE_STYLE}",
                oninput: move |ev| {
                    let val = ev.value();
                    let mut parts = val.split('|');
                    let ev_gen = parts.next().and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);
                    let ev_tid = parts.next().unwrap_or("").trim();
                    let playing = parts.next().map(|s| s == "1").unwrap_or(false);
                    let pos_sec = parts.next().and_then(|s| s.parse::<f64>().ok()).unwrap_or(0.0);
                    let dur_sec = parts.next().and_then(|s| s.parse::<f64>().ok()).unwrap_or(0.0);
                    let force_enforce = parts.next().map(|s| s == "1").unwrap_or(false);
                    let cur_gen = { *state.play_gen.read() };
                    if ev_gen != 0 && ev_gen != cur_gen {
                        return;
                    }
                    if !ev_tid.is_empty() {
                        let cur_tid_matches = state
                            .current_track
                            .read()
                            .as_ref()
                            .map(|t| t.id == ev_tid)
                            .unwrap_or(true);
                        if !cur_tid_matches {
                            return;
                        }
                    }
                    let mut p = state.is_playing;
                    let prev_playing = { *p.read() };
                    if prev_playing != playing {
                        p.set(playing);
                    }
                    if playing {
                        let mut l = state.is_loading_track;
                        if *l.read() {
                            l.set(false);
                        }
                    }
                    let cur_track_snap = state.current_track.read().clone();
                    let track_id_for_mc = cur_track_snap
                        .as_ref()
                        .map(|t| t.id.as_str())
                        .unwrap_or(ev_tid);
                    if force_enforce || prev_playing != playing {
                        if let Some(ref tr) = cur_track_snap {
                            let dur = if dur_sec.is_finite() && dur_sec > 0.0 {
                                dur_sec as u64
                            } else {
                                tr.duration_ms / 1000
                            };
                            if force_enforce {
                                media_controls::set_track_metadata(
                                    cur_gen,
                                    &tr.id,
                                    &tr.title,
                                    &tr.artist,
                                    &tr.album_name,
                                    &tr.cover_url,
                                    dur,
                                );
                            }
                            if *state.discord_rpc_enabled.read() {
                                discord_rpc::update_track(discord_rpc::RpcTrackInfo {
                                    title: tr.title.clone(),
                                    artist: tr.artist.clone(),
                                    album: tr.album_name.clone(),
                                    cover_url: tr.cover_url.clone(),
                                    duration_sec: dur,
                                    elapsed_sec: pos_sec.max(0.0) as u64,
                                    is_playing: playing,
                                });
                            }
                        }
                    }
                    media_controls::set_track_playback(
                        cur_gen,
                        track_id_for_mc,
                        playing,
                        pos_sec,
                        dur_sec,
                        force_enforce,
                    );
                }
            }
            input {
                id: "sp-listen-30s",
                style: "{HIDDEN_ENGINE_STYLE}",
                oninput: move |ev| {
                    let secs = ev.value().trim().parse::<u64>().unwrap_or(30);
                    state.record_current_listen(secs);
                }
            }
            input {
                id: "sp-loop-point-input",
                style: "{HIDDEN_ENGINE_STYLE}",
                oninput: move |ev| {
                    let val = ev.value();
                    let mut a_sig = state.loop_a_sec;
                    let mut b_sig = state.loop_b_sec;
                    if let Some(raw) = val.strip_prefix("A:") {
                        if let Ok(sec) = raw.parse::<f64>() {
                            a_sig.set(Some(sec));
                            let cur_b = { *b_sig.read() };
                            if let Some(b) = cur_b {
                                if b <= sec + 0.5 {
                                    b_sig.set(None);
                                }
                            }
                            state.apply_dsp_to_js();
                        }
                    } else if let Some(raw) = val.strip_prefix("B:") {
                        if let Ok(sec) = raw.parse::<f64>() {
                            let cur_a = { *a_sig.read() };
                            if let Some(a) = cur_a {
                                if sec > a + 0.5 {
                                    b_sig.set(Some(sec));
                                    state.apply_dsp_to_js();
                                } else {
                                    state.show_toast("Точка B должна быть позже точки A", true);
                                }
                            } else {
                                a_sig.set(Some(0.0));
                                b_sig.set(Some(sec));
                                state.apply_dsp_to_js();
                            }
                        }
                    }
                }
            }
            button {
                id: "sp-preload-next-trigger",
                style: "{HIDDEN_ENGINE_STYLE}",
                onclick: move |_| {
                    state.preload_upcoming_track();
                }
            }
            button {
                id: "sp-preload-miss-trigger",
                style: "{HIDDEN_ENGINE_STYLE}",
                onclick: move |_| {
                    state.resolve_current_track_after_preload_miss();
                }
            }
            input {
                id: "sp-crossfade-advance",
                style: "{HIDDEN_ENGINE_STYLE}",
                oninput: move |ev| {
                    let raw_adv = ev.value();
                    let (js_gen_opt, swapped_tid) = match raw_adv.split_once('|') {
                        Some((g_str, tid_str)) => (g_str.trim().parse::<u64>().ok(), tid_str.trim().to_string()),
                        None => (None, raw_adv.trim().to_string()),
                    };
                    let mut current_idx = state.current_idx;
                    let mut current_track = state.current_track;
                    let mut current_artist_summary = state.current_artist_summary;
                    let mut current_lyrics = state.current_lyrics;
                    let mut lyrics_loading = state.lyrics_loading;
                    let mut current_clip = state.current_clip;
                    let mut clip_loading = state.clip_loading;
                    let mut recent_tracks = state.recent_tracks;
                    let mut badge_sig = state.current_audio_badge;
                    let mut next_badge_sig = state.next_preloaded_badge;
                    let mut preloaded_id_sig = state.preloaded_next_track_id;
                    let mut retry_cnt = state.audio_retry_count;
                    let mut failed_provs = state.audio_failed_providers;
                    let mut failed_ids = state.audio_failed_ids;
                    let mut meta_slot = state.metadata_task;
                    let mut play_gen_mut = state.play_gen;
                    let queue = state.queue;

                    // Сначала читаем все значения в локальные переменные и освобождаем read-guards!
                    let cur_opt = { *current_idx.read() };
                    let cur_gen = { *play_gen_mut.read() };
                    let gen = js_gen_opt.map(|jg| jg.max(cur_gen)).unwrap_or(cur_gen);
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

                    state.clear_loop_ab();
                    retry_cnt.set(0);
                    failed_provs.set(Vec::new());
                    failed_ids.set(Vec::new());
                    preloaded_id_sig.set(String::new());
                    current_idx.set(Some(next_idx));
                    current_track.set(Some(next_tr.clone()));
                    current_lyrics.set(None);
                    lyrics_loading.set(true);
                    current_clip.set(None);
                    clip_loading.set(false);

                    let next_badge = if !preloaded_badge.is_empty() {
                        preloaded_badge
                    } else if state.is_track_cached(&next_tr.id) {
                        "Офлайн".to_string()
                    } else {
                        "Авто".to_string()
                    };
                    badge_sig.set(next_badge);
                    next_badge_sig.set(String::new());

                    let dyn_on = { *state.dynamic_theme_enabled.read() };
                    state.apply_dynamic_theme_js(dyn_on, &next_tr.cover_url);
                    state.sync_external_presence(0.0);
                    if *state.bg_clip_ui_enabled.read() {
                        state.load_current_clip();
                    }

                    let mut rec = { recent_tracks.read().clone() };
                    rec.retain(|t| t.id != next_tr.id);
                    rec.insert(0, next_tr.clone());
                    rec.truncate(20);
                    recent_tracks.set(rec);

                    let next_art = next_tr.artist.clone();
                    let next_art_id = if artist::is_valid_spotify_id(&next_tr.artist_id) {
                        Some(next_tr.artist_id.clone())
                    } else {
                        let liked_snap = { state.liked_cache.read().clone() };
                        let q_snap = { queue.read().clone() };
                        build_artist_id_map(&liked_snap, &q_snap)
                            .get(&artist::primary_artist_name(&next_tr.artist).to_lowercase())
                            .cloned()
                    };

                    // Отменяем прошлую задачу метаданных и запускаем новую для перешедшего трека
                    let prev_meta = { *meta_slot.read() };
                    meta_slot.set(None);
                    if let Some(t) = prev_meta {
                        t.cancel();
                    }
                    let lyr_tid = next_tr.id.clone();
                    let lyr_art = next_tr.artist.clone();
                    let lyr_title = next_tr.title.clone();
                    let lyr_dur = next_tr.duration_ms / 1000;
                    let play_gen_sig = state.play_gen;
                    let meta_task = spawn_forever(async move {
                        let (sum, lyr) = tokio::join!(
                            artist::fetch_artist_summary(&next_art, next_art_id.as_deref()),
                            lyrics::fetch_lyrics_for_track(&lyr_tid, &lyr_art, &lyr_title, lyr_dur),
                        );
                        if { *play_gen_sig.read() } == gen {
                            current_artist_summary.set(sum);
                            current_lyrics.set(lyr);
                            lyrics_loading.set(false);
                        }
                    });
                    meta_slot.set(meta_task);

                    // Сразу предзагружаем новый `current_idx + 1` (или подтягиваем волну)
                    state.preload_upcoming_track();
                }
            }
            input {
                id: "sp-audio-retry-input",
                style: "{HIDDEN_ENGINE_STYLE}",
                oninput: move |ev| {
                    let raw = ev.value();
                    let mut parts = raw.split('|');
                    let err_code = parts.next().and_then(|s| s.parse::<u32>().ok()).unwrap_or(2);
                    let req_id = parts.next().and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);
                    let resume_sec = parts.next().and_then(|s| s.parse::<f64>().ok()).unwrap_or(0.0);
                    state.handle_audio_playback_error(err_code, req_id, resume_sec);
                }
            }
            input {
                id: "sp-audio-error-input",
                style: "{HIDDEN_ENGINE_STYLE}",
                oninput: move |ev| {
                    let raw = ev.value();
                    let (ev_gen_opt, msg_str) = match raw.split_once('|') {
                        Some((g_s, rest)) => (g_s.trim().parse::<u64>().ok(), rest.trim()),
                        None => (None, raw.trim()),
                    };
                    if let Some(ev_gen) = ev_gen_opt {
                        if ev_gen != 0 && ev_gen != *state.play_gen.read() {
                            return;
                        }
                    }
                    let mut p = state.is_playing;
                    let mut l = state.is_loading_track;
                    p.set(false);
                    l.set(false);
                    media_controls::end_bg_resolve_task();
                    state.sync_external_presence(0.0);
                    let err_msg = if msg_str.is_empty() {
                        "Не удалось воспроизвести трек (источники не ответили).".to_string()
                    } else {
                        msg_str.to_string()
                    };
                    state.show_toast(err_msg, true);
                }
            }
            button {
                id: "sp-ended-trigger",
                style: "{HIDDEN_ENGINE_STYLE}",
                onclick: move |_| state.on_track_ended(),
            }
            button {
                id: "sp-ms-next",
                style: "{HIDDEN_ENGINE_STYLE}",
                onclick: move |_| state.play_next_from_lock_screen(),
            }
            button {
                id: "sp-ms-prev",
                style: "{HIDDEN_ENGINE_STYLE}",
                onclick: move |_| state.play_prev_from_lock_screen(),
            }
            button {
                id: "sp-exit-lyrics-fs",
                style: "{HIDDEN_ENGINE_STYLE}",
                onclick: move |_| {
                    let mut fs = state.lyrics_fullscreen;
                    if *fs.read() {
                        fs.set(false);
                    }
                }
            }
            input {
                id: "sp-share-card-out",
                style: "{HIDDEN_ENGINE_STYLE}",
                oninput: move |ev| {
                    let val = ev.value();
                    if !val.trim().is_empty() {
                        state.handle_share_card_png_data(val);
                    }
                }
            }

            // МОДАЛКА ВЫБОРА ПЛАТФОРМЫ И ВХОДА (SPOTIFY / ЯНДЕКС МУЗЫКА — СТРОГО ИЗОЛИРОВАННЫЕ)
            if *show_login_modal.read() {
                div { class: "modal-bg",
                    div { class: "modal",
                        div { class: "sheet-grabber" }
                        div { class: "login-modal-head",
                            h3 { class: "login-modal-title", "С возвращением!" }
                            button {
                                class: "icon-btn",
                                title: "Закрыть",
                                onclick: move |_| show_login_modal.set(false),
                                CloseIcon { size: 18 }
                            }
                        }
                        p { "Выбери платформу для входа. Spotify и Яндекс Музыка работают полностью раздельно — медиатеки, лайки и очереди никогда не смешиваются." }
                        div { style: "display:grid;grid-template-columns:1fr 1fr;gap:8px;margin-bottom:6px;",
                            button {
                                class: if modal_provider == ActiveProvider::Spotify { "pill active" } else { "pill" },
                                style: if modal_provider == ActiveProvider::Spotify {
                                    "justify-content:center;padding:10px 12px;font-weight:800;background:#1DB954;color:#000000;"
                                } else {
                                    "justify-content:center;padding:10px 12px;font-weight:700;"
                                },
                                onclick: move |_| state.select_provider_in_modal(ActiveProvider::Spotify),
                                "Spotify"
                            }
                            button {
                                class: if modal_provider == ActiveProvider::Yandex { "pill active" } else { "pill" },
                                style: if modal_provider == ActiveProvider::Yandex {
                                    "justify-content:center;padding:10px 12px;font-weight:800;background:#FFCC00;color:#000000;"
                                } else {
                                    "justify-content:center;padding:10px 12px;font-weight:700;"
                                },
                                onclick: move |_| state.select_provider_in_modal(ActiveProvider::Yandex),
                                "Яндекс Музыка"
                            }
                        }

                        if modal_provider == ActiveProvider::Spotify {
                            button {
                                class: "green-pill-btn",
                                style: "justify-content:center;padding:12px 18px;font-size:14px;",
                                disabled: *web_login_busy.read(),
                                onclick: start_web_auto_login,
                                if *web_login_busy.read() {
                                    "Ожидаю вход в окне Spotify..."
                                } else {
                                    "Войти через Spotify"
                                }
                            }
                            if !state.status.read().is_empty() {
                                div {
                                    style: if *state.is_err.read() {
                                        "font-size:12px;color:var(--text-negative);background:rgba(243,114,127,0.12);border:1px solid rgba(243,114,127,0.3);padding:8px 10px;border-radius:6px;line-height:1.4;"
                                    } else {
                                        "font-size:12px;color:var(--bright-accent);background:rgba(29,185,84,0.12);border:1px solid rgba(29,185,84,0.3);padding:8px 10px;border-radius:6px;line-height:1.4;"
                                    },
                                    "{state.status}"
                                }
                            }
                            details { style: "margin-top:4px;border-top:1px solid rgba(255,255,255,0.08);padding-top:8px;",
                                summary { style: "cursor:pointer;font-size:12px;color:#a7a7a7;user-select:none;",
                                    "Войти вручную по sp_dc или OAuth PKCE (запасной вариант)"
                                }
                                div { style: "display:flex;flex-direction:column;gap:8px;margin-top:8px;",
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
                                    p { style: "font-size:12px;color:#a7a7a7;margin:4px 0 0;", "Официальный OAuth 2.0 PKCE (свой Client ID из Developer Dashboard):" }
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
                                    button { class: "pill", onclick: move |_| auth::open_developer_dashboard(), "Developer Dashboard" }
                                }
                            }
                            div { class: "modal-actions",
                                button {
                                    class: "pill",
                                    onclick: move |_| {
                                        state.logout_active_provider();
                                        show_login_modal.set(false);
                                    },
                                    "Выйти"
                                }
                                button { class: "pill", onclick: move |_| show_login_modal.set(false), "Закрыть" }
                            }
                        } else {
                            button {
                                class: "green-pill-btn",
                                style: "justify-content:center;padding:12px 18px;font-size:14px;background:#FFCC00;color:#000000;",
                                disabled: *yandex_login_busy.read(),
                                onclick: start_yandex_auto_login,
                                if *yandex_login_busy.read() {
                                    "Ожидаю вход в окне Яндекса..."
                                } else {
                                    "Войти через Яндекс Музыку"
                                }
                            }
                            if !state.status.read().is_empty() {
                                div {
                                    style: if *state.is_err.read() {
                                        "font-size:12px;color:var(--text-negative);background:rgba(243,114,127,0.12);border:1px solid rgba(243,114,127,0.3);padding:8px 10px;border-radius:6px;line-height:1.4;"
                                    } else {
                                        "font-size:12px;color:#FFCC00;background:rgba(255,204,0,0.12);border:1px solid rgba(255,204,0,0.3);padding:8px 10px;border-radius:6px;line-height:1.4;"
                                    },
                                    "{state.status}"
                                }
                            }
                            details { style: "margin-top:4px;border-top:1px solid rgba(255,255,255,0.08);padding-top:8px;",
                                summary { style: "cursor:pointer;font-size:12px;color:#a7a7a7;user-select:none;",
                                    "Войти вручную по OAuth-токену (запасной вариант)"
                                }
                                div { style: "display:flex;flex-direction:column;gap:8px;margin-top:8px;",
                                    input {
                                        class: "modal-input",
                                        placeholder: "y0_AgA... (OAuth токен Яндекс Музыки)",
                                        value: "{yandex_token_input}",
                                        oninput: move |e| yandex_token_input.set(e.value()),
                                    }
                                    button {
                                        class: "pill",
                                        onclick: connect_yandex_token,
                                        "Подключить по токену Яндекса"
                                    }
                                }
                            }
                            div { class: "modal-actions",
                                button {
                                    class: "pill",
                                    onclick: move |_| {
                                        state.logout_active_provider();
                                        show_login_modal.set(false);
                                    },
                                    "Выйти"
                                }
                                button { class: "pill", onclick: move |_| show_login_modal.set(false), "Закрыть" }
                            }
                        }
                    }
                }
            }

            // МОДАЛКА АВТООБНОВЛЕНИЯ ЛАУНЧЕРА
            if *show_update_modal.read() {
                div { class: "modal-bg",
                    div { class: "modal",
                        div { class: "sheet-grabber" }
                        h3 { "Обновления SpotiRust (v{updater::CURRENT_VERSION})" }
                        p { "Репозиторий GitHub Releases для автоматической загрузки новых версий:" }
                        input {
                            class: "modal-input",
                            placeholder: "Frizlik/spotirust",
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
                        if !state.update_status.read().is_empty() {
                            div { class: "status-bar", style: "margin:0;", "{state.update_status}" }
                        }
                        {
                            let avail_upd = { state.available_update.read().clone() };
                            if let Some(upd) = avail_upd {
                                rsx! {
                                    if !upd.release_notes.trim().is_empty() {
                                        p { style: "max-height:110px;overflow-y:auto;background:#121212;padding:10px;border-radius:6px;white-space:pre-wrap;", "{upd.release_notes}" }
                                    }
                                    button {
                                        class: "green-pill-btn",
                                        style: "justify-content:center;padding:12px 18px;font-size:14px;",
                                        disabled: *state.is_downloading_update.read(),
                                        onclick: move |_| state.install_update_now(),
                                        if *state.is_downloading_update.read() {
                                            "Загрузка обновления..."
                                        } else {
                                            "Скачать и установить v{upd.version}"
                                        }
                                    }
                                }
                            } else {
                                rsx! {}
                            }
                        }
                        div { class: "modal-actions",
                            button { class: "pill", onclick: move |_| state.check_updates_now(), "Сохранить и проверить" }
                            button { class: "pill", onclick: move |_| show_update_modal.set(false), "Закрыть" }
                        }
                    }
                }
            }
        }
    }
}
