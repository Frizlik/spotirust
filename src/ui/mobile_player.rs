use crate::ui::icons::*;
use crate::ui::{accent_color_for, extract_library_artists, AppState, Page, RepeatMode};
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
            div { class: "center-pad", style: "padding-top:16px;",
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
                        img { class: "cover", src: "{pl.cover_url}" }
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
                                        img { class: "cover round", src: "{cov}" }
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
    let mut autoplay_wave = state.autoplay_wave;

    let cur_page = state.current_page();
    let cur_track = state.current_track.read().clone();
    let is_playing = *state.is_playing.read();
    let shuffle_on = *state.shuffle_enabled.read();
    let repeat_mode = *state.repeat_mode.read();
    let repeat_on = repeat_mode != RepeatMode::Off;
    let wave_on = *autoplay_wave.read();
    let source_badge = state.current_audio_badge.read().clone();
    let np_open = *show_np.read();

    rsx! {
        // Плавающий мини-плеер над нижней навигацией
        if let Some(tr) = cur_track.clone() {
            {
                let liked = state.is_liked(&tr.id);
                let tr_like = tr.clone();
                rsx! {
                    div {
                        class: "mobile-mini-player",
                        onclick: move |_| show_np.set(true),
                        img { class: "cover", style: "width:42px;height:42px;", src: "{tr.cover_url}" }
                        div { class: "meta",
                            div { class: "title", "{tr.title}" }
                            div { class: "sub", "{tr.artist}" }
                        }
                        button {
                            class: if liked { "icon-btn on" } else { "icon-btn" },
                            onclick: move |ev| {
                                ev.stop_propagation();
                                state.toggle_like(tr_like.clone());
                            },
                            HeartIcon { size: 19, filled: liked }
                        }
                        button {
                            class: "icon-btn",
                            style: "color:#fff;",
                            onclick: move |ev| {
                                ev.stop_propagation();
                                state.toggle_play();
                            },
                            if is_playing { PauseIcon { size: 22 } } else { PlayIcon { size: 22 } }
                        }
                        div { class: "mobile-mini-bar",
                            div { id: "mob-mini-fill", class: "mobile-mini-fill" }
                        }
                    }
                }
            }
        }

        // Фиксированная мобильная навигация Spotify (3 вкладки с SVG-иконками)
        div { class: "mobile-nav",
            button {
                class: if cur_page == Page::Home { "nav-item active" } else { "nav-item" },
                onclick: move |_| state.navigate(Page::Home),
                HomeIcon { size: 22, filled: cur_page == Page::Home }
                span { "Главная" }
            }
            button {
                class: if cur_page == Page::Search { "nav-item active" } else { "nav-item" },
                onclick: move |_| state.navigate(Page::Search),
                SearchIcon { size: 22 }
                span { "Поиск" }
            }
            button {
                class: if cur_page == Page::Library || cur_page == Page::Playlist { "nav-item active" } else { "nav-item" },
                onclick: move |_| state.navigate(Page::Library),
                LibraryIcon { size: 22, filled: cur_page == Page::Library || cur_page == Page::Playlist }
                span { "Медиатека" }
            }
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
                    let lyr_preview = state.current_lyrics.read().as_ref().map(|l| {
                        if l.instrumental {
                            "Инструментальная композиция".to_string()
                        } else if !l.synced.is_empty() {
                            l.synced.iter().take(6).map(|(_, s)| s.as_str()).collect::<Vec<_>>().join("\n")
                        } else {
                            l.plain.lines().take(6).collect::<Vec<_>>().join("\n")
                        }
                    });
                    rsx! {
                        div {
                            class: "mob-np-overlay",
                            style: "background: linear-gradient(180deg, {accent} 0%, #151515 58%, #121212 100%);",
                            div { class: "mob-np-top",
                                button {
                                    class: "icon-btn",
                                    style: "color:#fff;",
                                    onclick: move |_| show_np.set(false),
                                    ChevronDown { size: 24 }
                                }
                                div { style: "text-align:center;",
                                    div { style: "font-size:11px;text-transform:uppercase;letter-spacing:0.8px;color:rgba(255,255,255,0.75);", "СЕЙЧАС ИГРАЕТ" }
                                    div { style: "font-size:13px;font-weight:700;", "{state.queue_title}" }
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
                                div { style: "min-width:0;",
                                    div { style: "font-size:22px;font-weight:900;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;", "{tr.title}" }
                                    div {
                                        class: "right-track-artist",
                                        onclick: move |_| {
                                            show_np.set(false);
                                            state.open_artist(art_click.clone(), art_id.clone());
                                        },
                                        "{tr.artist}"
                                    }
                                }
                                button {
                                    class: if liked { "icon-btn on" } else { "icon-btn" },
                                    onclick: move |_| state.toggle_like(tr_like.clone()),
                                    HeartIcon { size: 24, filled: liked }
                                }
                            }

                            div { style: "max-width:360px;width:100%;margin:0 auto;display:flex;flex-direction:column;gap:6px;",
                                input {
                                    id: "mob-scrub",
                                    class: "sp-range imm-scrub",
                                    r#type: "range",
                                    min: "0",
                                    max: "100",
                                    value: "0",
                                    oninput: move |e| {
                                        let val = e.value();
                                        let _ = document::eval(&format!(
                                            "const el=document.getElementById('mob-scrub');if(el)el.style.setProperty('--pct','{val}%');window.__spDeck?.seek({val})"
                                        ));
                                    }
                                }
                                div { style: "display:flex;justify-content:space-between;font-size:12px;color:#b3b3b3;",
                                    span { id: "mob-cur", "0:00" }
                                    span { id: "mob-dur", "{dur_text}" }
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
                                    onclick: move |_| state.play_prev_track(),
                                    PrevIcon { size: 28 }
                                }
                                button {
                                    class: "mob-np-play",
                                    onclick: move |_| state.toggle_play(),
                                    if is_playing {
                                        PauseIcon { size: 26, color: "#000000" }
                                    } else {
                                        PlayIcon { size: 26, color: "#000000" }
                                    }
                                }
                                button {
                                    class: "ctrl-btn",
                                    style: "color:#fff;",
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

                            // Удобные доп. действия для Android 16 (Волна + Источник)
                            div { style: "display:flex;align-items:center;justify-content:center;gap:10px;max-width:360px;width:100%;margin:-4px auto 0;flex-wrap:wrap;",
                                button {
                                    class: if wave_on { "action-pill-btn on" } else { "action-pill-btn" },
                                    style: "min-height:36px;",
                                    onclick: move |_| {
                                        let cur = *autoplay_wave.read();
                                        autoplay_wave.set(!cur);
                                        state.persist_config();
                                    },
                                    WaveIcon { size: 15 }
                                    span { "Моя волна" }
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

                            // Карточка текста песни прямо под кнопками
                            div {
                                class: "lyrics-card-mini",
                                style: "max-width:360px;width:100%;margin:6px auto 0;padding:16px;",
                                onclick: move |_| {
                                    show_np.set(false);
                                    state.navigate(Page::Lyrics);
                                },
                                div { style: "display:flex;justify-content:space-between;align-items:center;",
                                    span { style: "font-size:14px;font-weight:800;", "Текст песни" }
                                    span { style: "font-size:12px;font-weight:700;opacity:0.85;", "На весь экран" }
                                }
                                if let Some(prev) = lyr_preview {
                                    div { class: "lyrics-card-mini-text", style: "font-size:15px;-webkit-line-clamp:6;", "{prev}" }
                                } else {
                                    div { class: "lyrics-card-mini-text", style: "opacity:0.7;", "Открыть экран текста песни" }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
