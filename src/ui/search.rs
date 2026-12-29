use crate::ui::icons::*;
use crate::ui::{thumb_cover_url, AppState};
use dioxus::prelude::*;

#[derive(Clone, Copy, PartialEq)]
enum SearchTab {
    All,
    Tracks,
    Artists,
    Albums,
    Playlists,
    Unreleased,
}

const GENRES: &[(&str, &str, &str)] = &[
    ("Новинки", "#E8115B", "Новинки 2026"),
    ("Хип-хоп", "#BC5900", "Хип-хоп"),
    ("Поп", "#148A08", "Поп музыка"),
    ("Рок", "#E91429", "Рок"),
    ("Электроника", "#0D73EC", "Electronic"),
    ("Фонк", "#503750", "Phonk"),
    ("Чарты", "#8D67AB", "Топ чарт"),
    ("Настроение", "#E1118C", "Chill Vibes"),
    ("Рэп", "#BA5D07", "Русский рэп"),
    ("Танцевальная", "#D84000", "Dance"),
    ("Инди", "#477D95", "Indie"),
    ("Фокус и работа", "#1E3264", "Lo-Fi Beats"),
];

fn is_non_music_title(text: &str) -> bool {
    let lc = text.to_lowercase();
    lc.contains("подкаст")
        || lc.contains("podcast")
        || lc.contains("аудиокниг")
        || lc.contains("audiobook")
}

