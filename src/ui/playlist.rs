use crate::ui::icons::*;
use crate::ui::{
    accent_color_for, format_total_duration, thumb_cover_url, unique_track_row_key, AppState,
};
use dioxus::prelude::*;
use std::collections::HashMap;

const PLAYLIST_PAGE_SIZE: usize = 50;

#[derive(Clone, Copy, PartialEq)]
enum TrackSort {
    Default,
    Title,
    Artist,
    Duration,
}

#[component]
pub fn PlaylistView() -> Element {
    let state = use_context::<AppState>();
    let mut playlist_filter = state.playlist_filter;
    let mut sort_mode = use_signal(|| TrackSort::Default);
    let mut visible_count = use_signal(|| PLAYLIST_PAGE_SIZE);
    let mut scope_key_sig = use_signal(String::new);
    let cur_sort = *sort_mode.read();

    let title = state.queue_title.read().clone();
    let subtitle = state.queue_subtitle.read().clone();
    let description = state.queue_description.read().clone();
    let cover = state.queue_cover.read().clone();
    let is_liked_pl = *state.queue_is_liked.read();
    let queue_snapshot = state.queue.read().clone();
    let dur_text = format_total_duration(&queue_snapshot);
    let pf_q = playlist_filter.read().trim().to_lowercase();
    let cur_id = state.current_track.read().as_ref().map(|t| t.id.clone());
    let is_playing = *state.is_playing.read();
    let is_shuffle = *state.shuffle_enabled.read();
    let cached_ids = state.cached_track_ids.read().clone();
    let downloading_ids = state.downloading_track_ids.read().clone();
    let all_cached = !queue_snapshot.is_empty()
        && queue_snapshot
            .iter()
            .all(|t| !t.id.is_empty() && cached_ids.contains(&t.id));
    let any_downloading = queue_snapshot
        .iter()
        .any(|t| downloading_ids.contains(&t.id));
    let dup_count = state.count_playlist_duplicates();
    let queue_for_shuffle = queue_snapshot.clone();
    let queue_for_download = queue_snapshot.clone();

    let accent = if is_liked_pl {
        "#5038a0"
    } else {
        accent_color_for(&title)
    };

    let mut rows: Vec<(usize, crate::spotify::Track)> = queue_snapshot
        .iter()
        .cloned()
        .enumerate()
        .filter(|(_, t)| {
            pf_q.is_empty()
                || t.title.to_lowercase().contains(&pf_q)
                || t.artist.to_lowercase().contains(&pf_q)
                || t.album_name.to_lowercase().contains(&pf_q)
        })
        .collect();

    match cur_sort {
        TrackSort::Title => rows.sort_by(|a, b| a.1.title.to_lowercase().cmp(&b.1.title.to_lowercase())),
        TrackSort::Artist => rows.sort_by(|a, b| a.1.artist.to_lowercase().cmp(&b.1.artist.to_lowercase())),
        TrackSort::Duration => rows.sort_by(|a, b| b.1.duration_ms.cmp(&a.1.duration_ms)),
        TrackSort::Default => {}
    }

    let sort_tag = match cur_sort {
        TrackSort::Default => "d",
        TrackSort::Title => "t",
        TrackSort::Artist => "a",
        TrackSort::Duration => "u",
    };
    let cur_scope = format!("{title}|{pf_q}|{sort_tag}");
    if *scope_key_sig.read() != cur_scope {
        scope_key_sig.set(cur_scope);
        visible_count.set(PLAYLIST_PAGE_SIZE);
    }
    let total_rows = rows.len();
    let vis_n = (*visible_count.read()).min(total_rows);
    let remaining_rows = total_rows.saturating_sub(vis_n);
    let first_visible_track = rows.first().map(|(_, t)| t.clone());
    let mut seen_row_keys: HashMap<String, usize> = HashMap::new();
    let visible_rows: Vec<(usize, String, crate::spotify::Track)> = rows
        .into_iter()
        .take(vis_n)
        .enumerate()
        .map(|(disp_idx, (_orig_idx, tr))| {
            let row_key = unique_track_row_key(&mut seen_row_keys, &tr.id);
            (disp_idx, row_key, tr)
        })
        .collect();

    rsx! {
        div {
            id: "pl-scroll-host",
            class: "center-scroll",
            onscroll: move |_| {
                let _ = document::eval(
                    "const h=document.getElementById('pl-scroll-host');const t=document.getElementById('pl-table-head');if(h&&t){t.classList.toggle('stuck',h.scrollTop>270);}if(h&&h.scrollTop+h.clientHeight>=h.scrollHeight-480){const b=document.getElementById('pl-load-more-trigger');if(b&&!b.dataset.busy){b.dataset.busy='1';b.click();setTimeout(()=>{b.dataset.busy='';},180);}}",
                );
            },
            // HERO-ШАПКА С ДИНАМИЧЕСКИМ ГРАДИЕНТОМ
            div {
                class: "pl-hero",
                style: "background: linear-gradient(180deg, {accent} 0%, rgba(18,18,18,0.65) 75%, #121212 100%);",
                if is_liked_pl {
                    div { class: "pl-hero-liked",
                        WhiteHeartIcon { size: 72 }
                    }
                } else if !cover.is_empty() {
                    img { class: "pl-hero-cover", src: "{cover}" }
                } else {
                    div { class: "pl-hero-liked", style: "background: linear-gradient(135deg,#1DB954,#114b2c);",
                        WaveIcon { size: 68 }
                    }
                }
                div { class: "pl-hero-meta",
                    div { class: "pl-hero-type", "{subtitle}" }
                    div { class: "pl-hero-title", "{title}" }
                    if !description.is_empty() {
                        div { class: "pl-hero-desc", "{description}" }
                    }
                    div { class: "pl-hero-sub",
                        span { "{queue_snapshot.len()} треков" }
                        span { "•" }
                        span { "{dur_text}" }
                    }
                }
            }

            // ПАНЕЛЬ ДЕЙСТВИЙ
            div { class: "action-bar",
                button {
                    class: "big-play-btn",
                    title: "Воспроизвести",
                    "data-sp-play-track": "1",
                    onclick: move |_| {
                        if let Some(tr0) = first_visible_track.clone() {
                            state.play_track_in_queue(tr0);
                        } else if !state.queue.read().is_empty() {
                            state.play_from_queue(0);
                        }
                    },
                    PlayIcon { size: 24, color: "#000000" }
                }
                button {
                    class: if is_shuffle { "icon-btn on" } else { "icon-btn" },
                    title: "Перемешать (честный Fisher-Yates)",
                    "data-sp-play-track": "1",
                    onclick: move |_| {
                        state.shuffle_and_play_list(queue_for_shuffle.clone());
                    },
                    ShuffleIcon { size: 22 }
                }
                button {
                    class: if all_cached { "action-pill-btn on" } else { "action-pill-btn" },
                    title: if all_cached {
                        "Все треки плейлиста сохранены офлайн"
                    } else {
                        "Скачать все треки плейлиста в офлайн-кэш"
                    },
                    disabled: queue_snapshot.is_empty(),
                    onclick: move |_| {
                        state.download_tracks_batch(queue_for_download.clone());
                    },
                    DownloadCircleIcon { size: 16, downloaded: all_cached }
                    span {
                        if all_cached {
                            "Скачано"
                        } else if any_downloading {
                            "Скачивание..."
                        } else {
                            "Скачать"
                        }
                    }
                }
                button {
                    class: if dup_count > 0 { "action-pill-btn on" } else { "action-pill-btn" },
                    title: "Удалить дубликаты треков из текущего плейлиста",
                    disabled: queue_snapshot.is_empty(),
                    onclick: move |_| {
                        state.remove_playlist_duplicates();
                    },
                    TrashIcon { size: 14 }
                    span {
                        if dup_count > 0 {
                            "Убрать дубликаты ({dup_count})"
                        } else {
                            "Убрать дубликаты"
                        }
                    }
                }
                input {
                    class: "pl-filter-input",
                    placeholder: "Поиск в плейлисте...",
                    value: "{playlist_filter}",
                    oninput: move |e| playlist_filter.set(e.value()),
                }
                select {
                    class: "sort-select",
                    onchange: move |e| {
                        match e.value().as_str() {
                            "title" => sort_mode.set(TrackSort::Title),
                            "artist" => sort_mode.set(TrackSort::Artist),
                            "dur" => sort_mode.set(TrackSort::Duration),
                            _ => sort_mode.set(TrackSort::Default),
                        }
                    },
                    option { value: "default", selected: cur_sort == TrackSort::Default, "По порядку" }
                    option { value: "title", selected: cur_sort == TrackSort::Title, "По названию" }
                    option { value: "artist", selected: cur_sort == TrackSort::Artist, "По исполнителю" }
                    option { value: "dur", selected: cur_sort == TrackSort::Duration, "По длительности" }
                }
            }

            // ШАПКА ТАБЛИЦЫ ТРЕКОВ
            div { id: "pl-table-head", class: "track-table-head",
                div { style: "text-align:center;", "#" }
                div { "Название" }
                div { "Альбом" }
                div { "Дата добавления" }
                div { style: "display:flex;justify-content:flex-end;", ClockIcon { size: 15 } }
            }

            for (disp_idx, row_key, tr) in visible_rows {
                {
                    let is_cur = cur_id.as_deref() == Some(tr.id.as_str());
                    let liked = state.is_liked(&tr.id);
                    let cached = cached_ids.contains(&tr.id);
                    let downloading = downloading_ids.contains(&tr.id);
                    let dl_class = if cached {
                        "dl-btn cached"
                    } else if downloading {
                        "dl-btn loading"
                    } else {
                        "dl-btn"
                    };
                    let dl_title = if cached {
                        "Сохранено офлайн"
                    } else if downloading {
                        "Скачивается..."
                    } else {
                        "Скачать офлайн"
                    };
                    let tr_play = tr.clone();
                    let tr_dl = tr.clone();
                    let tr_like = tr.clone();
                    let tr_menu = tr.clone();
                    let tr_ctx = tr.clone();
                    let tr_hover = tr.clone();
                    let tr_album_click = tr.clone();
                    let art_click = tr.artist.clone();
                    let art_id_click = Some(tr.artist_id.clone());
                    let row_num = disp_idx + 1;
                    rsx! {
                        div {
                            key: "{row_key}",
                            class: if is_cur { "track-row playing" } else { "track-row" },
                            "data-sp-play-track": "1",
                            onmouseenter: move |_| state.schedule_hover_preresolve(tr_hover.clone()),
                            onclick: move |_| state.play_track_in_queue(tr_play.clone()),
                            oncontextmenu: move |ev| {
                                ev.prevent_default();
                                let coords = ev.client_coordinates();
                                state.open_track_menu(tr_ctx.clone(), coords.x, coords.y);
                            },
                            div { class: "track-num-cell",
                                span { class: "row-num-idle",
                                    if is_cur {
                                        EqualizerIcon { playing: is_playing }
                                    } else {
                                        "{row_num}"
                                    }
                                }
                                span { class: "row-play-hover",
                                    PlayIcon { size: 14, color: "#FFFFFF" }
                                }
                            }
                            div { class: "track-main",
                                if !tr.cover_url.is_empty() {
                                    img {
                                        class: "cover",
                                        src: "{thumb_cover_url(&tr.cover_url, true)}",
                                        loading: "lazy",
                                        decoding: "async",
                                    }
                                } else {
                                    div { class: "cover cover-fallback", MusicNoteIcon { size: 18 } }
                                }
                                div { class: "meta",
                                    div { class: if is_cur { "title-row active" } else { "title-row" },
                                        if is_cur {
                                            span { class: "mob-inline-eq",
                                                EqualizerIcon { playing: is_playing }
                                            }
                                        }
                                        div { class: if is_cur { "title active" } else { "title" }, "{tr.title}" }
                                    }
                                    div { class: "sub",
                                        span {
                                            class: "artist-link",
                                            onclick: move |ev| {
                                                ev.stop_propagation();
                                                state.open_artist(art_click.clone(), art_id_click.clone());
                                            },
                                            "{tr.artist}"
                                        }
                                    }
                                }
                            }
                            div {
                                class: "track-album artist-link",
                                onclick: move |ev| {
                                    ev.stop_propagation();
                                    state.open_album_for_track(tr_album_click.clone());
                                },
                                "{tr.album_name}"
                            }
                            div { class: "track-date", "В медиатеке" }
                            div { class: "track-actions-cell",
                                button {
                                    class: "{dl_class}",
                                    title: "{dl_title}",
                                    onclick: move |ev| {
                                        ev.stop_propagation();
                                        state.download_track(tr_dl.clone());
                                    },
                                    DownloadCircleIcon { size: 15, downloaded: cached }
                                }
                                button {
                                    class: if liked { "row-action-btn liked" } else { "row-action-btn" },
                                    title: if liked { "Удалить из любимых треков" } else { "Добавить в любимые треки" },
                                    onclick: move |ev| {
                                        ev.stop_propagation();
                                        state.toggle_like(tr_like.clone());
                                    },
                                    HeartIcon { size: 16, filled: liked }
                                }
                                div { class: "dur", "{tr.duration_str()}" }
                                button {
                                    class: "row-action-btn",
                                    title: "Ещё действия",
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

            if remaining_rows > 0 {
                div {
                    style: "display:flex;justify-content:center;padding:18px 0 28px;",
                    button {
                        id: "pl-load-more-trigger",
                        class: "action-pill-btn",
                        onclick: move |_| {
                            let cur_v = *visible_count.read();
                            visible_count.set((cur_v + PLAYLIST_PAGE_SIZE).min(total_rows));
                        },
                        "Показать ещё ({remaining_rows})"
                    }
                }
            }
        }
    }
}
