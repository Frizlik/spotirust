use crate::ui::icons::*;
use crate::ui::{
    accent_color_for, extract_library_artists, thumb_cover_url, AppState, Page, RepeatMode,
    SleepTimerMode,
};
use dioxus::prelude::*;

/// Экран «Моя медиатека» для мобильной версии (< 900px)
#[component]
pub fn MobileLibraryView() -> Element {
    let state = use_context::<AppState>();
    let cur_prov = *state.active_provider.read();
    let other_prov = cur_prov.other();
    let liked_title = if cur_prov == crate::auth::ActiveProvider::Yandex {
        "Мне нравится"
    } else {
        "Любимые треки"
    };
    let prov_label = if cur_prov == crate::auth::ActiveProvider::Yandex {
        "Яндекс"
    } else {
        "Spotify"
    };
    let liked_count = state.liked_cache.read().len();
    let playlists = state.playlists.read().clone();
    let artists = extract_library_artists(&state.liked_cache.read(), &state.queue.read());

    rsx! {
        div { class: "center-scroll",
            div { class: "center-pad mob-safe-top", style: "padding-top:16px;",
                div { style: "display:flex;align-items:center;justify-content:space-between;gap:8px;margin-bottom:14px;",
                    div { class: "section-title", "Моя медиатека" }
                    div { style: "display:flex;align-items:center;gap:6px;",
                        button {
                            class: "pill",
                            style: if cur_prov == crate::auth::ActiveProvider::Yandex {
                                "padding:5px 10px;font-size:11px;font-weight:800;background:rgba(255,204,0,0.2);color:#FFCC00;"
                            } else {
                                "padding:5px 10px;font-size:11px;font-weight:800;background:rgba(29,185,84,0.2);color:#1DB954;"
                            },
                            title: "Сменить платформу (Spotify ↔ Яндекс)",
                            onclick: move |_| state.switch_provider(other_prov),
                            "{prov_label}"
                        }
                        button {
                            class: "icon-btn",
                            title: "Статистика",
                            onclick: move |_| state.navigate(Page::Stats),
                            StatsChartIcon { size: 20 }
                        }
                        button {
                            class: "icon-btn",
                            title: "Настройки",
                            onclick: move |_| state.navigate(Page::Settings),
                            SettingsIcon { size: 20 }
                        }
                    }
                }

                div { class: "row", onclick: move |_| state.open_liked(false),
                    div { class: "liked-box", WhiteHeartIcon { size: 19 } }
                    div { class: "meta",
                        div { class: "title", "{liked_title}" }
                        div { class: "sub",
                            PinIcon { size: 11 }
                            span { "Плейлист • {liked_count} треков" }
                        }
                    }
                }

                for (pl, pl_click) in playlists.into_iter().map(|p| (p.clone(), p)) {
                    div {
                        key: "mob-pl-{pl.id}",
                        class: "row",
                        onclick: move |_| state.open_playlist(pl_click.clone(), false),
                        img { class: "cover", src: "{thumb_cover_url(&pl.cover_url, true)}", loading: "lazy", decoding: "async" }
                        div { class: "meta",
                            div { class: "title", "{pl.name}" }
                            div { class: "sub", "Плейлист • {pl.owner}" }
                        }
                    }
                }

                if !artists.is_empty() {
                    div { class: "section-head",
                        div { class: "section-title", style: "font-size:18px;", "Исполнители" }
                    }
                    for (aname, sp_id, cov) in artists.into_iter().take(12) {
                        {
                            let a_click = aname.clone();
                            let id_click = sp_id.clone();
                            let initial = aname.chars().next().unwrap_or('A');
                            rsx! {
                                div {
                                    key: "mob-ar-{aname}",
                                    class: "row",
                                    onclick: move |_| state.open_artist(a_click.clone(), id_click.clone()),
                                    if !cov.is_empty() {
                                        img { class: "cover round", src: "{thumb_cover_url(&cov, true)}", loading: "lazy", decoding: "async" }
                                    } else {
                                        div {
                                            class: "cover round",
                                            style: "display:flex;align-items:center;justify-content:center;font-weight:800;color:#1DB954;background:#262626;",
                                            "{initial}"
                                        }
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
            }
        }
    }
}

/// Плавающий мини-плеер + фиксированная нижняя 3-вкладочная навигация + полноэкранный Now Playing (< 900px)
#[component]
pub fn MobileChrome() -> Element {
    let state = use_context::<AppState>();
    let mut show_np = state.show_mobile_now_playing;
    let mut show_profile_menu = state.show_profile_menu;
    let mut show_login_modal = state.show_login_modal;
    let mut show_mob_sleep = use_signal(|| false);
    let mut scrub_time = use_signal(|| Option::<f64>::None);

    let cur_page = state.current_page();
    let cinema_player_open = *state.cinema_player_open.read();
    if cinema_player_open {
        return rsx! {};
    }
    let can_back = state.can_go_back()
        && !matches!(cur_page, Page::Home | Page::Search | Page::Library | Page::Cinema | Page::Lyrics);
    let cur_track = state.current_track.read().clone();
    let is_playing = *state.is_playing.read();
    let is_loading_track = *state.is_loading_track.read();
    let shuffle_on = *state.shuffle_enabled.read();
    let repeat_mode = *state.repeat_mode.read();
    let repeat_on = repeat_mode != RepeatMode::Off;
    let wave_on = *state.autoplay_wave.read();
    let sleep_mode = *state.sleep_timer.read();
    let sleep_rem = *state.sleep_remaining_secs.read();
    let sleep_active = sleep_mode != SleepTimerMode::Off;
    let sleep_label = match sleep_mode {
        SleepTimerMode::Off => "Таймер сна".to_string(),
        SleepTimerMode::UntilUnix(_) => format!("{:02}:{:02}", sleep_rem / 60, sleep_rem % 60),
        SleepTimerMode::EndOfTrack => "До конца трека".to_string(),
    };
    let mob_sleep_open = *show_mob_sleep.read();
    let source_badge = state.current_audio_badge.read().clone();
    let np_open = *show_np.read();
    let profile_open = *show_profile_menu.read();
    let is_logged_in = state.token.read().is_some();
    let display_name = state
        .user_name
        .read()
        .clone()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "Гость".to_string());
    let cur_prov = *state.active_provider.read();
    let other_prov = cur_prov.other();

    rsx! {
        // Защитная подложка под часы и Dynamic Island, чтобы скроллящийся контент не наезжал на статус-бар
        div { class: "mob-status-shield" }

        // Плавающая кнопка «Назад» на вложенных экранах (плейлист / артист / альбом / настройки)
        if can_back {
            button {
                class: "mob-back-fab",
                title: "Назад",
                onclick: move |_| state.go_back(),
                ChevronLeft { size: 20 }
            }
        }

        // Мобильное меню профиля (открывается по тапу на круглую аватарку на Главной)
        if profile_open {
            div {
                class: "mob-profile-backdrop",
                onclick: move |_| show_profile_menu.set(false),
            }
            div { class: "mob-profile-sheet",
                div { class: "sheet-grabber" }
                div { style: "display:flex;align-items:center;justify-content:space-between;gap:12px;margin-bottom:4px;",
                    div { style: "min-width:0;",
                        div { style: "font-size:18px;font-weight:800;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;", "{display_name}" }
                        div { style: "font-size:12px;color:var(--text-subdued);margin-top:2px;",
                            "{cur_prov.display_name()}"
                        }
                    }
                    button {
                        class: "icon-btn",
                        onclick: move |_| show_profile_menu.set(false),
                        CloseIcon { size: 18 }
                    }
                }
                div { class: "menu-sep" }
                if !is_logged_in {
                    button {
                        class: "green-pill-btn",
                        style: "justify-content:center;padding:10px 16px;",
                        onclick: move |_| {
                            show_profile_menu.set(false);
                            show_login_modal.set(true);
                        },
                        "Войти в аккаунт"
                    }
                }
                button {
                    class: "menu-item",
                    onclick: move |_| {
                        show_profile_menu.set(false);
                        state.switch_provider(other_prov);
                    },
                    span { "Сменить платформу (→ {other_prov.display_name()})" }
                }
                button {
                    class: "menu-item",
                    onclick: move |_| {
                        show_profile_menu.set(false);
                        state.navigate(Page::Settings);
                    },
                    span { "Настройки" }
                    SettingsIcon { size: 16 }
                }
                button {
                    class: "menu-item",
                    onclick: move |_| {
                        show_profile_menu.set(false);
                        state.navigate(Page::Stats);
                    },
                    span { "Статистика" }
                    StatsChartIcon { size: 16 }
                }
                if is_logged_in {
                    div { class: "menu-sep" }
                    button {
                        class: "menu-item",
                        style: "color:var(--text-negative);",
                        onclick: move |_| {
                            show_profile_menu.set(false);
                            state.logout_active_provider();
                        },
                        span { "Выйти" }
                    }
                }
            }
        }

        // Плавающий мини-плеер над нижней навигацией (полностью скрыт на экране текста и во вкладке «Кино»)
        if cur_page != Page::Lyrics && cur_page != Page::Cinema {
            if let Some(tr) = cur_track.clone() {
                {
                    let liked = state.is_liked(&tr.id);
                    let tr_like = tr.clone();
                    let tint = accent_color_for(&tr.title);
                    rsx! {
                        div { class: "mob-mini-shell",
                            div {
                                class: "mobile-mini-player",
                                style: "background: linear-gradient(95deg, {tint} 0%, #242424 100%);",
                                onclick: move |_| {
                                    crate::media_controls::trigger_haptic(0);
                                    show_np.set(true);
                                },
                                div { class: "mob-mini-viewport",
                                    div { class: "mob-mini-swipe-track",
                                        if !tr.cover_url.is_empty() {
                                            img { class: "mob-mini-cover", src: "{thumb_cover_url(&tr.cover_url, true)}", decoding: "async" }
                                        } else {
                                            div { class: "mob-mini-cover cover-fallback", MusicNoteIcon { size: 18 } }
                                        }
                                        div { class: "mob-mini-meta",
                                            div { class: "mob-mini-title", "{tr.title}" }
                                            div { class: "mob-mini-sub", "{tr.artist}" }
                                        }
                                    }
                                }
                                div { class: "mob-mini-actions",
                                    button {
                                        class: if liked { "icon-btn on" } else { "icon-btn" },
                                        style: "flex-shrink:0;",
                                        onclick: move |ev| {
                                            ev.stop_propagation();
                                            state.toggle_like(tr_like.clone());
                                        },
                                        HeartIcon { size: 19, filled: liked }
                                    }
                                    button {
                                        class: "icon-btn",
                                        style: "color:#fff;flex-shrink:0;",
                                        onclick: move |ev| {
                                            ev.stop_propagation();
                                            state.toggle_play();
                                        },
                                        if is_loading_track {
                                            span { class: "sp-btn-spinner light" }
                                        } else if is_playing {
                                            PauseIcon { size: 22 }
                                        } else {
                                            PlayIcon { size: 22 }
                                        }
                                    }
                                }
                                div { class: "mobile-mini-bar",
                                    div { id: "mob-mini-fill", class: "mobile-mini-fill" }
                                }
                            }
                        }
                    }
                }
            }
        }

        // Фиксированная мобильная навигация Spotify (3 вкладки с SVG-иконками)
        div { class: "mobile-nav",
            button {
                class: if cur_page == Page::Home { "nav-item active" } else { "nav-item" },
                onclick: move |_| {
                    crate::media_controls::trigger_haptic(0);
                    state.navigate(Page::Home);
                },
                HomeIcon { size: 22, filled: cur_page == Page::Home }
                span { "Главная" }
            }
            button {
                class: if cur_page == Page::Search { "nav-item active" } else { "nav-item" },
                onclick: move |_| {
                    crate::media_controls::trigger_haptic(0);
                    state.navigate(Page::Search);
                },
                SearchIcon { size: 22 }
                span { "Поиск" }
            }
            button {
                class: if cur_page == Page::Library || cur_page == Page::Playlist { "nav-item active" } else { "nav-item" },
                onclick: move |_| {
                    crate::media_controls::trigger_haptic(0);
                    state.navigate(Page::Library);
                },
                LibraryIcon { size: 22, filled: cur_page == Page::Library || cur_page == Page::Playlist }
                span { "Медиатека" }
            }
            button {
                class: if cur_page == Page::Cinema { "nav-item active" } else { "nav-item" },
                onclick: move |_| {
                    crate::media_controls::trigger_haptic(0);
                    state.navigate(Page::Cinema);
                },
                CinemaIcon { size: 22 }
                span { "Кино" }
            }
        }

        // Скрытый триггер закрытия Now Playing после жеста свайпа вниз
        button {
            id: "sp-close-mob-np",
            style: "position:fixed;left:-9999px;top:-9999px;width:1px;height:1px;opacity:0;pointer-events:none;",
            onclick: move |_| show_np.set(false),
        }

        // Полноэкранный мобильный экран Now Playing
        if np_open {
            if let Some(tr) = cur_track {
                {
                    let accent = accent_color_for(&tr.title);
                    let liked = state.is_liked(&tr.id);
                    let tr_like = tr.clone();
                    let art_click = tr.artist.clone();
                    let art_id = Some(tr.artist_id.clone());
                    let dur_text = tr.duration_str();
                    let lyr_info = state.current_lyrics.read().as_ref().map(|l| {
                        let src_badge = if l.source.is_empty() {
                            "LRCLIB".to_string()
                        } else {
                            l.source.clone()
                        };
                        let text = if l.instrumental {
                            "Инструментальная композиция".to_string()
                        } else if !l.synced.is_empty() {
                            l.synced.iter().map(|(_, s)| s.as_str()).collect::<Vec<_>>().join("\n")
                        } else {
                            l.plain.clone()
                        };
                        (src_badge, text)
                    });
                    rsx! {
                        div {
                            class: "mob-np-overlay",
                            style: "background: linear-gradient(180deg, {accent} 0%, #151515 58%, #121212 100%);",
                            div { class: "sheet-grabber" }
                            div { class: "mob-np-top",
                                button {
                                    class: "icon-btn",
                                    style: "color:#fff;",
                                    onclick: move |_| show_np.set(false),
                                    ChevronDown { size: 24 }
                                }
                                div { style: "text-align:center;min-width:0;padding:0 8px;",
                                    div { style: "font-size:11px;text-transform:uppercase;letter-spacing:0.8px;color:rgba(255,255,255,0.75);", "СЕЙЧАС ИГРАЕТ" }
                                    div { style: "font-size:13px;font-weight:700;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;", "{state.queue_title}" }
                                }
                                button {
                                    class: "icon-btn",
                                    style: "color:#fff;",
                                    onclick: move |_| {
                                        show_np.set(false);
                                        state.navigate(Page::Lyrics);
                                    },
                                    LyricsIcon { size: 20 }
                                }
                            }

                            img { class: "mob-np-cover", src: "{tr.cover_url}" }

                            div { style: "display:flex;align-items:center;justify-content:space-between;gap:12px;max-width:360px;width:100%;margin:0 auto;",
                                div { style: "min-width:0;flex:1;",
                                    div { style: "font-size:22px;font-weight:900;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;", "{tr.title}" }
                                    div {
                                        class: "right-track-artist",
                                        style: "white-space:nowrap;overflow:hidden;text-overflow:ellipsis;max-width:100%;",
                                        onclick: move |_| {
                                            show_np.set(false);
                                            state.open_artist(art_click.clone(), art_id.clone());
                                        },
                                        "{tr.artist}"
                                    }
                                }
                                button {
                                    class: if liked { "icon-btn on" } else { "icon-btn" },
                                    style: "flex-shrink:0;",
                                    onclick: move |_| state.toggle_like(tr_like.clone()),
                                    HeartIcon { size: 24, filled: liked }
                                }
                            }

                            {
                                let dur_sec_total = (tr.duration_ms as f64) / 1000.0;
                                let active_scrub = *scrub_time.read();
                                let is_scrubbing = active_scrub.is_some();
                                let scrub_label = active_scrub.filter(|&sec| sec >= 0.0).map(|sec| {
                                    let s = sec.max(0.0).floor() as u64;
                                    format!("{}:{:02}", s / 60, s % 60)
                                });
                                rsx! {
                                    div {
                                        style: "max-width:360px;width:100%;margin:0 auto;display:flex;flex-direction:column;gap:4px;",
                                        div {
                                            id: "mob-scrub-wrap",
                                            class: if is_scrubbing { "mob-scrub-wrap scrubbing" } else { "mob-scrub-wrap" },
                                            input {
                                                id: "mob-scrub",
                                                class: "sp-range imm-scrub",
                                                r#type: "range",
                                                min: "0",
                                                max: "1000",
                                                step: "1",
                                                value: "0",
                                                onpointerdown: move |_| {
                                                    if scrub_time.read().is_none() {
                                                        scrub_time.set(Some(-1.0));
                                                    }
                                                    let _ = document::eval("window.__spDeck?.setMobScrubbing?.(true)");
                                                },
                                                ontouchstart: move |_| {
                                                    if scrub_time.read().is_none() {
                                                        scrub_time.set(Some(-1.0));
                                                    }
                                                    let _ = document::eval("window.__spDeck?.setMobScrubbing?.(true)");
                                                },
                                                oninput: move |e| {
                                                    if let Ok(raw) = e.value().parse::<f64>() {
                                                        let pct = (raw / 10.0).clamp(0.0, 100.0);
                                                        let eff_dur = if dur_sec_total > 0.0 { dur_sec_total } else { 0.0 };
                                                        let sec = (pct / 100.0) * eff_dur;
                                                        scrub_time.set(Some(sec));
                                                        let _ = document::eval(&format!(
                                                            "window.__spDeck?.previewMobScrub?.({pct:.3}, {sec:.3});"
                                                        ));
                                                    }
                                                },
                                                onpointerup: move |_| {
                                                    let cur_opt = *scrub_time.read();
                                                    scrub_time.set(None);
                                                    if let Some(sec) = cur_opt {
                                                        if sec >= 0.0 {
                                                            let _ = document::eval(&format!(
                                                                "window.__spDeck?.commitMobScrub?.({sec:.3}, {dur_sec_total:.2});"
                                                            ));
                                                            state.seek_to_sec(sec, None);
                                                        } else {
                                                            let _ = document::eval("window.__spDeck?.setMobScrubbing?.(false)");
                                                        }
                                                    }
                                                },
                                                ontouchend: move |_| {
                                                    let cur_opt = *scrub_time.read();
                                                    scrub_time.set(None);
                                                    if let Some(sec) = cur_opt {
                                                        if sec >= 0.0 {
                                                            let _ = document::eval(&format!(
                                                                "window.__spDeck?.commitMobScrub?.({sec:.3}, {dur_sec_total:.2});"
                                                            ));
                                                            state.seek_to_sec(sec, None);
                                                        } else {
                                                            let _ = document::eval("window.__spDeck?.setMobScrubbing?.(false)");
                                                        }
                                                    }
                                                },
                                                onpointercancel: move |_| {
                                                    scrub_time.set(None);
                                                    let _ = document::eval("window.__spDeck?.setMobScrubbing?.(false)");
                                                },
                                                onchange: move |e| {
                                                    let cur_opt = *scrub_time.read();
                                                    scrub_time.set(None);
                                                    if let Ok(raw) = e.value().parse::<f64>() {
                                                        let pct = (raw / 10.0).clamp(0.0, 100.0);
                                                        let sec = (pct / 100.0) * dur_sec_total;
                                                        // Если pointerup/touchend уже зафиксировал этот seek — не дублируем
                                                        if cur_opt.is_some() {
                                                            let _ = document::eval(&format!(
                                                                "window.__spDeck?.commitMobScrub?.({sec:.3}, {dur_sec_total:.2});"
                                                            ));
                                                            state.seek_to_sec(sec, None);
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                        div { style: "display:flex;justify-content:space-between;font-size:12px;color:#b3b3b3;font-variant-numeric:tabular-nums;",
                                            if let Some(lbl) = scrub_label {
                                                span { id: "mob-cur", style: "color:#fff;font-weight:600;", "{lbl}" }
                                            } else {
                                                span { id: "mob-cur", "0:00" }
                                            }
                                            span { id: "mob-dur", "{dur_text}" }
                                        }
                                    }
                                }
                            }

                            div { class: "mob-np-controls",
                                button {
                                    class: if shuffle_on { "ctrl-btn on" } else { "ctrl-btn" },
                                    title: if shuffle_on { "Перемешивание включено" } else { "Перемешать очередь" },
                                    onclick: move |_| state.toggle_shuffle(),
                                    ShuffleIcon { size: 22 }
                                }
                                button {
                                    class: "ctrl-btn",
                                    style: "color:#fff;",
                                    "data-sp-play-track": "1",
                                    onclick: move |_| state.play_prev_track(),
                                    PrevIcon { size: 28 }
                                }
                                button {
                                    class: "mob-np-play",
                                    onclick: move |_| state.toggle_play(),
                                    if is_loading_track {
                                        span { class: "sp-btn-spinner dark lg" }
                                    } else if is_playing {
                                        PauseIcon { size: 28, color: "#000000" }
                                    } else {
                                        PlayIcon { size: 28, color: "#000000" }
                                    }
                                }
                                button {
                                    class: "ctrl-btn",
                                    style: "color:#fff;",
                                    "data-sp-play-track": "1",
                                    onclick: move |_| state.play_next_track(),
                                    NextIcon { size: 28 }
                                }
                                button {
                                    class: if repeat_on { "ctrl-btn on" } else { "ctrl-btn" },
                                    title: match repeat_mode {
                                        RepeatMode::Off => "Повтор выключен",
                                        RepeatMode::All => "Повтор очереди",
                                        RepeatMode::One => "Повтор одного трека",
                                    },
                                    onclick: move |_| state.cycle_repeat_mode(),
                                    if repeat_mode == RepeatMode::One {
                                        RepeatOneIcon { size: 22 }
                                    } else {
                                        RepeatIcon { size: 22 }
                                    }
                                }
                            }

                            // Удобные доп. действия (Радио по треку + Таймер сна + Источник)
                            div { style: "display:flex;align-items:center;justify-content:center;gap:8px;max-width:360px;width:100%;margin:-4px auto 0;flex-wrap:wrap;",
                                button {
                                    class: if wave_on { "action-pill-btn on" } else { "action-pill-btn" },
                                    style: "min-height:36px;",
                                    onclick: move |_| state.set_autoplay_wave(!wave_on),
                                    WaveIcon { size: 15 }
                                    span { "Autoplay" }
                                }
                                button {
                                    class: if sleep_active { "action-pill-btn on" } else { "action-pill-btn" },
                                    style: "min-height:36px;",
                                    onclick: move |_| {
                                        let cur = *show_mob_sleep.read();
                                        show_mob_sleep.set(!cur);
                                    },
                                    SleepTimerIcon { size: 15 }
                                    span { "{sleep_label}" }
                                }
                                button {
                                    class: "action-pill-btn",
                                    style: "min-height:36px;",
                                    onclick: move |_| state.open_source_picker(),
                                    SourceSwitchIcon { size: 15 }
                                    span {
                                        if !source_badge.is_empty() {
                                            "{source_badge}"
                                        } else {
                                            "Источник"
                                        }
                                    }
                                }
                            }

                            if mob_sleep_open {
                                div {
                                    style: "display:flex;flex-wrap:wrap;justify-content:center;gap:6px;max-width:360px;width:100%;margin:4px auto 0;padding:10px;border-radius:12px;background:rgba(0,0,0,0.34);border:1px solid rgba(255,255,255,0.12);",
                                    for mins in [15u64, 30, 60] {
                                        button {
                                            key: "mob-sleep-{mins}",
                                            class: "pill",
                                            onclick: move |_| {
                                                state.set_sleep_timer_minutes(mins);
                                                show_mob_sleep.set(false);
                                            },
                                            "{mins} мин"
                                        }
                                    }
                                    button {
                                        class: if sleep_mode == SleepTimerMode::EndOfTrack { "pill active" } else { "pill" },
                                        onclick: move |_| {
                                            state.set_sleep_timer_end_of_track();
                                            show_mob_sleep.set(false);
                                        },
                                        "До конца трека"
                                    }
                                    button {
                                        class: "pill",
                                        style: if sleep_active { "color:var(--text-negative);" } else { "" },
                                        onclick: move |_| {
                                            state.cancel_sleep_timer();
                                            show_mob_sleep.set(false);
                                        },
                                        "Выкл"
                                    }
                                }
                            }

                            // Скроллящаяся карточка текста песни (LRCLIB / Genius) прямо снизу
                            div {
                                class: "lyrics-card-mini mob-np-lyrics-card",
                                div {
                                    style: "display:flex;justify-content:space-between;align-items:center;margin-bottom:8px;",
                                    div { style: "display:flex;align-items:center;gap:8px;",
                                        span { style: "font-size:15px;font-weight:800;", "Текст песни" }
                                        if let Some((ref badge, _)) = lyr_info {
                                            span {
                                                style: "font-size:10px;font-weight:700;padding:2px 7px;border-radius:9999px;background:rgba(0,0,0,0.28);color:#fff;",
                                                "{badge}"
                                            }
                                        }
                                    }
                                    button {
                                        class: "pill",
                                        style: "padding:4px 10px;font-size:11px;background:rgba(0,0,0,0.3);color:#fff;",
                                        onclick: move |_| {
                                            show_np.set(false);
                                            state.navigate(Page::Lyrics);
                                        },
                                        "На весь экран"
                                    }
                                }
                                if let Some((_, prev)) = lyr_info {
                                    div { class: "mob-np-lyrics-scroll", "{prev}" }
                                } else {
                                    div {
                                        class: "lyrics-card-mini-text",
                                        style: "opacity:0.75;",
                                        onclick: move |_| {
                                            show_np.set(false);
                                            state.navigate(Page::Lyrics);
                                        },
                                        "Загрузить текст песни (LRCLIB / Genius)"
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