#[component]
pub fn SearchView() -> Element {
    let state = use_context::<AppState>();
    let mut search_query = state.search_query;
    let mut stab = use_signal(|| SearchTab::All);
    let cur_stab = *stab.read();

    let q = search_query.read().trim().to_string();
    let is_loading = *state.search_loading.read();
    let music_only = *state.music_only_mode.read();
    let raw_tracks = state.search_tracks.read().clone();
    let tracks: Vec<crate::spotify::Track> = if music_only {
        raw_tracks
            .into_iter()
            .filter(|t| !is_non_music_title(&t.title) && !is_non_music_title(&t.album_name))
            .collect()
    } else {
        raw_tracks
    };
    let catalog = state.search_catalog.read().clone();
    let unreleased_tracks = state.search_unreleased.read().clone();
    let unreleased_loading = *state.search_unreleased_loading.read();
    let cur_id = state.current_track.read().as_ref().map(|t| t.id.clone());
    let is_playing = *state.is_playing.read();

    let q_lc = q.to_lowercase();
    let mut matching_playlists: Vec<crate::spotify::Playlist> = catalog
        .playlists
        .iter()
        .filter(|p| !music_only || !is_non_music_title(&p.name))
        .cloned()
        .collect();
    for p in state
        .playlists
        .read()
        .iter()
        .chain(state.made_for_you.read().iter())
    {
        if music_only && is_non_music_title(&p.name) {
            continue;
        }
        if !q_lc.is_empty()
            && (p.name.to_lowercase().contains(&q_lc) || p.owner.to_lowercase().contains(&q_lc))
            && !matching_playlists.iter().any(|x| x.id == p.id)
        {
            matching_playlists.push(p.clone());
        }
    }
    matching_playlists.truncate(12);

    rsx! {
        div { class: "center-scroll",
            div { class: "center-pad mob-safe-top", style: "padding-top:16px;",
                // Строка поиска (удобна на мобилке и для быстрого ввода прямо на экране Поиска)
                div { style: "display:flex;align-items:center;gap:10px;flex-wrap:wrap;margin-bottom:18px;",
                    div { class: "top-search-wrap", style: "max-width:560px;",
                        SearchIcon { size: 19 }
                        input {
                            class: "top-search-input",
                            placeholder: "Исполнители, треки или альбомы",
                            value: "{search_query}",
                            oninput: move |e| search_query.set(e.value()),
                            onkeydown: move |e| {
                                if e.key() == Key::Enter {
                                    let val = search_query.read().clone();
                                    state.run_search(val);
                                }
                            }
                        }
                        if !q.is_empty() {
                            button {
                                class: "icon-btn",
                                onclick: move |_| state.run_search(String::new()),
                                CloseIcon { size: 16 }
                            }
                        }
                    }
                    if music_only {
                        span {
                            class: "pill",
                            style: "font-size:12px;padding:6px 12px;color:var(--bright-accent);background:rgba(29,185,84,0.14);border:1px solid rgba(29,185,84,0.32);cursor:default;",
                            title: "Режим «Только музыка»: подкасты и аудиокниги скрыты",
                            "Только музыка"
                        }
                    }
                }

                if q.is_empty() {
                    div { class: "section-title", "Все остальное" }
                    div { class: "genre-grid",
                        for (title, color, query_str) in GENRES.iter().copied() {
                            div {
                                key: "g-{title}",
                                class: "genre-tile",
                                style: "background:{color};",
                                onclick: move |_| state.run_search(query_str.to_string()),
                                div { class: "genre-title", "{title}" }
                                div { class: "genre-art",
                                    RadioIcon { size: 32 }
                                }
                            }
                        }
                    }
                } else if is_loading {
                    div { class: "skel-rows", style: "padding-top:16px;",
                        for idx_s in 0..7 {
                            div { key: "sr-sk-{idx_s}", class: "skel-row",
                                div { class: "skel skel-thumb" }
                                div { class: "skel-row-lines",
                                    div { class: "skel skel-line med" }
                                    div { class: "skel skel-line short" }
                                }
                            }
                        }
                    }
                } else {
                    // Фильтры-таблетки результатов
                    div { class: "home-pills", style: "margin-bottom:14px;",
                        button { class: if cur_stab == SearchTab::All { "pill active" } else { "pill" }, onclick: move |_| stab.set(SearchTab::All), "Все" }
                        button { class: if cur_stab == SearchTab::Tracks { "pill active" } else { "pill" }, onclick: move |_| stab.set(SearchTab::Tracks), "Треки" }
                        button { class: if cur_stab == SearchTab::Artists { "pill active" } else { "pill" }, onclick: move |_| stab.set(SearchTab::Artists), "Исполнители" }
                        button { class: if cur_stab == SearchTab::Albums { "pill active" } else { "pill" }, onclick: move |_| stab.set(SearchTab::Albums), "Альбомы" }
                        button { class: if cur_stab == SearchTab::Playlists { "pill active" } else { "pill" }, onclick: move |_| stab.set(SearchTab::Playlists), "Плейлисты" }
                        button {
                            class: if cur_stab == SearchTab::Unreleased { "pill active" } else { "pill" },
                            onclick: move |_| stab.set(SearchTab::Unreleased),
                            "SoundCloud / Анрелизы"
                        }
                    }

                    // Блок «Лучший результат» + «Треки» (как в оригинальном Spotify)
                    if cur_stab == SearchTab::All {
                        div { class: "search-top-grid",
                            div {
                                div { class: "section-title", style: "margin-bottom:12px;", "Лучший результат" }
                                {
                                    // Сначала ищем ТОЧНОЕ совпадение имени артиста (чтобы «YASMI» всегда побеждал «Yasmine»),
                                    // и только если точного нет — допускаем префиксное совпадение.
                                    let top_artist_match = catalog
                                        .artists
                                        .iter()
                                        .find(|a| crate::artist::artist_names_match(&a.name, &q))
                                        .or_else(|| {
                                            catalog.artists.iter().find(|a| {
                                                let an = a.name.to_lowercase();
                                                an == q_lc || an.starts_with(&q_lc) || q_lc.starts_with(&an)
                                            })
                                        })
                                        .cloned();

                                    if let Some(top_ar) = top_artist_match {
                                        let all_tr = tracks.clone();
                                        let ar_name = top_ar.name.clone();
                                        let ar_sp_id = top_ar.spotify_id.clone();
                                        let q_top = q.clone();
                                        rsx! {
                                            div {
                                                class: "top-result-card",
                                                onclick: move |_| state.open_artist(ar_name.clone(), ar_sp_id.clone()),
                                                img {
                                                    class: "top-result-img",
                                                    style: "border-radius:50%;",
                                                    src: "{top_ar.image_url}"
                                                }
                                                div { class: "top-result-title", "{top_ar.name}" }
                                                div { style: "display:flex;align-items:center;gap:8px;font-size:13px;color:#b3b3b3;",
                                                    span { "Исполнитель" }
                                                }
                                                div {
                                                    class: "card-play",
                                                    "data-sp-play-track": "1",
                                                    onclick: move |ev| {
                                                        ev.stop_propagation();
                                                        if !all_tr.is_empty() {
                                                            let cov = all_tr.first().map(|t| t.cover_url.clone()).unwrap_or_default();
                                                            state.play_list_at(
                                                                all_tr.clone(),
                                                                0,
                                                                format!("Поиск: {q_top}"),
                                                                "ПОИСК".into(),
                                                                cov,
                                                                false,
                                                            );
                                                        }
                                                    },
                                                    PlayIcon { size: 22, color: "#000000" }
                                                }
                                            }
                                        }
                                    } else if let Some(top_tr) = tracks.first().cloned() {
                                        let all_tr = tracks.clone();
                                        let art_name = top_tr.artist.clone();
                                        let art_id = Some(top_tr.artist_id.clone());
                                        let q_top = q.clone();
                                        rsx! {
                                            div {
                                                class: "top-result-card",
                                                onclick: move |_| state.open_artist(art_name.clone(), art_id.clone()),
                                                img { class: "top-result-img", src: "{thumb_cover_url(&top_tr.cover_url, false)}", loading: "lazy", decoding: "async" }
                                                div { class: "top-result-title", "{top_tr.title}" }
                                                div { style: "display:flex;align-items:center;gap:8px;font-size:13px;color:#b3b3b3;",
                                                    span { "Трек •" }
                                                    span { style: "color:#fff;font-weight:700;", "{top_tr.artist}" }
                                                }
                                                div {
                                                    class: "card-play",
                                                    "data-sp-play-track": "1",
                                                    onclick: move |ev| {
                                                        ev.stop_propagation();
                                                        let cov = all_tr.first().map(|t| t.cover_url.clone()).unwrap_or_default();
                                                        state.play_list_at(
                                                            all_tr.clone(),
                                                            0,
                                                            format!("Поиск: {q_top}"),
                                                            "ПОИСК".into(),
                                                            cov,
                                                            false,
                                                        );
                                                    },
                                                    PlayIcon { size: 22, color: "#000000" }
                                                }
                                            }
                                        }
                                    } else {
                                        rsx! {
                                            div { style: "color:#888;padding:16px 0;", "Ничего не найдено по запросу «{q}»." }
                                        }
                                    }
                                }
                            }

                            div {
                                div { class: "section-title", style: "margin-bottom:12px;", "Треки" }
                                for (_i, row_key, tr, all_tr, is_cur) in {
                                    let mut seen = std::collections::HashMap::new();
                                    tracks
                                        .iter()
                                        .take(5)
                                        .enumerate()
                                        .map(|(i, t)| {
                                            let c = cur_id.as_deref() == Some(t.id.as_str());
                                            let rk = crate::ui::unique_track_row_key(&mut seen, &t.id);
                                            (i, rk, t.clone(), tracks.clone(), c)
                                        })
                                        .collect::<Vec<_>>()
                                } {
                                    {
                                        let liked = state.is_liked(&tr.id);
                                        let is_cached = state.is_track_cached(&tr.id);
                                        let is_dl = state.is_track_downloading(&tr.id);
                                        let dl_class = if is_cached {
                                            "dl-btn cached"
                                        } else if is_dl {
                                            "dl-btn loading"
                                        } else {
                                            "dl-btn visible"
                                        };
                                        let dl_title = if is_cached {
                                            "Сохранено офлайн"
                                        } else if is_dl {
                                            "Скачивание..."
                                        } else {
                                            "Скачать для офлайн-прослушивания"
                                        };
                                        let tr_id_play = tr.id.clone();
                                        let tr_like = tr.clone();
                                        let tr_dl = tr.clone();
                                        let tr_menu = tr.clone();
                                        let tr_ctx = tr.clone();
                                        let tr_hover = tr.clone();
                                        let tr_art = tr.artist.clone();
                                        let tr_aid = Some(tr.artist_id.clone());
                                        let q_lbl = q.clone();
                                        let tr_cov_play = tr.cover_url.clone();
                                        rsx! {
                                            div {
                                                key: "{row_key}",
                                                class: if is_cur { "row selected" } else { "row" },
                                                "data-sp-play-track": "1",
                                                onmouseenter: move |_| state.schedule_hover_preresolve(tr_hover.clone()),
                                                onclick: move |_| {
                                                    state.play_list_for_track(
                                                        all_tr.clone(),
                                                        &tr_id_play,
                                                        format!("Поиск: {q_lbl}"),
                                                        "ПОИСК".into(),
                                                        tr_cov_play.clone(),
                                                        false,
                                                    );
                                                },
                                                oncontextmenu: move |ev| {
                                                    ev.prevent_default();
                                                    let coords = ev.client_coordinates();
                                                    state.open_track_menu(tr_ctx.clone(), coords.x, coords.y);
                                                },
                                                if !tr.cover_url.is_empty() {
                                                    img { class: "cover", src: "{thumb_cover_url(&tr.cover_url, true)}", loading: "lazy", decoding: "async" }
                                                } else {
                                                    div { class: "cover cover-fallback", MusicNoteIcon { size: 18 } }
                                                }
                                                div { class: "meta",
                                                    div { class: if is_cur { "title-row active" } else { "title-row" },
                                                        if is_cur {
                                                            EqualizerIcon { playing: *state.is_playing.read() }
                                                        }
                                                        div { class: if is_cur { "title active" } else { "title" }, "{tr.title}" }
                                                    }
                                                    div { class: "sub",
                                                        span {
                                                            class: "artist-link",
                                                            onclick: move |ev| {
                                                                ev.stop_propagation();
                                                                state.open_artist(tr_art.clone(), tr_aid.clone());
                                                            },
                                                            "{tr.artist}"
                                                        }
                                                    }
                                                }
                                                button {
                                                    class: "{dl_class}",
                                                    title: "{dl_title}",
                                                    onclick: move |ev| {
                                                        ev.stop_propagation();
                                                        state.download_track(tr_dl.clone());
                                                    },
                                                    DownloadCircleIcon { size: 16, downloaded: is_cached }
                                                }
                                                button {
                                                    class: if liked { "icon-btn on" } else { "icon-btn" },
                                                    onclick: move |ev| {
                                                        ev.stop_propagation();
                                                        state.toggle_like(tr_like.clone());
                                                    },
                                                    HeartIcon { size: 16, filled: liked }
                                                }
                                                div { class: "dur", "{tr.duration_str()}" }
                                                button {
                                                    class: "icon-btn",
                                                    onclick: move |ev| {
                                                        ev.stop_propagation();
                                                        let coords = ev.client_coordinates();
                                                        state.open_track_menu(tr_menu.clone(), coords.x, coords.y);
                                                    },
                                                    MoreDotsIcon { size: 16 }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }

                    // Полный список треков при выборе фильтра «Треки»
                    if cur_stab == SearchTab::Tracks {
                        div { class: "track-table-head compact",
                            div { style: "text-align:center;", "#" }
                            div { "Название" }
                            div { "Альбом" }
                            div { style: "display:flex;justify-content:flex-end;", ClockIcon { size: 15 } }
                        }
                        for (i, row_key, tr, all_tr, is_cur) in {
                            let mut seen = std::collections::HashMap::new();
                            tracks
                                .iter()
                                .enumerate()
                                .map(|(i, t)| {
                                    let c = cur_id.as_deref() == Some(t.id.as_str());
                                    let rk = crate::ui::unique_track_row_key(&mut seen, &t.id);
                                    (i, rk, t.clone(), tracks.clone(), c)
                                })
                                .collect::<Vec<_>>()
                        } {
                            {
                                let liked = state.is_liked(&tr.id);
                                let is_cached = state.is_track_cached(&tr.id);
                                let is_dl = state.is_track_downloading(&tr.id);
                                let dl_class = if is_cached {
                                    "dl-btn cached"
                                } else if is_dl {
                                    "dl-btn loading"
                                } else {
                                    "dl-btn"
                                };
                                let dl_title = if is_cached {
                                    "Сохранено офлайн"
                                } else if is_dl {
                                    "Скачивание..."
                                } else {
                                    "Скачать для офлайн-прослушивания"
                                };
                                let tr_id_play = tr.id.clone();
                                let tr_like = tr.clone();
                                let tr_dl = tr.clone();
                                let tr_menu = tr.clone();
                                let tr_ctx = tr.clone();
                                let tr_art = tr.artist.clone();
                                let tr_aid = Some(tr.artist_id.clone());
                                let q_lbl = q.clone();
                                let tr_cov_all = tr.cover_url.clone();
                                rsx! {
                                    div {
                                        key: "{row_key}",
                                        class: if is_cur { "track-row compact playing" } else { "track-row compact" },
                                        "data-sp-play-track": "1",
                                        onclick: move |_| {
                                            state.play_list_for_track(
                                                all_tr.clone(),
                                                &tr_id_play,
                                                format!("Поиск: {q_lbl}"),
                                                "ПОИСК".into(),
                                                tr_cov_all.clone(),
                                                false,
                                            );
                                        },
                                        oncontextmenu: move |ev| {
                                            ev.prevent_default();
                                            let coords = ev.client_coordinates();
                                            state.open_track_menu(tr_ctx.clone(), coords.x, coords.y);
                                        },
                                        div { class: "track-num-cell",
                                            span { class: "row-num-idle",
                                                if is_cur { EqualizerIcon { playing: is_playing } } else { "{i + 1}" }
                                            }
                                            span { class: "row-play-hover", PlayIcon { size: 14 } }
                                        }
                                        div { class: "track-main",
                                            img { class: "cover", src: "{thumb_cover_url(&tr.cover_url, true)}", loading: "lazy", decoding: "async" }
                                            div { class: "meta",
                                                div { class: if is_cur { "title active" } else { "title" }, "{tr.title}" }
                                                div { class: "sub",
                                                    span {
                                                        class: "artist-link",
                                                        onclick: move |ev| {
                                                            ev.stop_propagation();
                                                            state.open_artist(tr_art.clone(), tr_aid.clone());
                                                        },
                                                        "{tr.artist}"
                                                    }
                                                }
                                            }
                                        }
                                        div { class: "track-album", "{tr.album_name}" }
                                        div { class: "track-actions-cell",
                                            button {
                                                class: "{dl_class}",
                                                title: "{dl_title}",
                                                onclick: move |ev| {
                                                    ev.stop_propagation();
                                                    state.download_track(tr_dl.clone());
                                                },
                                                DownloadCircleIcon { size: 16, downloaded: is_cached }
                                            }
                                            button {
                                                class: if liked { "row-action-btn liked" } else { "row-action-btn" },
                                                onclick: move |ev| {
                                                    ev.stop_propagation();
                                                    state.toggle_like(tr_like.clone());
                                                },
                                                HeartIcon { size: 16, filled: liked }
                                            }
                                            div { class: "dur", "{tr.duration_str()}" }
                                            button {
                                                class: "row-action-btn",
                                                onclick: move |ev| {
                                                    ev.stop_propagation();
                                                    let coords = ev.client_coordinates();
                                                    state.open_track_menu(tr_menu.clone(), coords.x, coords.y);
                                                },
                                                MoreDotsIcon { size: 16 }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }

                    // Исполнители
                    if (cur_stab == SearchTab::All || cur_stab == SearchTab::Artists) && !catalog.artists.is_empty() {
                        div { class: "section-head",
                            div { class: "section-title", "Исполнители" }
                        }
                        div { class: "h-scroll",
                            for (ar, ar_name, ar_sp_id) in catalog.artists.iter().map(|a| (a.clone(), a.name.clone(), a.spotify_id.clone())) {
                                div {
                                    key: "sa-{ar.name}",
                                    class: "card artist-card",
                                    onclick: move |_| state.open_artist(ar_name.clone(), ar_sp_id.clone()),
                                    div { class: "card-img-wrap",
                                        img { src: "{thumb_cover_url(&ar.image_url, false)}", loading: "lazy", decoding: "async" }
                                        div { class: "card-play", PlayIcon { size: 20, color: "#000000" } }
                                    }
                                    div { class: "card-name", "{ar.name}" }
                                    div { class: "card-sub", "Исполнитель" }
                                }
                            }
                        }
                    }

                    // Альбомы
                    if (cur_stab == SearchTab::All || cur_stab == SearchTab::Albums) && !catalog.albums.is_empty() {
                        div { class: "section-head",
                            div { class: "section-title", "Альбомы" }
                        }
                        div { class: "h-scroll",
                            for (al, al_open, al_play) in catalog.albums.iter().map(|a| (a.clone(), a.clone(), a.clone())) {
                                div {
                                    key: "salb-{al.album.id}",
                                    class: "card",
                                    onclick: move |_| state.open_album(al_open.album.clone(), al_open.release_year.clone(), al_open.record_type.clone(), false),
                                    div { class: "card-img-wrap",
                                        img { src: "{thumb_cover_url(&al.album.cover_url, false)}", loading: "lazy", decoding: "async" }
                                        div {
                                            class: "card-play",
                                            "data-sp-play-track": "1",
                                            onclick: move |ev| {
                                                ev.stop_propagation();
                                                state.open_album(al_play.album.clone(), al_play.release_year.clone(), al_play.record_type.clone(), true);
                                            },
                                            PlayIcon { size: 20, color: "#000000" }
                                        }
                                    }
                                    div { class: "card-name", "{al.album.name}" }
                                    div { class: "card-sub", "{al.record_type} • {al.album.artist}" }
                                }
                            }
                        }
                    }

                    // Плейлисты
                    if (cur_stab == SearchTab::All || cur_stab == SearchTab::Playlists) && !matching_playlists.is_empty() {
                        div { class: "section-head",
                            div { class: "section-title", "Плейлисты" }
                        }
                        div { class: "h-scroll",
                            for (pl, pl_open, pl_play) in matching_playlists.iter().map(|p| (p.clone(), p.clone(), p.clone())) {
                                div {
                                    key: "spl-{pl.id}",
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
                    }

                    // SoundCloud / Анрелизы (отдельная вкладка или компактная секция внизу выдачи «Все»)
                    if cur_stab == SearchTab::Unreleased || (cur_stab == SearchTab::All && (!unreleased_tracks.is_empty() || unreleased_loading)) {
                        div { class: "section-head",
                            div { class: "section-title", "SoundCloud и анрелизы" }
                            if cur_stab == SearchTab::All && unreleased_tracks.len() > 6 {
                                button {
                                    class: "show-all",
                                    onclick: move |_| stab.set(SearchTab::Unreleased),
                                    "Показать все ({unreleased_tracks.len()})"
                                }
                            }
                        }
                        if unreleased_loading && unreleased_tracks.is_empty() {
                            div { style: "padding:14px 4px;color:var(--text-subdued);font-size:13px;",
                                "Ищу анрелизы «{q}» на SoundCloud и YouTube..."
                            }
                        } else if unreleased_tracks.is_empty() {
                            div { style: "padding:14px 4px;color:var(--text-subdued);font-size:13px;",
                                "Анрелизы по запросу «{q}» не найдены."
                            }
                        } else {
                            {
                                let max_show = if cur_stab == SearchTab::Unreleased {
                                    unreleased_tracks.len()
                                } else {
                                    6
                                };
                                let all_unrel = unreleased_tracks.clone();
                                rsx! {
                                    div { style: "display:flex;flex-direction:column;gap:2px;margin:0 -24px;",
                                        for (ui, row_key, utr) in {
                                            let mut seen = std::collections::HashMap::new();
                                            unreleased_tracks
                                                .iter()
                                                .take(max_show)
                                                .cloned()
                                                .enumerate()
                                                .map(|(ui, utr)| {
                                                    let rk = crate::ui::unique_track_row_key(&mut seen, &utr.id);
                                                    (ui, rk, utr)
                                                })
                                                .collect::<Vec<_>>()
                                        } {
                                            {
                                                let is_cur = cur_id.as_deref() == Some(utr.id.as_str());
                                                let liked = state.is_liked(&utr.id);
                                                let is_cached = state.is_track_cached(&utr.id);
                                                let is_dl = state.is_track_downloading(&utr.id);
                                                let dl_class = if is_cached {
                                                    "dl-btn cached"
                                                } else if is_dl {
                                                    "dl-btn loading"
                                                } else {
                                                    "dl-btn"
                                                };
                                                let dl_title = if is_cached {
                                                    "Сохранено офлайн"
                                                } else if is_dl {
                                                    "Скачивание..."
                                                } else {
                                                    "Скачать для офлайн-прослушивания"
                                                };
                                                let is_sc = utr.id.starts_with("sc:");
                                                let badge_lbl = if is_sc { "SC" } else { "YT" };
                                                let badge_cls = if is_sc { "unrel-badge sc" } else { "unrel-badge yt" };
                                                let all_u_click = all_unrel.clone();
                                                let utr_id_play = utr.id.clone();
                                                let q_lbl = q.clone();
                                                let tr_cov = utr.cover_url.clone();
                                                let tr_dl = utr.clone();
                                                let tr_like = utr.clone();
                                                let tr_menu = utr.clone();
                                                let tr_ctx = utr.clone();
                                                let dur_label = if utr.duration_ms > 0 {
                                                    utr.duration_str()
                                                } else {
                                                    "—".to_string()
                                                };
                                                rsx! {
                                                    div {
                                                        key: "{row_key}",
                                                        class: if is_cur { "track-row compact playing" } else { "track-row compact" },
                                                        "data-sp-play-track": "1",
                                                        onclick: move |_| {
                                                            state.play_list_for_track(
                                                                all_u_click.clone(),
                                                                &utr_id_play,
                                                                format!("Анрелизы: {q_lbl}"),
                                                                "SOUNDCLOUD / YOUTUBE • АНРЕЛИЗЫ".into(),
                                                                tr_cov.clone(),
                                                                false,
                                                            );
                                                        },
                                                        oncontextmenu: move |ev| {
                                                            ev.prevent_default();
                                                            let coords = ev.client_coordinates();
                                                            state.open_track_menu(tr_ctx.clone(), coords.x, coords.y);
                                                        },
                                                        div { class: "track-num-cell",
                                                            span { class: "row-num-idle",
                                                                if is_cur { EqualizerIcon { playing: is_playing } } else { "{ui + 1}" }
                                                            }
                                                            span { class: "row-play-hover", PlayIcon { size: 14, color: "#FFFFFF" } }
                                                        }
                                                        div { class: "track-main",
                                                            if !utr.cover_url.is_empty() {
                                                                img { class: "cover", src: "{thumb_cover_url(&utr.cover_url, true)}", loading: "lazy", decoding: "async" }
                                                            } else {
                                                                div {
                                                                    class: "cover",
                                                                    style: "display:flex;align-items:center;justify-content:center;background:#242424;color:var(--text-subdued);",
                                                                    WaveIcon { size: 18 }
                                                                }
                                                            }
                                                            div { class: "meta",
                                                                div { class: if is_cur { "title active" } else { "title" }, "{utr.title}" }
                                                                div { class: "sub",
                                                                    span { class: "{badge_cls}", "{badge_lbl}" }
                                                                    span { class: "unrel-badge", "Unreleased" }
                                                                    span { "{utr.artist}" }
                                                                }
                                                            }
                                                        }
                                                        div { class: "track-album", "{utr.album_name}" }
                                                        div { class: "track-actions-cell",
                                                            button {
                                                                class: "{dl_class}",
                                                                title: "{dl_title}",
                                                                onclick: move |ev| {
                                                                    ev.stop_propagation();
                                                                    state.download_track(tr_dl.clone());
                                                                },
                                                                DownloadCircleIcon { size: 16, downloaded: is_cached }
                                                            }
                                                            button {
                                                                class: if liked { "row-action-btn liked" } else { "row-action-btn" },
                                                                onclick: move |ev| {
                                                                    ev.stop_propagation();
                                                                    state.toggle_like(tr_like.clone());
                                                                },
                                                                HeartIcon { size: 16, filled: liked }
                                                            }
                                                            div { class: "dur", "{dur_label}" }
                                                            button {
                                                                class: "row-action-btn",
                                                                onclick: move |ev| {
                                                                    ev.stop_propagation();
                                                                    let coords = ev.client_coordinates();
                                                                    state.open_track_menu(tr_menu.clone(), coords.x, coords.y);
                                                                },
                                                                MoreDotsIcon { size: 16 }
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
                }
            }
        }
    }
}
