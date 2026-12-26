mod artist;
mod audio_source;
mod auth;
mod cookies;
mod library;
mod lyrics;
mod spotify;
mod ui;
mod updater;
mod webapi;

use artist::{ArtistProfile, ArtistSummary, PublicSearchCatalog};
use dioxus::prelude::*;
use lyrics::LyricsData;
use spotify::{Album, Playlist, Track};
use std::collections::HashSet;
use ui::album::AlbumView;
use ui::artist::ArtistView;
use ui::home::HomeView;
use ui::lyrics::LyricsView;
use ui::mobile_player::{MobileChrome, MobileLibraryView};
use ui::player_bar::PlayerBar;
use ui::playlist::PlaylistView;
use ui::right_panel::RightPanel;
use ui::search::SearchView;
use ui::settings::SettingsView;
use ui::sidebar::Sidebar;
use ui::styles::STYLE;
use ui::topbar::Topbar;
use ui::{
    build_artist_id_map, AlbumViewData, AppState, LeftFilter, LeftSort, Page, RecentItem,
    RightView, TrackMenuState,
};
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
            .with_inner_size(LogicalSize::new(1380.0, 880.0)),
    );
    dioxus::LaunchBuilder::desktop().with_cfg(cfg).launch(App);
}

#[cfg(not(feature = "desktop"))]
fn main() {
    dioxus::launch(App);
}

