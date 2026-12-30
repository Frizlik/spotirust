use crate::ui::icons::*;
use crate::ui::{extract_library_artists, thumb_cover_url, AppState, LeftFilter, LeftSort, Page};
use dioxus::prelude::*;

#[component]
pub fn Sidebar() -> Element {
    let state = use_context::<AppState>();
    let mut collapsed = state.sidebar_collapsed;
    let mut left_filter = state.left_filter;
    let mut left_sort = state.left_sort;
    let mut left_search = state.left_search;
    let mut search_open = use_signal(|| false);

    let is_collapsed = *collapsed.read();
    let cur_filter = *left_filter.read();
    let cur_sort = *left_sort.read();
    let cur_page = state.current_page();
    let active_pl = state.active_playlist_id.read().clone();
    let active_artist = state.last_artist_req.read().0.clone();
    let active_album_id = state
        .last_album_req
        .read()
        .as_ref()
        .map(|r| r.album.id.clone())
        .unwrap_or_default();
    let cur_prov = *state.active_provider.read();
    let liked_title = if cur_prov == crate::auth::ActiveProvider::Yandex {
        "Мне нравится"
    } else {
        "Любимые треки"
    };
    let liked_count = state.liked_cache.read().len();
    let cached_count = state
        .cached_track_ids
        .read()
        .iter()
        .filter(|id| match cur_prov {
            crate::auth::ActiveProvider::Yandex => id.starts_with("ym:"),
            crate::auth::ActiveProvider::Spotify => !id.starts_with("ym:") && !id.starts_with("sp:"),
        })
        .count();
    let raw_search = left_search.read().clone();
    let q = raw_search.trim().to_lowercase();
    let search_expanded = *search_open.read() || !raw_search.is_empty();
    let show_liked_row = is_collapsed
        || q.is_empty()
        || "любимые треки".contains(&q)
        || "мне нравится".contains(&q)
        || "liked".contains(&q);

    let mut pls = state.playlists.read().clone();
    if !q.is_empty() {
        pls.retain(|p| {
            p.name.to_lowercase().contains(&q) || p.owner.to_lowercase().contains(&q)
        });
    }
    match cur_sort {
        LeftSort::Alphabetical => {
            pls.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        }
        LeftSort::Author => {
            pls.sort_by(|a, b| a.owner.to_lowercase().cmp(&b.owner.to_lowercase()))
        }
        LeftSort::Recent => {}
    }

    let mut artists = extract_library_artists(&state.liked_cache.read(), &state.queue.read());
    if !q.is_empty() {
        artists.retain(|(name, _, _)| name.to_lowercase().contains(&q));
    }
    if cur_sort == LeftSort::Alphabetical || cur_sort == LeftSort::Author {
        artists.sort_by(|a, b| a.0.to_lowercase().cmp(&b.0.to_lowercase()));
    }

    let mut albums = state.saved_albums.read().clone();
    if !q.is_empty() {
        albums.retain(|a| {
            a.name.to_lowercase().contains(&q) || a.artist.to_lowercase().contains(&q)
        });
    }
    match cur_sort {
        LeftSort::Alphabetical => {
            albums.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        }
        LeftSort::Author => {
            albums.sort_by(|a, b| a.artist.to_lowercase().cmp(&b.artist.to_lowercase()))
        }
        LeftSort::Recent => {}
    }

    let liked_title_tooltip = if cached_count > 0 {
        format!("{liked_title} ({liked_count}) • Офлайн: {cached_count}")
    } else {
        format!("{liked_title} ({liked_count})")
    };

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
                        CollapseIcon { size: 18, collapsed: true }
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
                            title: "Запустить Мою волну / синхронизировать медиатеку",
                            "data-sp-play-track": "1",
                            onclick: move |_| {
                                let tok_opt = { state.token.read().clone() };
                                if let Some(tok) = tok_opt {
                                    state.sync_all(tok);
                                } else {
                                    state.start_my_wave();
                                }
                            },
                            PlusIcon { size: 17 }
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
                    div { class: "left-search-wrap",
                        button {
                            class: "left-search-toggle",
                            title: if search_expanded { "Скрыть поиск в медиатеке" } else { "Поиск в медиатеке" },
                            onclick: move |_| {
                                let is_open = *search_open.read();
                                let is_empty = left_search.read().is_empty();
                                if is_open && is_empty {
                                    search_open.set(false);
                                } else {
                                    search_open.set(true);
                                    let _ = document::eval("setTimeout(() => document.getElementById('sb-filter-input')?.focus(), 20)");
                                }
                            },
                            SearchIcon { size: 15 }
                        }
                        if search_expanded {
                            input {
                                id: "sb-filter-input",
                                class: "left-filter-input",
                                placeholder: "Поиск в медиатеке",
                                value: "{left_search}",
                                oninput: move |e| left_search.set(e.value()),
                                onkeydown: move |e| {
                                    if e.key() == Key::Escape {
                                        left_search.set(String::new());
                                        search_open.set(false);
                                    }
                                },
                            }
                            if !raw_search.is_empty() {
                                button {
                                    class: "icon-btn",
                                    style: "padding:4px;",
                                    title: "Очистить поиск",
                                    onclick: move |_| {
                                        left_search.set(String::new());
                                        search_open.set(false);
                                    },
                                    CloseIcon { size: 13 }
                                }
                            }
                        }
                    }

                    div { class: "left-sort-wrap",
                        select {
                            class: "sort-select",
                            title: "Сортировка медиатеки",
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
            }

            div { class: "left-list",
                // Нативная вкладка «Кино» (каталог Netflix без авторизации)
                div {
                    class: if cur_page == Page::Cinema { "row selected" } else { "row" },
                    title: "Кино — каталог Netflix, фильмы и сериалы",
                    onclick: move |_| state.navigate(Page::Cinema),
                    div { class: "cinema-sb-box",
                        CinemaIcon { size: 19 }
                    }
                    if !is_collapsed {
                        div { class: "meta",
                            div { class: "title", "Кино" }
                            div { class: "sub", "Netflix каталог • Фильмы и сериалы" }
                        }
                    }
                }

                if cur_filter == LeftFilter::Playlists || is_collapsed {
                    if show_liked_row {
                        div {
                            class: if active_pl == "liked" && cur_page == Page::Playlist { "row selected" } else { "row" },
                            title: "{liked_title_tooltip}",
                            onclick: move |_| state.open_liked(false),
                            div { class: "liked-box",
                                WhiteHeartIcon { size: 19 }
                            }
                            if !is_collapsed {
                                div { class: "meta",
                                    div { class: "title", "{liked_title}" }
                                    div { class: "sub",
                                        PinIcon { size: 11 }
                                        span { "Плейлист • {liked_count} треков" }
                                        if cached_count > 0 {
                                            span {
                                                style: "display:inline-flex;align-items:center;gap:3px;color:var(--accent);font-weight:700;margin-left:2px;",
                                                title: "Сохранено офлайн: {cached_count}",
                                                DownloadCircleIcon { size: 12, downloaded: true }
                                                "{cached_count}"
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }

                    if *state.local_files_enabled.read() {
                        {
                            let loc_count = state.local_tracks.read().len();
                            let loc_scanning = *state.local_scanning.read();
                            let show_loc_row = is_collapsed
                                || q.is_empty()
                                || "локальные файлы".contains(&q)
                                || "local".contains(&q);
                            if show_loc_row {
                                rsx! {
                                    div {
                                        class: if active_pl == "local_files" && cur_page == Page::Playlist { "row selected" } else { "row" },
                                        title: "Локальные файлы ({loc_count} треков)",
                                        onclick: move |_| state.open_local_files(false),
                                        div { class: "local-box",
                                            FolderMusicIcon { size: 19 }
                                        }
                                        if !is_collapsed {
                                            div { class: "meta",
                                                div { class: "title", "Локальные файлы" }
                                                div { class: "sub",
                                                    if loc_scanning {
                                                        span { "Сканирование..." }
                                                    } else {
                                                        span { "Плейлист • {loc_count} треков" }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            } else {
                                rsx! {}
                            }
                        }
                    }

                    for (pl, pl_click) in pls.iter().map(|p| (p.clone(), p.clone())) {
                        {
                            let initial = pl.name.chars().next().unwrap_or('P');
                            rsx! {
                                div {
                                    key: "sb-pl-{pl.id}",
                                    class: if active_pl == pl.id && cur_page == Page::Playlist { "row selected" } else { "row" },
                                    title: "{pl.name} • {pl.owner}",
                                    onclick: move |_| state.open_playlist(pl_click.clone(), false),
                                    if !pl.cover_url.is_empty() {
                                        img { class: "cover", src: "{thumb_cover_url(&pl.cover_url, true)}", loading: "lazy", decoding: "async" }
                                    } else {
                                        div {
                                            class: "cover",
                                            style: "display:flex;align-items:center;justify-content:center;font-weight:800;color:var(--text-subdued);background:#262626;",
                                            "{initial}"
                                        }
                                    }
                                    if !is_collapsed {
                                        div { class: "meta",
                                            div { class: "title", "{pl.name}" }
                                            div { class: "sub", "Плейлист • {pl.owner}" }
                                        }
                                    }
                                }
                            }
                        }
                    }

                    if !is_collapsed && !show_liked_row && pls.is_empty() {
                        div { style: "padding:16px 10px;font-size:12px;color:var(--text-subdued);text-align:center;",
                            "Плейлисты не найдены"
                        }
                    }
                } else if cur_filter == LeftFilter::Artists {
                    if artists.is_empty() {
                        div { style: "padding:16px 10px;font-size:12px;color:var(--text-subdued);text-align:center;",
                            "Исполнители не найдены"
                        }
                    } else {
                        for (aname, sp_id, cov) in artists {
                            {
                                let a_click = aname.clone();
                                let id_click = sp_id.clone();
                                let initial = aname.chars().next().unwrap_or('A');
                                let is_sel = cur_page == Page::Artist
                                    && !active_artist.is_empty()
                                    && active_artist.eq_ignore_ascii_case(&aname);
                                rsx! {
                                    div {
                                        key: "sb-ar-{aname}",
                                        class: if is_sel { "row selected" } else { "row" },
                                        title: "{aname}",
                                        onclick: move |_| state.open_artist(a_click.clone(), id_click.clone()),
                                        if !cov.is_empty() {
                                            img { class: "cover round", src: "{thumb_cover_url(&cov, true)}", loading: "lazy", decoding: "async" }
                                        } else {
                                            div {
                                                class: "cover round",
                                                style: "display:flex;align-items:center;justify-content:center;font-weight:800;color:var(--accent);background:#262626;",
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
                } else if albums.is_empty() {
                    div { style: "padding:16px 10px;font-size:12px;color:var(--text-subdued);text-align:center;",
                        "Альбомы не найдены"
                    }
                } else {
                    for (alb, alb_click) in albums.into_iter().map(|a| (a.clone(), a)) {
                        {
                            let is_sel = cur_page == Page::Album
                                && !active_album_id.is_empty()
                                && active_album_id == alb.id;
                            let initial = alb.name.chars().next().unwrap_or('A');
                            rsx! {
                                div {
                                    key: "sb-al-{alb.id}",
                                    class: if is_sel { "row selected" } else { "row" },
                                    title: "{alb.name} • {alb.artist}",
                                    onclick: move |_| state.open_album(alb_click.clone(), String::new(), "Альбом".into(), false),
                                    if !alb.cover_url.is_empty() {
                                        img { class: "cover", src: "{thumb_cover_url(&alb.cover_url, true)}", loading: "lazy", decoding: "async" }
                                    } else {
                                        div {
                                            class: "cover",
                                            style: "display:flex;align-items:center;justify-content:center;font-weight:800;color:var(--text-subdued);background:#262626;",
                                            "{initial}"
                                        }
                                    }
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
    }
}
