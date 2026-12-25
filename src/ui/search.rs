use crate::ui::icons::*;
use crate::ui::AppState;
use dioxus::prelude::*;

#[derive(Clone, Copy, PartialEq)]
enum SearchTab {
    All,
    Tracks,
    Artists,
    Albums,
    Playlists,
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

#[component]
pub fn SearchView() -> Element {
    let state = use_context::<AppState>();
    let mut search_query = state.search_query;
    let mut stab = use_signal(|| SearchTab::All);
    let cur_stab = *stab.read();

    let q = search_query.read().trim().to_string();
    let is_loading = *state.search_loading.read();
    let tracks = state.search_tracks.read().clone();
    let catalog = state.search_catalog.read().clone();
    let cur_id = state.current_track.read().as_ref().map(|t| t.id.clone());
    let is_playing = *state.is_playing.read();

    let q_lc = q.to_lowercase();
    let mut matching_playlists: Vec<crate::spotify::Playlist> = catalog.playlists.clone();
    for p in state
        .playlists
        .read()
        .iter()
        .chain(state.made_for_you.read().iter())
    {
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
            div { class: "center-pad", style: "padding-top:16px;",
                // Строка поиска (удобна на мобилке и для быстрого ввода прямо на экране Поиска)
                div { class: "top-search-wrap", style: "max-width:560px;margin-bottom:18px;",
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
                    div { style: "padding:32px 0;color:#b3b3b3;font-size:15px;", "Ищу «{q}»..." }
                } else {
                    // Фильтры-таблетки результатов
                    div { style: "display:flex;gap:8px;flex-wrap:wrap;margin-bottom:14px;",
                        button { class: if cur_stab == SearchTab::All { "pill active" } else { "pill" }, onclick: move |_| stab.set(SearchTab::All), "Все" }
                        button { class: if cur_stab == SearchTab::Tracks { "pill active" } else { "pill" }, onclick: move |_| stab.set(SearchTab::Tracks), "Треки" }
                        button { class: if cur_stab == SearchTab::Artists { "pill active" } else { "pill" }, onclick: move |_| stab.set(SearchTab::Artists), "Исполнители" }
                        button { class: if cur_stab == SearchTab::Albums { "pill active" } else { "pill" }, onclick: move |_| stab.set(SearchTab::Albums), "Альбомы" }
                        button { class: if cur_stab == SearchTab::Playlists { "pill active" } else { "pill" }, onclick: move |_| stab.set(SearchTab::Playlists), "Плейлисты" }
                    }

                    // Блок «Лучший результат» + «Треки» (как в оригинальном Spotify)
                    if cur_stab == SearchTab::All {
                        div { class: "search-top-grid",
                            div {
                                div { class: "section-title", style: "margin-bottom:12px;", "Лучший результат" }
                                {
                                    // Если запрос точно/почти совпадает с именем найденного артиста — показываем артиста как «Лучший результат» (как в Spotify)
                                    let top_artist_match = catalog.artists.iter().find(|a| {
                                        let an = a.name.to_lowercase();
                                        an == q_lc || an.starts_with(&q_lc) || q_lc.starts_with(&an)
                                    }).cloned();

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
                                                    onclick: move |ev| {
                                                        ev.stop_propagation();
                                                        if !all_tr.is_empty() {
                                                            let mut q_sig = state.queue;
                                                            let mut qt = state.queue_title;
                                                            q_sig.set(all_tr.clone());
                                                            qt.set(format!("Поиск: {q_top}"));
                                                            state.play_from_queue(0);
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
                                                img { class: "top-result-img", src: "{top_tr.cover_url}" }
                                                div { class: "top-result-title", "{top_tr.title}" }
                                                div { style: "display:flex;align-items:center;gap:8px;font-size:13px;color:#b3b3b3;",
                                                    span { "Трек •" }
                                                    span { style: "color:#fff;font-weight:700;", "{top_tr.artist}" }
                                                }
                                                div {
                                                    class: "card-play",
                                                    onclick: move |ev| {
                                                        ev.stop_propagation();
                                                        let mut q_sig = state.queue;
                                                        let mut qt = state.queue_title;
                                                        q_sig.set(all_tr.clone());
                                                        qt.set(format!("Поиск: {q_top}"));
                                                        state.play_from_queue(0);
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
                                for (i, tr, all_tr, is_cur) in tracks.iter().take(5).enumerate().map(|(i, t)| {
                                    let c = cur_id.as_deref() == Some(t.id.as_str());
                                    (i, t.clone(), tracks.clone(), c)
                                }) {
                                    {
                                        let liked = state.is_liked(&tr.id);
                                        let tr_like = tr.clone();
                                        let tr_menu = tr.clone();
                                        let tr_art = tr.artist.clone();
                                        let tr_aid = Some(tr.artist_id.clone());
                                        let q_lbl = q.clone();
                                        rsx! {
                                            div {
                                                key: "sr-top-{tr.id}-{i}",
                                                class: if is_cur { "row selected" } else { "row" },
                                                onclick: move |_| {
                                                    let mut q_sig = state.queue;
                                                    let mut qt = state.queue_title;
                                                    q_sig.set(all_tr.clone());
                                                    qt.set(format!("Поиск: {q_lbl}"));
                                                    state.play_from_queue(i);
                                                },
                                                img { class: "cover", src: "{tr.cover_url}" }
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
                        for (i, tr, all_tr, is_cur) in tracks.iter().enumerate().map(|(i, t)| {
                            let c = cur_id.as_deref() == Some(t.id.as_str());
                            (i, t.clone(), tracks.clone(), c)
                        }) {
                            {
                                let liked = state.is_liked(&tr.id);
                                let tr_like = tr.clone();
                                let tr_menu = tr.clone();
                                let tr_art = tr.artist.clone();
                                let tr_aid = Some(tr.artist_id.clone());
                                let q_lbl = q.clone();
                                rsx! {
                                    div {
                                        key: "sr-all-{tr.id}-{i}",
                                        class: if is_cur { "track-row compact playing" } else { "track-row compact" },
                                        onclick: move |_| {
                                            let mut q_sig = state.queue;
                                            let mut qt = state.queue_title;
                                            q_sig.set(all_tr.clone());
                                            qt.set(format!("Поиск: {q_lbl}"));
                                            state.play_from_queue(i);
                                        },
                                        div { class: "track-num-cell",
                                            span { class: "row-num-idle",
                                                if is_cur { EqualizerIcon { playing: is_playing } } else { "{i + 1}" }
                                            }
                                            span { class: "row-play-hover", PlayIcon { size: 14 } }
                                        }
                                        div { class: "track-main",
                                            img { class: "cover", src: "{tr.cover_url}" }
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
                                        img { src: "{ar.image_url}" }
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
                                        img { src: "{al.album.cover_url}" }
                                        div {
                                            class: "card-play",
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
                                        img { src: "{pl.cover_url}" }
                                        div {
                                            class: "card-play",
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
                }
            }
        }
    }
}
