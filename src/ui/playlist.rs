use crate::ui::icons::*;
use crate::ui::{accent_color_for, format_total_duration, AppState};
use dioxus::prelude::*;
use rand::seq::SliceRandom;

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

    rsx! {
        div {
            id: "pl-scroll-host",
            class: "center-scroll",
            onscroll: move |_| {
                let _ = document::eval(
                    "const h=document.getElementById('pl-scroll-host');const t=document.getElementById('pl-table-head');if(h&&t){t.classList.toggle('stuck',h.scrollTop>270);}",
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
                    onclick: move |_| {
                        if !state.queue.read().is_empty() {
                            state.play_from_queue(0);
                        }
                    },
                    PlayIcon { size: 24, color: "#000000" }
                }
                button {
                    class: "icon-btn",
                    title: "Перемешать",
                    onclick: move |_| {
                        let mut q_sig = state.queue;
                        let mut list = q_sig.read().clone();
                        if !list.is_empty() {
                            let mut rng = rand::thread_rng();
                            list.shuffle(&mut rng);
                            q_sig.set(list);
                            state.play_from_queue(0);
                        }
                    },
                    ShuffleIcon { size: 22 }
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

            for (orig_idx, tr) in rows {
                {
                    let is_cur = cur_id.as_deref() == Some(tr.id.as_str());
                    let liked = state.is_liked(&tr.id);
                    let tr_like = tr.clone();
                    let tr_menu = tr.clone();
                    let tr_album_click = tr.clone();
                    let art_click = tr.artist.clone();
                    let art_id_click = Some(tr.artist_id.clone());
                    let row_num = orig_idx + 1;
                    rsx! {
                        div {
                            key: "pl-row-{tr.id}-{orig_idx}",
                            class: if is_cur { "track-row playing" } else { "track-row" },
                            onclick: move |_| state.play_from_queue(orig_idx),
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
                                img { class: "cover", src: "{tr.cover_url}" }
                                div { class: "meta",
                                    div { class: if is_cur { "title active" } else { "title" }, "{tr.title}" }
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
        }
    }
}