#[component]
fn App() -> Element {
    let initial_cfg = auth::load_config();
    let cfg_cid = initial_cfg.spotify_client_id.clone();
    let cfg_repo = initial_cfg.update_repo.clone();
    let cfg_auto = initial_cfg.auto_check_updates;
    let cfg_viz = initial_cfg.viz_intensity.min(100);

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

        token: use_signal(|| Option::<library::Session>::None),
        user_name: use_signal(|| Option::<String>::None),
        show_login_modal: use_signal(|| false),
        show_update_modal: use_signal(|| false),
        client_id_input: use_signal(move || cfg_cid.clone()),
        spdc_input: use_signal(String::new),
        update_repo_input: use_signal(move || cfg_repo.clone()),
        auto_check_updates: use_signal(move || cfg_auto),
        available_update: use_signal(|| Option::<UpdateInfo>::None),
        update_status: use_signal(String::new),
        is_downloading_update: use_signal(|| false),

        crossfade_secs: use_signal(|| 5u32),
        gapless_enabled: use_signal(|| true),
        volume_pct: use_signal(|| 100u32),
        is_muted: use_signal(|| false),
        current_track: use_signal(|| Option::<Track>::None),
        current_idx: use_signal(|| Option::<usize>::None),
        play_gen: use_signal(|| 0u64),
        is_playing: use_signal(|| false),
        autoplay_wave: use_signal(|| true),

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

        queue_title: use_signal(|| String::from("Моя волна")),
        queue_subtitle: use_signal(|| String::from("ПЛЕЙЛИСТ")),
        queue_description: use_signal(String::new),
        queue_cover: use_signal(String::new),
        queue_is_liked: use_signal(|| false),
        active_playlist_id: use_signal(String::new),
        playlist_filter: use_signal(String::new),
        queue: use_signal(Vec::<Track>::new),

        artist_profile: use_signal(|| Option::<ArtistProfile>::None),
        artist_loading: use_signal(|| false),
        artist_error: use_signal(|| Option::<String>::None),
        artist_gen: use_signal(|| 0u64),
        last_artist_req: use_signal(|| (String::new(), None)),
        followed_artists: use_signal(HashSet::<String>::new),
        current_artist_summary: use_signal(|| Option::<ArtistSummary>::None),

        album_view: use_signal(|| Option::<AlbumViewData>::None),
        album_loading: use_signal(|| false),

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

    // Инициализация двухдекового моста window.__spDeck + восстановление сессии + автообновление
    use_effect(move || {
        let _ = document::eval(
            r#"
window.__spDeck = window.__spDeck || (function() {
    let lastActiveLyricIdx = -1;
    let currentReqId = 0;

    // Чистый двухдековый HTML5 <audio> движок (архитектура Spotube: JioSaavn / yt-dlp / InnerTube / Piped через 127.0.0.1 Range-прокси)
    let activeDeck = 0;
    let masterVol = 100;
    let crossfadeSec = 5;
    let gaplessEnabled = true;
    let nextAudioReady = false;
    let fading = false;
    let fadeTimer = null;
    let deckFallbacks = [[], []];
    let audioBound = false;
    let lastCurSec = 0;
    let lastDurSec = 0;
    let lastPlaying = false;

    // Web Audio AnalyserNode для реактивного визуализатора на экране текста
    let audioCtx = null;
    let analyser = null;
    let analyserBins = null;
    const wiredDecks = [false, false];

    function ensureAnalyser(el, idx) {
        try {
            if (!el || wiredDecks[idx]) return;
            const Ctx = window.AudioContext || window.webkitAudioContext;
            if (!Ctx) return;
            if (!audioCtx) {
                audioCtx = new Ctx();
                analyser = audioCtx.createAnalyser();
                analyser.fftSize = 256;
                analyser.smoothingTimeConstant = 0.82;
                analyser.connect(audioCtx.destination);
                analyserBins = new Uint8Array(analyser.frequencyBinCount);
            }
            const src = audioCtx.createMediaElementSource(el);
            src.connect(analyser);
            wiredDecks[idx] = true;
        } catch (_) {}
    }

    function resumeAnalyser() {
        try {
            if (audioCtx && audioCtx.state === 'suspended') {
                audioCtx.resume().catch(() => {});
            }
        } catch (_) {}
    }

    function getAudio(idx) {
        return document.getElementById('sp-audio-' + idx);
    }

    function syncClipVideo(cur, playing) {
        const v = document.getElementById('sp-clip-video');
        if (!v) return;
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
    }

    function fmt(sec) {
        if (!isFinite(sec) || sec < 0) return '0:00';
        const m = Math.floor(sec / 60);
        const s = Math.floor(sec % 60);
        return m + ':' + (s < 10 ? '0' : '') + s;
    }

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
        if (ms && dur > 0) { ms.value = pct; ms.style.setProperty('--pct', pct + '%'); }
        if (mc) mc.textContent = curStr;
        if (md && dur > 0) md.textContent = durStr;
        if (mf) mf.style.width = pct + '%';

        updateImmersiveProgress(cur, dur);
        syncClipVideo(cur, lastPlaying);
        updateSyncedLyrics(cur);
    }

    function resetProgressUi() {
        lastCurSec = 0;
        lastDurSec = 0;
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
    }

    function clearFade() {
        if (fadeTimer) { clearInterval(fadeTimer); fadeTimer = null; }
        fading = false;
    }

    function resetAudioDeck(idx) {
        deckFallbacks[idx] = [];
        const a = getAudio(idx);
        if (!a) return;
        try {
            a.pause();
            a.volume = 0;
            a.removeAttribute('src');
            a.load();
        } catch (_) {}
    }

    function triggerState(playing) {
        lastPlaying = !!playing;
        syncClipVideo(lastCurSec, lastPlaying);
        const btn = document.getElementById(playing ? 'sp-state-playing' : 'sp-state-paused');
        if (btn) btn.click();
    }

    function triggerError(reason) {
        const inp = document.getElementById('sp-audio-error-input');
        if (inp) {
            inp.value = reason || 'Не удалось воспроизвести аудиопоток.';
            inp.dispatchEvent(new Event('input', { bubbles: true }));
        }
    }

    function finishAudioFadeNow() {
        if (!fading) return;
        clearFade();
        const oldIdx = activeDeck;
        const newIdx = 1 - activeDeck;
        resetAudioDeck(oldIdx);
        activeDeck = newIdx;
        const nxt = getAudio(activeDeck);
        if (nxt) nxt.volume = Math.max(0, Math.min(1, masterVol / 100));
    }

    function startAudioCrossfade() {
        if (fading || !nextAudioReady) return;
        const cur = getAudio(activeDeck);
        const nxt = getAudio(1 - activeDeck);
        if (!cur || !nxt || !nxt.getAttribute('src')) return;

        fading = true;
        nextAudioReady = false;
        ensureAnalyser(nxt, 1 - activeDeck);
        resumeAnalyser();
        nxt.volume = 0;
        const pr = nxt.play();
        if (pr && typeof pr.catch === 'function') pr.catch(() => {});

        const steps = Math.max(10, crossfadeSec * 20);
        let step = 0;
        lastActiveLyricIdx = -1;
        const adv = document.getElementById('sp-crossfade-advance');
        if (adv) adv.click();

        fadeTimer = setInterval(() => {
            step++;
            const t = Math.min(1, step / steps);
            const vMax = Math.max(0, Math.min(1, masterVol / 100));
            try { cur.volume = Math.max(0, Math.cos(t * Math.PI * 0.5) * vMax); } catch (_) {}
            try { nxt.volume = Math.min(vMax, Math.sin(t * Math.PI * 0.5) * vMax); } catch (_) {}
            if (step >= steps) {
                finishAudioFadeNow();
            }
        }, 50);
    }

    function ensureAudioListeners() {
        if (audioBound) return;
        const a0 = getAudio(0);
        const a1 = getAudio(1);
        if (!a0 || !a1) return;
        audioBound = true;

        [0, 1].forEach((idx) => {
            const el = getAudio(idx);
            el.addEventListener('playing', () => {
                if (idx !== activeDeck) return;
                resumeAnalyser();
                if (!fading) {
                    el.volume = Math.max(0, Math.min(1, masterVol / 100));
                }
                triggerState(true);
            });
            el.addEventListener('pause', () => {
                if (idx !== activeDeck || el.ended || fading) return;
                triggerState(false);
            });
            el.addEventListener('timeupdate', () => {
                if (idx !== activeDeck) return;
                const dur = el.duration;
                const cur = el.currentTime || 0;
                if (isFinite(dur) && dur > 0) {
                    updateProgressUi(cur, dur);
                    const rem = dur - cur;
                    if (!el.paused && crossfadeSec > 0 && nextAudioReady && !fading && rem <= crossfadeSec && rem > 0.25) {
                        startAudioCrossfade();
                    }
                }
            });
            el.addEventListener('ended', () => {
                if (idx !== activeDeck) return;
                if (fading) {
                    finishAudioFadeNow();
                    return;
                }
                if (gaplessEnabled && nextAudioReady) {
                    const nxtIdx = 1 - activeDeck;
                    const nxt = getAudio(nxtIdx);
                    if (nxt && nxt.getAttribute('src')) {
                        nextAudioReady = false;
                        resetAudioDeck(activeDeck);
                        activeDeck = nxtIdx;
                        ensureAnalyser(nxt, activeDeck);
                        resumeAnalyser();
                        nxt.volume = Math.max(0, Math.min(1, masterVol / 100));
                        const pr = nxt.play();
                        if (pr && typeof pr.catch === 'function') pr.catch(() => {});
                        lastActiveLyricIdx = -1;
                        const adv = document.getElementById('sp-crossfade-advance');
                        if (adv) adv.click();
                        return;
                    }
                }
                lastActiveLyricIdx = -1;
                const btn = document.getElementById('sp-ended-trigger');
                if (btn) btn.click();
            });
            el.addEventListener('error', () => {
                if (idx !== activeDeck) return;
                if (!el.getAttribute('src')) return;
                const nextFallback = (deckFallbacks[idx] || []).shift();
                if (nextFallback) {
                    el.src = nextFallback;
                    el.load();
                    const pr = el.play();
                    if (pr && typeof pr.catch === 'function') pr.catch(() => {});
                } else {
                    const errCode = el.error ? el.error.code : 0;
                    resetAudioDeck(idx);
                    triggerError('Ошибка воспроизведения потока (HTML5 код ' + errCode + '). Попробуй следующий трек или обнови.');
                }
            });
        });
    }

    return {
        beginRequest(reqId) {
            ensureAudioListeners();
            const id = Number(reqId) || (currentReqId + 1);
            if (id < currentReqId) return;
            currentReqId = id;
            lastActiveLyricIdx = -1;
            clearFade();
            nextAudioReady = false;
            resetAudioDeck(0);
            resetAudioDeck(1);
            resetProgressUi();
        },
        playNow(sourced, reqId) {
            ensureAudioListeners();
            const id = reqId != null ? Number(reqId) : (currentReqId + 1);
            if (id < currentReqId) return;
            currentReqId = id;
            lastActiveLyricIdx = -1;
            clearFade();
            nextAudioReady = false;
            resetProgressUi();

            // При новом клике принудительно ставим на паузу и сбрасываем src неактивной деки
            resetAudioDeck(1 - activeDeck);

            if (!sourced || !sourced.streamUrl) {
                resetAudioDeck(activeDeck);
                triggerError('Нет доступного аудиопотока для этого трека.');
                return;
            }
            const cur = getAudio(activeDeck);
            if (!cur) return;
            ensureAnalyser(cur, activeDeck);
            resumeAnalyser();
            try { cur.pause(); } catch (_) {}
            deckFallbacks[activeDeck] = Array.isArray(sourced.fallbackUrls) ? sourced.fallbackUrls.slice() : [];
            cur.volume = Math.max(0, Math.min(1, masterVol / 100));
            cur.src = sourced.streamUrl;
            cur.load();
            const pr = cur.play();
            if (pr && typeof pr.catch === 'function') {
                pr.catch(() => {});
            }
        },
        preloadNext(sourced, reqId) {
            ensureAudioListeners();
            if (reqId != null && Number(reqId) !== currentReqId) return;
            if (!sourced || !sourced.streamUrl) return;
            const othIdx = 1 - activeDeck;
            const oth = getAudio(othIdx);
            if (!oth) return;
            resetAudioDeck(othIdx);
            deckFallbacks[othIdx] = Array.isArray(sourced.fallbackUrls) ? sourced.fallbackUrls.slice() : [];
            oth.volume = 0;
            oth.src = sourced.streamUrl;
            oth.load();
            nextAudioReady = true;
        },
        toggle() {
            ensureAudioListeners();
            if (fading) finishAudioFadeNow();
            const cur = getAudio(activeDeck);
            if (!cur || !cur.getAttribute('src')) return;
            if (cur.paused) {
                ensureAnalyser(cur, activeDeck);
                resumeAnalyser();
                cur.volume = Math.max(0, Math.min(1, masterVol / 100));
                cur.play().catch(() => {});
            } else {
                cur.pause();
            }
        },
        seek(pct) {
            const p = Number(pct);
            if (fading) finishAudioFadeNow();
            const cur = getAudio(activeDeck);
            if (cur && isFinite(cur.duration) && cur.duration > 0) {
                cur.currentTime = (p / 100) * cur.duration;
                syncClipVideo(cur.currentTime, !cur.paused);
            }
        },
        seekToSec(sec) {
            const t = Math.max(0, Number(sec) || 0);
            if (fading) finishAudioFadeNow();
            const cur = getAudio(activeDeck);
            if (cur && cur.getAttribute('src')) {
                ensureAnalyser(cur, activeDeck);
                resumeAnalyser();
                cur.currentTime = t;
                syncClipVideo(t, true);
                cur.play().catch(() => {});
            }
        },
        setVolume(vol) {
            masterVol = Math.max(0, Math.min(100, Number(vol)));
            if (!fading) {
                const cur = getAudio(activeDeck);
                if (cur) cur.volume = masterVol / 100;
            }
        },
        setCrossfade(sec) {
            crossfadeSec = Math.max(0, Math.min(12, Number(sec) | 0));
        },
        setGapless(enabled) {
            gaplessEnabled = !!enabled;
        },
        getAnalyserData() {
            if (!lastPlaying || !analyser || !analyserBins) {
                return { active: false, bass: 0, mid: 0, high: 0 };
            }
            try {
                analyser.getByteFrequencyData(analyserBins);
                let b = 0, m = 0, h = 0;
                for (let i = 0; i < 8; i++) b += analyserBins[i];
                for (let i = 8; i < 32; i++) m += analyserBins[i];
                for (let i = 32; i < 72; i++) h += analyserBins[i];
                const bn = b / (8 * 255);
                const mn = m / (24 * 255);
                const hn = h / (40 * 255);
                return { active: (bn + mn + hn) > 0.01, bass: bn, mid: mn, high: hn };
            } catch (_) {
                return { active: false, bass: 0, mid: 0, high: 0 };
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
    let accent = '#c94c5b';
    let intensity = 75;
    let bgClipActive = false;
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
        if (clean.length !== 6) return [201, 76, 91];
        const n = parseInt(clean, 16);
        if (isNaN(n)) return [201, 76, 91];
        return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
    }

    function clearCanvas() {
        const canvas = document.getElementById('sp-viz-canvas');
        if (!canvas) return;
        const ctx = canvas.getContext('2d');
        if (ctx) {
            ctx.setTransform(1, 0, 0, 1, 0, 0);
            ctx.clearRect(0, 0, canvas.width, canvas.height);
        }
    }

    function frame() {
        const canvas = document.getElementById('sp-viz-canvas');
        if (!canvas) {
            rafId = null;
            return;
        }
        const rect = canvas.getBoundingClientRect();
        const dpr = Math.min(2, window.devicePixelRatio || 1);
        const w = Math.max(1, Math.floor(rect.width));
        const h = Math.max(1, Math.floor(rect.height));
        if (canvas.width !== Math.floor(w * dpr) || canvas.height !== Math.floor(h * dpr)) {
            canvas.width = Math.floor(w * dpr);
            canvas.height = Math.floor(h * dpr);
        }
        const ctx = canvas.getContext('2d');
        if (!ctx) { rafId = requestAnimationFrame(frame); return; }
        ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
        ctx.clearRect(0, 0, w, h);

        const rawScale = Math.max(0, Math.min(1, intensity / 100));
        if (rawScale <= 0.005) {
            rafId = null;
            return;
        }
        const eff = rawScale * (bgClipActive ? 0.55 : 1.0);
        const ampScale = 0.45 + 0.55 * eff;

        const data = (window.__spDeck && window.__spDeck.getAnalyserData)
            ? window.__spDeck.getAnalyserData()
            : { active: false, bass: 0, mid: 0, high: 0 };

        t += 0.016 + (data.active ? data.bass * 0.018 * ampScale : 0);
        const bass = (data.active ? data.bass : 0.12 + 0.05 * Math.sin(t * 1.1)) * ampScale;
        const mid = (data.active ? data.mid : 0.08 + 0.04 * Math.cos(t * 0.9)) * ampScale;
        const high = (data.active ? data.high : 0.06 + 0.03 * Math.sin(t * 1.7)) * ampScale;

        const [cr, cg, cb] = hexToRgb(accent);
        const cx = w * 0.62;
        const cy = h * 0.50;
        const baseR = Math.min(w, h) * (0.29 + bass * 0.09);

        // Мягкое радиальное свечение за орбитальным кольцом
        const glow = ctx.createRadialGradient(cx, cy, baseR * 0.08, cx, cy, baseR * 2.15);
        glow.addColorStop(0, `rgba(${Math.min(255, cr + 40)}, ${Math.min(255, cg + 35)}, ${Math.min(255, cb + 45)}, ${(0.20 + bass * 0.16) * eff})`);
        glow.addColorStop(0.55, `rgba(${cr}, ${cg}, ${cb}, ${(0.09 + mid * 0.08) * eff})`);
        glow.addColorStop(1, 'rgba(0, 0, 0, 0)');
        ctx.fillStyle = glow;
        ctx.fillRect(0, 0, w, h);

        // 5 реактивных гармонических орбитальных волн (интенсивность настраивается ползунком)
        ctx.save();
        ctx.globalCompositeOperation = 'lighter';
        const rings = 5;
        const segs = 120;
        for (let rIdx = 0; rIdx < rings; rIdx++) {
            const p = rIdx / (rings - 1);
            const alpha = (0.22 + (1 - p) * 0.34 + bass * 0.18) * eff;
            const width = 1.0 + (rIdx % 2 === 0 ? 1.1 : 0.45) + bass * 0.85;
            const rBase = baseR * (0.78 + p * 0.42);
            const freq1 = 3 + (rIdx % 3);
            const freq2 = 5 + rIdx;
            const rr = Math.min(255, cr + Math.round(65 + p * 35));
            const gg = Math.min(255, cg + Math.round(28 + (1 - p) * 40));
            const bb = Math.min(255, cb + Math.round(52 + p * 30));

            ctx.beginPath();
            for (let i = 0; i <= segs; i++) {
                const a = (i / segs) * Math.PI * 2;
                const w1 = Math.sin(a * freq1 + t * (0.9 + rIdx * 0.18)) * (12 * ampScale + bass * 42);
                const w2 = Math.cos(a * freq2 - t * (1.25 - rIdx * 0.12)) * (8 * ampScale + mid * 30);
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

        // Тёплые светящиеся частицы
        for (let i = 0; i < particles.length; i++) {
            const pt = particles[i];
            pt.x += pt.vx * (1 + bass * 1.8);
            pt.y += pt.vy * (1 + bass * 1.5);
            if (pt.x < -0.02) pt.x = 1.02;
            if (pt.x > 1.02) pt.x = -0.02;
            if (pt.y < -0.02) pt.y = 1.02;
            const twinkle = 0.65 + 0.35 * Math.sin(t * 2.4 + pt.phase);
            ctx.fillStyle = `rgba(${Math.min(255, cr + 90)}, ${Math.min(255, cg + 75)}, ${Math.min(255, cb + 85)}, ${pt.a * twinkle * eff})`;
            ctx.beginPath();
            ctx.arc(pt.x * w, pt.y * h, pt.r * (1 + bass * 0.55), 0, Math.PI * 2);
            ctx.fill();
        }
        ctx.restore();

        rafId = requestAnimationFrame(frame);
    }

    function maybeKick() {
        if (intensity <= 0) {
            if (rafId) {
                cancelAnimationFrame(rafId);
                rafId = null;
            }
            clearCanvas();
            return;
        }
        if (!rafId && document.getElementById('sp-viz-canvas')) {
            rafId = requestAnimationFrame(frame);
        }
    }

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
        setIntensity(pct) {
            intensity = Math.max(0, Math.min(100, Number(pct) || 0));
            maybeKick();
        },
        setBgClipActive(flag) {
            bgClipActive = !!flag;
        }
    };
})();
"#,
        );

        spawn(async move {
            let _ = audio_source::ensure_proxy_server_port().await;
            let _ = audio_source::ensure_ytdlp_ready().await;
        });

        let mut token = state.token;
        let mut status = state.status;
        let mut is_err = state.is_err;
        let mut user_name = state.user_name;
        spawn(async move {
            if let Some(saved_web) = webapi::load_saved_web_session() {
                status.set("Восстанавливаю сессию Spotify...".into());
                match webapi::profile_name(&saved_web).await {
                    Some(name) => {
                        let sess = library::Session::Web(saved_web);
                        user_name.set(Some(name));
                        token.set(Some(sess.clone()));
                        state.sync_all(sess);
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
                        state.sync_all(sess);
                    }
                    Err(e) => {
                        is_err.set(true);
                        status.set(e);
                    }
                }
            }
        });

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

    let start_web_auto_login = move |_| {
        let mut show_login_modal = state.show_login_modal;
        let mut is_err = state.is_err;
        let mut status = state.status;
        let mut token = state.token;
        let mut user_name = state.user_name;
        show_login_modal.set(false);
        is_err.set(false);
        status.set("Ищу сессию Spotify в браузере...".into());
        spawn(async move {
            match webapi::connect_auto().await {
                Ok((sess, name)) => {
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

    let connect_spdc = move |_| {
        let mut show_login_modal = state.show_login_modal;
        let mut is_err = state.is_err;
        let mut status = state.status;
        let mut token = state.token;
        let mut user_name = state.user_name;
        let raw = state.spdc_input.read().clone();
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
    let mut client_id_input = state.client_id_input;
    let mut update_repo_input = state.update_repo_input;
    let mut auto_check_updates = state.auto_check_updates;
    let mut context_menu = state.context_menu;
    let mut token = state.token;
    let mut user_name = state.user_name;

    let cur_page = state.current_page();

    rsx! {
        style { "{STYLE}" }
        div { class: "shell",
            // 1. ВЕРХНЯЯ ПАНЕЛЬ (64px)
            Topbar {}

            // 2. 3-КОЛОНОЧНОЕ РАБОЧЕЕ ПРОСТРАНСТВО (gap 8px на #000000)
            div { class: "workspace",
                Sidebar {}

                div { class: "center-col",
                    if !state.status.read().is_empty() {
                        div {
                            class: if *state.is_err.read() { "status-bar err" } else { "status-bar" },
                            "{state.status}"
                        }
                    }

                    match cur_page {
                        Page::Home => rsx! { HomeView {} },
                        Page::Search => rsx! { SearchView {} },
                        Page::Library => rsx! { MobileLibraryView {} },
                        Page::Playlist => rsx! { PlaylistView {} },
                        Page::Artist => rsx! { ArtistView {} },
                        Page::Album => rsx! { AlbumView {} },
                        Page::Lyrics => rsx! { LyricsView {} },
                        Page::Settings => rsx! { SettingsView {} },
                    }
                }

                RightPanel {}
            }

            // 3. НИЖНЯЯ ПАНЕЛЬ ПЛЕЕРА (80px, десктоп) + МОБИЛЬНЫЙ ХРОМ (< 900px)
            PlayerBar {}
            MobileChrome {}

            // КОНТЕКСТНОЕ МЕНЮ ТРЕКА (...)
            if let Some(ctx) = context_menu.read().clone() {
                {
                    let left = ctx.x.clamp(12.0, 980.0);
                    let top = ctx.y.clamp(12.0, 560.0);
                    let liked = state.is_liked(&ctx.track.id);
                    let tr_q = ctx.track.clone();
                    let tr_rad = ctx.track.clone();
                    let tr_art = ctx.track.artist.clone();
                    let tr_aid = Some(ctx.track.artist_id.clone());
                    let tr_alb = ctx.track.clone();
                    let tr_like = ctx.track.clone();
                    rsx! {
                        div {
                            class: "ctx-backdrop",
                            onclick: move |_| context_menu.set(None),
                        }
                        div {
                            class: "ctx-menu",
                            style: "left:{left}px;top:{top}px;",
                            button {
                                class: "menu-item",
                                onclick: move |_| {
                                    context_menu.set(None);
                                    state.add_to_queue(tr_q.clone());
                                },
                                "Добавить в очередь"
                            }
                            button {
                                class: "menu-item",
                                onclick: move |_| {
                                    context_menu.set(None);
                                    state.start_radio_for_track(tr_rad.clone());
                                },
                                "К радио по треку"
                            }
                            div { class: "menu-sep" }
                            button {
                                class: "menu-item",
                                onclick: move |_| {
                                    context_menu.set(None);
                                    state.open_artist(tr_art.clone(), tr_aid.clone());
                                },
                                "К исполнителю"
                            }
                            button {
                                class: "menu-item",
                                onclick: move |_| {
                                    context_menu.set(None);
                                    state.open_album_for_track(tr_alb.clone());
                                },
                                "К альбому"
                            }
                            div { class: "menu-sep" }
                            button {
                                class: "menu-item",
                                onclick: move |_| {
                                    context_menu.set(None);
                                    state.toggle_like(tr_like.clone());
                                },
                                if liked { "Удалить из любимых треков" } else { "Добавить в любимые треки" }
                            }
                        }
                    }
                }
            }

            // ЧИСТЫЙ ДВУХДЕКОВЫЙ HTML5 <audio> ДВИЖОК (JioSaavn / yt-dlp / InnerTube / Piped через Range-прокси 127.0.0.1, без iframe!)
            audio { id: "sp-audio-0", crossorigin: "anonymous", preload: "auto", style: "display:none;" }
            audio { id: "sp-audio-1", crossorigin: "anonymous", preload: "auto", style: "display:none;" }

            // СКРЫТЫЕ ТРИГГЕРЫ СИНХРОНИЗАЦИИ UI С ДВУХДЕКОВЫМ ДВИЖКОМ
            button {
                id: "sp-state-playing",
                style: "display:none;",
                onclick: move |_| {
                    let mut p = state.is_playing;
                    p.set(true);
                }
            }
            button {
                id: "sp-state-paused",
                style: "display:none;",
                onclick: move |_| {
                    let mut p = state.is_playing;
                    p.set(false);
                }
            }
            button {
                id: "sp-crossfade-advance",
                style: "display:none;",
                onclick: move |_| {
                    let mut current_idx = state.current_idx;
                    let mut current_track = state.current_track;
                    let mut current_artist_summary = state.current_artist_summary;
                    let mut current_lyrics = state.current_lyrics;
                    let mut lyrics_loading = state.lyrics_loading;
                    let mut current_clip = state.current_clip;
                    let mut clip_loading = state.clip_loading;
                    let mut recent_tracks = state.recent_tracks;
                    let mut queue = state.queue;
                    let cur_opt = *current_idx.read();
                    if let Some(idx) = cur_opt {
                        let gen = *state.play_gen.read();
                        let list = queue.read().clone();
                        if let Some(next_tr) = list.get(idx + 1).cloned() {
                            current_idx.set(Some(idx + 1));
                            current_track.set(Some(next_tr.clone()));
                            current_lyrics.set(None);
                            lyrics_loading.set(true);
                            current_clip.set(None);
                            clip_loading.set(false);

                            let mut rec = recent_tracks.read().clone();
                            rec.retain(|t| t.id != next_tr.id);
                            rec.insert(0, next_tr.clone());
                            rec.truncate(20);
                            recent_tracks.set(rec);

                            let next_art = next_tr.artist.clone();
                            let next_art_id = if artist::is_valid_spotify_id(&next_tr.artist_id) {
                                Some(next_tr.artist_id.clone())
                            } else {
                                build_artist_id_map(&state.liked_cache.read(), &queue.read())
                                    .get(&artist::primary_artist_name(&next_tr.artist).to_lowercase())
                                    .cloned()
                            };
                            spawn(async move {
                                let sum =
                                    artist::fetch_artist_summary(&next_art, next_art_id.as_deref())
                                        .await;
                                if *state.play_gen.read() == gen {
                                    current_artist_summary.set(sum);
                                }
                            });

                            let lyr_art = next_tr.artist.clone();
                            let lyr_title = next_tr.title.clone();
                            let lyr_dur = next_tr.duration_ms / 1000;
                            spawn(async move {
                                let lyr = lyrics::fetch_lyrics(&lyr_art, &lyr_title, lyr_dur).await;
                                if *state.play_gen.read() == gen {
                                    current_lyrics.set(lyr);
                                    lyrics_loading.set(false);
                                }
                            });

                            if let Some(after_tr) = list.get(idx + 2).cloned() {
                                spawn(async move {
                                    if let Ok(sourced) = audio_source::resolve_audio_url(
                                        &after_tr.id,
                                        &after_tr.artist,
                                        &after_tr.title,
                                        after_tr.duration_ms,
                                    )
                                    .await
                                    {
                                        if *state.play_gen.read() != gen {
                                            return;
                                        }
                                        if let Ok(j) = serde_json::to_string(&sourced) {
                                            let _ = document::eval(&format!(
                                                "window.__spDeck?.preloadNext({j}, {gen})"
                                            ));
                                        }
                                    }
                                });
                            } else if *state.autoplay_wave.read() {
                                if let Some(tok) = state.token.read().clone() {
                                    spawn(async move {
                                        if let Ok(more) =
                                            library::get_radio_for_track(&next_tr, &tok).await
                                        {
                                            if *state.play_gen.read() != gen || more.is_empty() {
                                                return;
                                            }
                                            let first_more = more[0].clone();
                                            let mut q = queue.read().clone();
                                            q.extend(more);
                                            queue.set(q);
                                            if let Ok(sourced) = audio_source::resolve_audio_url(
                                                &first_more.id,
                                                &first_more.artist,
                                                &first_more.title,
                                                first_more.duration_ms,
                                            )
                                            .await
                                            {
                                                if *state.play_gen.read() != gen {
                                                    return;
                                                }
                                                if let Ok(j) = serde_json::to_string(&sourced) {
                                                    let _ = document::eval(&format!(
                                                        "window.__spDeck?.preloadNext({j}, {gen})"
                                                    ));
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
            input {
                id: "sp-audio-error-input",
                style: "display:none;",
                oninput: move |ev| {
                    let mut p = state.is_playing;
                    let mut e = state.is_err;
                    let mut s = state.status;
                    p.set(false);
                    e.set(true);
                    let msg = ev.value();
                    s.set(if msg.trim().is_empty() {
                        "Не удалось воспроизвести трек (источники не ответили).".into()
                    } else {
                        msg
                    });
                }
            }
            button {
                id: "sp-ended-trigger",
                style: "display:none;",
                onclick: move |_| state.on_track_ended(),
            }

            // МОДАЛКА ВХОДА В SPOTIFY
            if *show_login_modal.read() {
                div { class: "modal-bg",
                    div { class: "modal",
                        h3 { "Вход в Spotify" }
                        p { "Медиатека (плейлисты, любимые треки, поиск) загружается из твоего аккаунта Spotify." }
                        button {
                            class: "green-pill-btn",
                            style: "justify-content:center;padding:12px 18px;font-size:14px;",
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
                        p { style: "font-size:12px;color:#a7a7a7;margin-top:6px;", "Официальный OAuth 2.0 PKCE (свой Client ID из Developer Dashboard):" }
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
                            button {
                                class: "pill",
                                onclick: move |_| {
                                    auth::clear_session();
                                    webapi::clear_web_session();
                                    token.set(None);
                                    user_name.set(None);
                                    show_login_modal.set(false);
                                },
                                "Выйти"
                            }
                            button { class: "pill", onclick: move |_| show_login_modal.set(false), "Закрыть" }
                        }
                    }
                }
            }

            // МОДАЛКА АВТООБНОВЛЕНИЯ ЛАУНЧЕРА
            if *show_update_modal.read() {
                div { class: "modal-bg",
                    div { class: "modal",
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
                        if let Some(upd) = state.available_update.read().clone() {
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
