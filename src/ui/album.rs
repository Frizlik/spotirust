use crate::ui::icons::*;
use crate::ui::{accent_color_for, format_total_duration, AppState, LoadState};
use dioxus::prelude::*;

#[component]
pub fn AlbumView() -> Element {
    let state = use_context::<AppState>();
    let alb_state = state.album_state.read().clone();
    let retry_req = state.last_album_req.read().clone();
    let cur_id = state.current_track.read().as_ref().map(|t| t.id.clone());
    let is_playing = *state.is_playing.read();
    let is_shuffle = *state.shuffle_enabled.read();
    let cached_ids = state.cached_track_ids.read().clone();
    let downloading_ids = state.downloading_track_ids.read().clone();

    rsx! {
        div {
            id: "alb-scroll-host",
            class: "center-scroll",
            onscroll: move |_| {
                let _ = document::eval(
                    "const h=document.getElementById('alb-scroll-host');const t=document.getElementById('alb-table-head');if(h&&t){t.classList.toggle('stuck',h.scrollTop>260);}",
                );
            },
            match alb_state {
                LoadState::Idle => rsx! {
                    div { class: "center-pad", style: "padding-top:42px;color:#b3b3b3;", "Выбери любой альбом, чтобы открыть треклист." }
                },
                LoadState::Loading => rsx! {
                    div { class: "skel-page",
                        div { class: "skel-hero",
                            div { class: "skel skel-hero-art" }
                            div { class: "skel-hero-lines",
                                div { class: "skel skel-line short" }
                                div { class: "skel skel-line title" }
                                div { class: "skel skel-line med" }
                            }
                        }
                        div { class: "skel-rows",
                            for idx_s in 0..8 {
                                div { key: "alb-sk-{idx_s}", class: "skel-row",
                                    div { class: "skel skel-thumb" }
                                    div { class: "skel-row-lines",
                                        div { class: "skel skel-line med" }
                                        div { class: "skel skel-line short" }
                                    }
                                }
                            }
                        }
                    }
                },
                LoadState::Error(err_msg) => rsx! {
                    div { class: "center-pad", style: "padding-top:36px;",
                        div { class: "artist-error-box",
                            div { style: "font-size:18px;font-weight:800;", "Не удалось открыть альбом" }
                            div { style: "font-size:13px;color:#b3b3b3;line-height:1.5;", "{err_msg}" }
                            if let Some(req) = retry_req {
                                button {
                                    class: "green-pill-btn",
                                    style: "align-self:flex-start;",
                                    onclick: move |_| state.open_album_req(req.clone()),
                                    "Повторить"
                                }
                            }
                        }
                    }
                },
                LoadState::Ready(data) => {
                        let accent = accent_color_for(&data.album.name);
                        let dur_text = format_total_duration(&data.tracks);
                        let art_click = data.album.artist.clone();
                        let tracks_play = data.tracks.clone();
                        let tracks_shuf = data.tracks.clone();
                        let tracks_dl = data.tracks.clone();
                        let alb_name_play = data.album.name.clone();
                        let alb_type_play = data.record_type.clone();
                        let alb_cov_play = data.album.cover_url.clone();
                        let alb_name_shuf = data.album.name.clone();
                        let alb_type_shuf = data.record_type.clone();
                        let alb_cov_shuf = data.album.cover_url.clone();
                        let all_cached = !data.tracks.is_empty()
                            && data
                                .tracks
                                .iter()
                                .all(|t| !t.id.is_empty() && cached_ids.contains(&t.id));
                        let any_downloading = data
                            .tracks
                            .iter()
                            .any(|t| downloading_ids.contains(&t.id));
                        let rows: Vec<(usize, crate::spotify::Track)> = data.tracks.iter().cloned().enumerate().collect();
                        rsx! {
                            div {
                                class: "pl-hero",
                                style: "background: linear-gradient(180deg, {accent} 0%, rgba(18,18,18,0.65) 75%, #121212 100%);",
                                if !data.album.cover_url.is_empty() {
                                    img { class: "pl-hero-cover", src: "{data.album.cover_url}" }
                                }
                                div { class: "pl-hero-meta",
                                    div { class: "pl-hero-type", "{data.record_type}" }
                                    div { class: "pl-hero-title", "{data.album.name}" }
                                    div { class: "pl-hero-sub",
                                        span {
                                            class: "artist-link",
                                            style: "color:#fff;font-weight:800;",
                                            onclick: move |_| state.open_artist(art_click.clone(), None),
                                            "{data.album.artist}"
                                        }
                                        if !data.release_year.is_empty() {
                                            span { "• {data.release_year}" }
                                        }
                                        span { "• {data.tracks.len()} треков, {dur_text}" }
                                    }
                                }
                            }

                            div { class: "action-bar",
                                button {
                                    class: "big-play-btn",
                                    title: "Слушать альбом",
                                    "data-sp-play-track": "1",
                                    onclick: move |_| {
                                        if !tracks_play.is_empty() {
                                            state.play_list_at(
                                                tracks_play.clone(),
                                                0,
                                                alb_name_play.clone(),
                                                alb_type_play.clone(),
                                                alb_cov_play.clone(),
                                                false,
                                            );
                                        }
                                    },
                                    PlayIcon { size: 24, color: "#000000" }
                                }
                                button {
                                    class: if is_shuffle { "icon-btn on" } else { "icon-btn" },
                                    title: "Перемешать альбом (честный Fisher-Yates)",
                                    "data-sp-play-track": "1",
                                    onclick: move |_| {
                                        if !tracks_shuf.is_empty() {
                                            let mut qt = state.queue_title;
                                            let mut qs = state.queue_subtitle;
                                            let mut qc = state.queue_cover;
                                            let mut ql = state.queue_is_liked;
                                            qt.set(alb_name_shuf.clone());
                                            qs.set(alb_type_shuf.clone());
                                            qc.set(alb_cov_shuf.clone());
                                            ql.set(false);
                                            state.shuffle_and_play_list(tracks_shuf.clone());
                                        }
                                    },
                                    ShuffleIcon { size: 22 }
                                }
                                button {
                                    class: if all_cached { "action-pill-btn on" } else { "action-pill-btn" },
                                    title: if all_cached {
                                        "Весь альбом сохранён офлайн"
                                    } else {
                                        "Скачать все треки альбома в офлайн-кэш"
                                    },
                                    disabled: data.tracks.is_empty(),
                                    onclick: move |_| {
                                        state.download_tracks_batch(tracks_dl.clone());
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
                            }

                            // Шапка таблицы альбома (без дублирующихся мини-обложек!)
                            div { id: "alb-table-head", class: "track-table-head album-mode",
                                div { style: "text-align:center;", "#" }
                                div { "Название" }
                                div { style: "display:flex;justify-content:flex-end;", ClockIcon { size: 15 } }
                            }

                            for (i, row_key, tr) in {
                                let mut seen = std::collections::HashMap::new();
                                rows.into_iter()
                                    .map(|(i, tr)| {
                                        let rk = crate::ui::unique_track_row_key(&mut seen, &tr.id);
                                        (i, rk, tr)
                                    })
                                    .collect::<Vec<_>>()
                            } {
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
                                    let all_tr = data.tracks.clone();
                                    let alb_t = data.album.name.clone();
                                    let alb_rt = data.record_type.clone();
                                    let alb_c = data.album.cover_url.clone();
                                    let tr_id_play = tr.id.clone();
                                    let tr_dl = tr.clone();
                                    let tr_like = tr.clone();
                                    let tr_menu = tr.clone();
                                    let tr_ctx = tr.clone();
                                    let tr_hover = tr.clone();
                                    let art_c = tr.artist.clone();
                                    let art_id_c = Some(tr.artist_id.clone());
                                    rsx! {
                                        div {
                                            key: "{row_key}",
                                            class: if is_cur { "track-row album-mode playing" } else { "track-row album-mode" },
                                            "data-sp-play-track": "1",
                                            onmouseenter: move |_| state.schedule_hover_preresolve(tr_hover.clone()),
                                            onclick: move |_| {
                                                state.play_list_for_track(
                                                    all_tr.clone(),
                                                    &tr_id_play,
                                                    alb_t.clone(),
                                                    alb_rt.clone(),
                                                    alb_c.clone(),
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
                                                span { class: "row-play-hover", PlayIcon { size: 14, color: "#FFFFFF" } }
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
                                                            state.open_artist(art_c.clone(), art_id_c.clone());
                                                        },
                                                        "{tr.artist}"
                                                    }
                                                }
                                            }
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

                            // Футер с датой релиза
                            div { class: "center-pad", style: "margin-top:26px;font-size:12px;color:#a7a7a7;line-height:1.6;",
                                if !data.release_year.is_empty() {
                                    div { "Дата выхода: {data.release_year}" }
                                }
                                div { "{data.album.name} • {data.album.artist}" }
                            }
                        }
                }
            }
        }
    }
}
