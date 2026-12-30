use crate::ui::icons::*;
use crate::ui::{extract_library_artists, thumb_cover_url, AppState, Page, RecentItem};
use dioxus::prelude::*;

#[derive(Clone, Copy, PartialEq)]
enum HomeFilter {
    All,
    Music,
    Podcasts,
    Audiobooks,
}

#[component]
pub fn HomeView() -> Element {
    let state = use_context::<AppState>();
    let mut filter = use_signal(|| HomeFilter::All);
    let music_only = *state.music_only_mode.read();
    let raw_filter = *filter.read();
    let cur_filter = if music_only
        && matches!(raw_filter, HomeFilter::Podcasts | HomeFilter::Audiobooks)
    {
        HomeFilter::All
    } else {
        raw_filter
    };

    let display_name = state
        .user_name
        .read()
        .clone()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "Гость".to_string());
    let avatar_letter = display_name
        .chars()
        .next()
        .map(|c| c.to_uppercase().to_string())
        .unwrap_or_else(|| "S".to_string());
    let mut show_profile_menu = state.show_profile_menu;

    let playlists = state.playlists.read().clone();
    let made_for_you = state.made_for_you.read().clone();
    let new_releases = state.new_releases.read().clone();
    let recent_items = state.recent_items.read().clone();
    let lib_artists = extract_library_artists(&state.liked_cache.read(), &state.queue.read());

    let radio_cards: Vec<crate::spotify::Playlist> = if made_for_you.len() > 4 {
        made_for_you.iter().skip(4).cloned().collect()
    } else {
        made_for_you.iter().rev().cloned().collect()
    };

    rsx! {
        div { class: "center-scroll",
            div { class: "home-grad",
                // Верхние таблетки фильтров (на мобилке в одной строке с круглой аватаркой слева)
                div { class: "home-pills",
                    button {
                        class: "mob-home-avatar",
                        title: "{display_name}",
                        onclick: move |_| {
                            let cur = *show_profile_menu.read();
                            show_profile_menu.set(!cur);
                        },
                        "{avatar_letter}"
                    }
                    button {
                        class: if cur_filter == HomeFilter::All { "pill active" } else { "pill" },
                        onclick: move |_| filter.set(HomeFilter::All),
                        "Все"
                    }
                    button {
                        class: if cur_filter == HomeFilter::Music { "pill active" } else { "pill" },
                        onclick: move |_| filter.set(HomeFilter::Music),
                        "Музыка"
                    }
                    if !music_only {
                        button {
                            class: if cur_filter == HomeFilter::Podcasts { "pill active" } else { "pill" },
                            onclick: move |_| filter.set(HomeFilter::Podcasts),
                            "Подкасты"
                        }
                        button {
                            class: if cur_filter == HomeFilter::Audiobooks { "pill active" } else { "pill" },
                            onclick: move |_| filter.set(HomeFilter::Audiobooks),
                            "Аудиокниги"
                        }
                    }
                }

                if cur_filter == HomeFilter::All || cur_filter == HomeFilter::Music {
                    // Сетка быстрого доступа 2x4 (Моя волна, Любимые треки, последние плейлисты)
                    div { class: "quick-grid",
                        div {
                            class: "quick-tile",
                            "data-sp-play-track": "1",
                            onclick: move |_| state.start_my_wave(),
                            div { class: "quick-tile-box quick-tile-wave",
                                WaveIcon { size: 24 }
                            }
                            div { class: "quick-tile-name", "Моя волна" }
                            div {
                                class: "quick-play",
                                "data-sp-play-track": "1",
                                onclick: move |ev| {
                                    ev.stop_propagation();
                                    state.start_my_wave();
                                },
                                PlayIcon { size: 17, color: "#000000" }
                            }
                        }

                        div {
                            class: "quick-tile",
                            onclick: move |_| state.open_liked(false),
                            div { class: "quick-tile-box quick-tile-liked",
                                WhiteHeartIcon { size: 22 }
                            }
                            div { class: "quick-tile-name",
                                if *state.active_provider.read() == crate::auth::ActiveProvider::Yandex {
                                    "Мне нравится"
                                } else {
                                    "Любимые треки"
                                }
                            }
                            div {
                                class: "quick-play",
                                "data-sp-play-track": "1",
                                onclick: move |ev| {
                                    ev.stop_propagation();
                                    state.open_liked(true);
                                },
                                PlayIcon { size: 17, color: "#000000" }
                            }
                        }

                        for (pl, pl_open, pl_play) in playlists.iter().take(6).map(|p| (p.clone(), p.clone(), p.clone())) {
                            div {
                                key: "qt-{pl.id}",
                                class: "quick-tile",
                                onclick: move |_| state.open_playlist(pl_open.clone(), false),
                                img { src: "{thumb_cover_url(&pl.cover_url, true)}", loading: "lazy", decoding: "async" }
                                div { class: "quick-tile-name", "{pl.name}" }
                                div {
                                    class: "quick-play",
                                    "data-sp-play-track": "1",
                                    onclick: move |ev| {
                                        ev.stop_propagation();
                                        state.open_playlist(pl_play.clone(), true);
                                    },
                                    PlayIcon { size: 17, color: "#000000" }
                                }
                            }
                        }
                    }
                }
            }

            div { class: "center-pad",
                if cur_filter == HomeFilter::Podcasts || cur_filter == HomeFilter::Audiobooks {
                    div { style: "padding:40px 8px;display:flex;flex-direction:column;gap:12px;max-width:480px;",
                        div { style: "font-size:22px;font-weight:800;",
                            if cur_filter == HomeFilter::Podcasts {
                                "Подкасты"
                            } else {
                                "Аудиокниги"
                            }
                        }
                        div { style: "font-size:14px;color:#b3b3b3;line-height:1.5;",
                            "Найди любимые выпуски через Поиск или вернись на вкладку «Все» для музыки и персональных миксов."
                        }
                        div { style: "display:flex;gap:10px;margin-top:4px;",
                            button {
                                class: "white-pill-btn",
                                onclick: move |_| filter.set(HomeFilter::All),
                                "Вернуться ко «Всем»"
                            }
                            button {
                                class: "pill",
                                onclick: move |_| state.navigate(Page::Search),
                                "Открыть поиск"
                            }
                        }
                    }
                } else {
                    // 1. «Только для тебя, {Имя пользователя}»
                    div { class: "section-head", style: "margin-top:12px;",
                        div {
                            div { class: "home-eyebrow", "Только для тебя," }
                            div { class: "section-title", "{display_name}" }
                        }
                        button {
                            class: "show-all",
                            onclick: move |_| state.run_search("Daily Mix".into()),
                            "Показать все"
                        }
                    }
                    div { class: "h-scroll",
                        // Первая карточка — Моя волна
                        div {
                            class: "card",
                            "data-sp-play-track": "1",
                            onclick: move |_| state.start_my_wave(),
                            div { class: "card-img-wrap",
                                div {
                                    class: "quick-tile-wave",
                                    style: "width:148px;height:148px;border-radius:6px;box-shadow:0 8px 24px rgba(0,0,0,0.5);",
                                    WaveIcon { size: 52 }
                                }
                                div {
                                    class: "card-play",
                                    "data-sp-play-track": "1",
                                    onclick: move |ev| {
                                        ev.stop_propagation();
                                        state.start_my_wave();
                                    },
                                    PlayIcon { size: 20, color: "#000000" }
                                }
                            }
                            div { class: "card-name", "Моя волна" }
                            div { class: "card-sub", "Бесконечный поток по твоим любимым трекам" }
                        }
                        for (pl, pl_open, pl_play) in made_for_you.iter().take(10).map(|p| (p.clone(), p.clone(), p.clone())) {
                            div {
                                key: "mfy-{pl.id}",
                                class: "card",
                                onclick: move |_| state.open_playlist(pl_open.clone(), false),
                                div { class: "card-img-wrap",
                                    img { src: "{thumb_cover_url(&pl.cover_url, false)}", loading: "lazy", decoding: "async" }
                                    div {
                                        class: "card-play",
                                        "data-sp-play-track": "1",
                                        onclick: move |ev| {
                                            ev.stop_propagation();
                                            state.open_playlist(pl_play.clone(), true);
                                        },
                                        PlayIcon { size: 20, color: "#000000" }
                                    }
                                }
                                div { class: "card-name", "{pl.name}" }
                                div { class: "card-sub", "{pl.owner}" }
                            }
                        }
                    }

                    // 2. «Популярные альбомы и синглы»
                    if !new_releases.is_empty() {
                        div { class: "section-head",
                            div { class: "section-title", "Популярные альбомы и синглы" }
                            button {
                                class: "show-all",
                                onclick: move |_| state.run_search("Новые релизы".into()),
                                "Показать все"
                            }
                        }
                        div { class: "h-scroll",
                            for (alb, alb_open, alb_play) in new_releases.iter().map(|a| (a.clone(), a.clone(), a.clone())) {
                                div {
                                    key: "pop-alb-{alb.id}",
                                    class: "card",
                                    onclick: move |_| state.open_album(alb_open.clone(), String::new(), "Альбом".into(), false),
                                    div { class: "card-img-wrap",
                                        img { src: "{thumb_cover_url(&alb.cover_url, false)}", loading: "lazy", decoding: "async" }
                                        div {
                                            class: "card-play",
                                            "data-sp-play-track": "1",
                                            onclick: move |ev| {
                                                ev.stop_propagation();
                                                state.open_album(alb_play.clone(), String::new(), "Альбом".into(), true);
                                            },
                                            PlayIcon { size: 20, color: "#000000" }
                                        }
                                    }
                                    div { class: "card-name", "{alb.name}" }
                                    div { class: "card-sub", "{alb.artist}" }
                                }
                            }
                        }
                    }

                    // 3. «Популярные радиостанции»
                    if !radio_cards.is_empty() {
                        div { class: "section-head",
                            div { class: "section-title", "Популярные радиостанции" }
                            button {
                                class: "show-all",
                                "data-sp-play-track": "1",
                                onclick: move |_| state.start_my_wave(),
                                "Показать все"
                            }
                        }
                        div { class: "h-scroll",
                            for (pl, pl_open, pl_play) in radio_cards.iter().take(10).map(|p| (p.clone(), p.clone(), p.clone())) {
                                div {
                                    key: "rad-{pl.id}",
                                    class: "card",
                                    onclick: move |_| state.open_playlist(pl_open.clone(), false),
                                    div { class: "card-img-wrap",
                                        img { src: "{thumb_cover_url(&pl.cover_url, false)}", loading: "lazy", decoding: "async" }
                                        div {
                                            class: "card-play",
                                            "data-sp-play-track": "1",
                                            onclick: move |ev| {
                                                ev.stop_propagation();
                                                state.open_playlist(pl_play.clone(), true);
                                            },
                                            PlayIcon { size: 20, color: "#000000" }
                                        }
                                    }
                                    div { class: "card-name", "{pl.name}" }
                                    div { class: "card-sub", "Радио • {pl.owner}" }
                                }
                            }
                        }
                    }

                    // 4. «Недавние» (плейлисты, альбомы, треки, круглые исполнители)
                    if !recent_items.is_empty() {
                        div { class: "section-head",
                            div { class: "section-title", "Недавние" }
                            button {
                                class: "show-all",
                                onclick: move |_| state.open_liked(false),
                                "Показать все"
                            }
                        }
                        div { class: "h-scroll",
                            for (idx_r, item) in recent_items.iter().take(12).cloned().enumerate() {
                                match item {
                                    RecentItem::Playlist(pl) => {
                                        let pl_open = pl.clone();
                                        let pl_play = pl.clone();
                                        rsx! {
                                            div {
                                                key: "rec-pl-{pl.id}-{idx_r}",
                                                class: "card",
                                                onclick: move |_| state.open_playlist(pl_open.clone(), false),
                                                div { class: "card-img-wrap",
                                                    img { src: "{thumb_cover_url(&pl.cover_url, false)}", loading: "lazy", decoding: "async" }
                                                    div {
                                                        class: "card-play",
                                                        "data-sp-play-track": "1",
                                                        onclick: move |ev| {
                                                            ev.stop_propagation();
                                                            state.open_playlist(pl_play.clone(), true);
                                                        },
                                                        PlayIcon { size: 20, color: "#000000" }
                                                    }
                                                }
                                                div { class: "card-name", "{pl.name}" }
                                                div { class: "card-sub", "Плейлист • {pl.owner}" }
                                            }
                                        }
                                    }
                                    RecentItem::Artist { name, sp_id, image_url } => {
                                        let a_click = name.clone();
                                        let id_click = sp_id.clone();
                                        let a_play = name.clone();
                                        let id_play = sp_id.clone();
                                        let initial = name.chars().next().unwrap_or('A');
                                        rsx! {
                                            div {
                                                key: "rec-ar-{name}-{idx_r}",
                                                class: "card artist-card",
                                                onclick: move |_| state.open_artist(a_click.clone(), id_click.clone()),
                                                div { class: "card-img-wrap",
                                                    if !image_url.is_empty() {
                                                        img { src: "{thumb_cover_url(&image_url, false)}", loading: "lazy", decoding: "async" }
                                                    } else {
                                                        div {
                                                            style: "width:148px;height:148px;border-radius:999px;background:linear-gradient(135deg,#1DB954,#1e3264);display:flex;align-items:center;justify-content:center;font-size:46px;font-weight:900;color:#fff;",
                                                            "{initial}"
                                                        }
                                                    }
                                                    div {
                                                        class: "card-play",
                                                        onclick: move |ev| {
                                                            ev.stop_propagation();
                                                            state.open_artist(a_play.clone(), id_play.clone());
                                                        },
                                                        PlayIcon { size: 20, color: "#000000" }
                                                    }
                                                }
                                                div { class: "card-name", "{name}" }
                                                div { class: "card-sub", "Исполнитель" }
                                            }
                                        }
                                    }
                                    RecentItem::Album(alb) => {
                                        let alb_open = alb.clone();
                                        let alb_play = alb.clone();
                                        rsx! {
                                            div {
                                                key: "rec-al-{alb.id}-{idx_r}",
                                                class: "card",
                                                onclick: move |_| state.open_album(alb_open.clone(), String::new(), "Альбом".into(), false),
                                                div { class: "card-img-wrap",
                                                    img { src: "{thumb_cover_url(&alb.cover_url, false)}", loading: "lazy", decoding: "async" }
                                                    div {
                                                        class: "card-play",
                                                        "data-sp-play-track": "1",
                                                        onclick: move |ev| {
                                                            ev.stop_propagation();
                                                            state.open_album(alb_play.clone(), String::new(), "Альбом".into(), true);
                                                        },
                                                        PlayIcon { size: 20, color: "#000000" }
                                                    }
                                                }
                                                div { class: "card-name", "{alb.name}" }
                                                div { class: "card-sub", "Альбом • {alb.artist}" }
                                            }
                                        }
                                    }
                                    RecentItem::Track(tr) => {
                                        let tr_open = tr.clone();
                                        let tr_play = tr.clone();
                                        let tr_ctx = tr.clone();
                                        rsx! {
                                            div {
                                                key: "rec-tr-{tr.id}",
                                                class: "card",
                                                "data-sp-play-track": "1",
                                                onclick: move |_| {
                                                    let mut tracks = { state.recent_tracks.read().clone() };
                                                    if !tracks.iter().any(|t| t.id == tr_open.id) {
                                                        tracks.insert(0, tr_open.clone());
                                                    }
                                                    state.play_list_for_track(
                                                        tracks,
                                                        &tr_open.id,
                                                        "Недавние".into(),
                                                        "НЕДАВНИЕ".into(),
                                                        tr_open.cover_url.clone(),
                                                        false,
                                                    );
                                                },
                                                oncontextmenu: move |ev| {
                                                    ev.prevent_default();
                                                    let coords = ev.client_coordinates();
                                                    state.open_track_menu(tr_ctx.clone(), coords.x, coords.y);
                                                },
                                                div { class: "card-img-wrap",
                                                    img { src: "{thumb_cover_url(&tr.cover_url, false)}", loading: "lazy", decoding: "async" }
                                                    div {
                                                        class: "card-play",
                                                        onclick: move |ev| {
                                                            ev.stop_propagation();
                                                            let mut tracks = { state.recent_tracks.read().clone() };
                                                            if !tracks.iter().any(|t| t.id == tr_play.id) {
                                                                tracks.insert(0, tr_play.clone());
                                                            }
                                                            state.play_list_for_track(
                                                                tracks,
                                                                &tr_play.id,
                                                                "Недавние".into(),
                                                                "НЕДАВНИЕ".into(),
                                                                tr_play.cover_url.clone(),
                                                                false,
                                                            );
                                                        },
                                                        PlayIcon { size: 20, color: "#000000" }
                                                    }
                                                }
                                                div { class: "card-name", "{tr.title}" }
                                                div { class: "card-sub", "{tr.artist}" }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }

                    // 5. «Популярные исполнители» (круглые карточки с подписью «Исполнитель»)
                    if !lib_artists.is_empty() {
                        div { class: "section-head",
                            div { class: "section-title", "Популярные исполнители" }
                            button {
                                class: "show-all",
                                onclick: move |_| state.navigate(Page::Library),
                                "Показать все"
                            }
                        }
                        div { class: "h-scroll",
                            for (aname, sp_id, cov) in lib_artists.into_iter().take(14) {
                                {
                                    let a_click = aname.clone();
                                    let id_click = sp_id.clone();
                                    let a_play = aname.clone();
                                    let id_play = sp_id.clone();
                                    let initial = aname.chars().next().unwrap_or('A');
                                    rsx! {
                                        div {
                                            key: "pop-ar-{aname}",
                                            class: "card artist-card",
                                            onclick: move |_| state.open_artist(a_click.clone(), id_click.clone()),
                                            div { class: "card-img-wrap",
                                                if !cov.is_empty() {
                                                    img { src: "{thumb_cover_url(&cov, false)}", loading: "lazy", decoding: "async" }
                                                } else {
                                                    div {
                                                        style: "width:148px;height:148px;border-radius:999px;background:linear-gradient(135deg,#1DB954,#1e3264);display:flex;align-items:center;justify-content:center;font-size:46px;font-weight:900;color:#fff;",
                                                        "{initial}"
                                                    }
                                                }
                                                div {
                                                    class: "card-play",
                                                    onclick: move |ev| {
                                                        ev.stop_propagation();
                                                        state.open_artist(a_play.clone(), id_play.clone());
                                                    },
                                                    PlayIcon { size: 20, color: "#000000" }
                                                }
                                            }
                                            div { class: "card-name", "{aname}" }
                                            div { class: "card-sub", "Исполнитель" }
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
}
