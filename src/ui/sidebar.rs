use crate::ui::icons::*;
use crate::ui::{extract_library_artists, AppState, LeftFilter, LeftSort, Page};
use dioxus::prelude::*;

#[component]
pub fn Sidebar() -> Element {
    let state = use_context::<AppState>();
    let mut collapsed = state.sidebar_collapsed;
    let mut left_filter = state.left_filter;
    let mut left_sort = state.left_sort;
    let mut left_search = state.left_search;

    let is_collapsed = *collapsed.read();
    let cur_filter = *left_filter.read();
    let cur_sort = *left_sort.read();
    let cur_page = state.current_page();
    let active_pl = state.active_playlist_id.read().clone();
    let liked_count = state.liked_cache.read().len();
    let q = left_search.read().trim().to_lowercase();

    let mut pls = state.playlists.read().clone();
    if !q.is_empty() {
        pls.retain(|p| {
            p.name.to_lowercase().contains(&q) || p.owner.to_lowercase().contains(&q)
        });
    }
    match cur_sort {
        LeftSort::Alphabetical => pls.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase())),
        LeftSort::Author => pls.sort_by(|a, b| a.owner.to_lowercase().cmp(&b.owner.to_lowercase())),
        LeftSort::Recent => {}
    }

    let mut artists = extract_library_artists(&state.liked_cache.read(), &state.queue.read());
    if !q.is_empty() {
        artists.retain(|(name, _, _)| name.to_lowercase().contains(&q));
    }
    if cur_sort == LeftSort::Alphabetical {
        artists.sort_by(|a, b| a.0.to_lowercase().cmp(&b.0.to_lowercase()));
    }

    let mut albums = state.saved_albums.read().clone();
    if !q.is_empty() {
        albums.retain(|a| {
            a.name.to_lowercase().contains(&q) || a.artist.to_lowercase().contains(&q)
        });
    }
    match cur_sort {
        LeftSort::Alphabetical => albums.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase())),
        LeftSort::Author => albums.sort_by(|a, b| a.artist.to_lowercase().cmp(&b.artist.to_lowercase())),
        LeftSort::Recent => {}
    }

    rsx! {
        div { class: if is_collapsed { "left-col collapsed" } else { "left-col" },
            div {
                class: "left-header",
                style: if is_collapsed { "justify-content:center;padding:14px 8px 10px;" } else { "" },
                if is_collapsed {
                    button {
                        class: "icon-btn",
                        style: "padding:10px;",
                        title: "Развернуть медиатеку",
                        onclick: move |_| collapsed.set(false),
                        CollapseIcon { size: 16, collapsed: true }
                    }
                } else {
                    button {
                        class: "left-title-btn",
                        title: "Свернуть медиатеку",
                        onclick: move |_| collapsed.set(true),
                        LibraryIcon { size: 22, filled: true }
                        span { "Моя медиатека" }
                    }
                    div { style: "display:flex;align-items:center;gap:2px;",
                        button {
                            class: "icon-btn",
                            title: "Запустить Мою волну / обновить медиатеку",
                            onclick: move |_| {
                                if let Some(tok) = state.token.read().clone() {
                                    state.sync_all(tok);
                                } else {
                                    state.start_my_wave();
                                }
                            },
                            PlusIcon { size: 18 }
                        }
                        button {
                            class: "icon-btn",
                            title: "Свернуть медиатеку",
                            onclick: move |_| collapsed.set(true),
                            CollapseIcon { size: 16, collapsed: false }
                        }
                    }
                }
            }

            if !is_collapsed {
                div { class: "left-pills",
                    button {
                        class: if cur_filter == LeftFilter::Playlists { "pill active" } else { "pill" },
                        onclick: move |_| left_filter.set(LeftFilter::Playlists),
                        "Плейлисты"
                    }
                    button {
                        class: if cur_filter == LeftFilter::Artists { "pill active" } else { "pill" },
                        onclick: move |_| left_filter.set(LeftFilter::Artists),
                        "Исполнители"
                    }
                    button {
                        class: if cur_filter == LeftFilter::Albums { "pill active" } else { "pill" },
                        onclick: move |_| left_filter.set(LeftFilter::Albums),
                        "Альбомы"
                    }
                }

                div { class: "left-tools",
                    input {
                        class: "left-filter-input",
                        placeholder: "Поиск в медиатеке...",
                        value: "{left_search}",
                        oninput: move |e| left_search.set(e.value()),
                    }
                    select {
                        class: "sort-select",
                        onchange: move |e| {
                            match e.value().as_str() {
                                "alpha" => left_sort.set(LeftSort::Alphabetical),
                                "author" => left_sort.set(LeftSort::Author),
                                _ => left_sort.set(LeftSort::Recent),
                            }
                        },
                        option { value: "recent", selected: cur_sort == LeftSort::Recent, "Недавние" }
                        option { value: "alpha", selected: cur_sort == LeftSort::Alphabetical, "По алфавиту" }
                        option { value: "author", selected: cur_sort == LeftSort::Author, "По автору" }
                    }
                }
            }

            div { class: "left-list",
                if cur_filter == LeftFilter::Playlists || is_collapsed {
                    // Закреплённые «Любимые треки»
                    div {
                        class: if active_pl == "liked" && cur_page == Page::Playlist { "row selected" } else { "row" },
                        title: "Любимые треки ({liked_count})",
                        onclick: move |_| state.open_liked(false),
                        div { class: "liked-box",
                            WhiteHeartIcon { size: 19 }
                        }
                        if !is_collapsed {
                            div { class: "meta",
                                div { class: "title", "Любимые треки" }
                                div { class: "sub",
                                    PinIcon { size: 11 }
                                    span { "Плейлист • {liked_count} треков" }
                                }
                            }
                        }
                    }

                    for (pl, pl_click) in pls.into_iter().map(|p| (p.clone(), p)) {
                        div {
                            key: "sb-pl-{pl.id}",
                            class: if active_pl == pl.id && cur_page == Page::Playlist { "row selected" } else { "row" },
                            title: "{pl.name} • {pl.owner}",
                            onclick: move |_| state.open_playlist(pl_click.clone(), false),
                            img { class: "cover", src: "{pl.cover_url}" }
                            if !is_collapsed {
                                div { class: "meta",
                                    div { class: "title", "{pl.name}" }
                                    div { class: "sub", "Плейлист • {pl.owner}" }
                                }
                            }
                        }
                    }
                } else if cur_filter == LeftFilter::Artists {
                    for (aname, sp_id, cov) in artists {
                        {
                            let a_click = aname.clone();
                            let id_click = sp_id.clone();
                            let initial = aname.chars().next().unwrap_or('A');
                            rsx! {
                                div {
                                    key: "sb-ar-{aname}",
                                    class: "row",
                                    title: "{aname}",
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
                } else {
                    for (alb, alb_click) in albums.into_iter().map(|a| (a.clone(), a)) {
                        div {
                            key: "sb-al-{alb.id}",
                            class: "row",
                            title: "{alb.name} • {alb.artist}",
                            onclick: move |_| state.open_album(alb_click.clone(), String::new(), "Альбом".into(), false),
                            img { class: "cover", src: "{alb.cover_url}" }
                            div { class: "meta",
                                div { class: "title", "{alb.name}" }
                                div { class: "sub", "Альбом • {alb.artist}" }
                            }
                        }
                    }
                }
            }
        }
    }
}
