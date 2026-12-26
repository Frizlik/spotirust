use crate::ui::icons::*;
use crate::ui::{accent_color_for, format_total_duration, AppState, LoadState};
use dioxus::prelude::*;
use rand::seq::SliceRandom;

#[component]
pub fn AlbumView() -> Element {
    let state = use_context::<AppState>();
    let alb_state = state.album_state.read().clone();
    let retry_req = state.last_album_req.read().clone();
    let cur_id = state.current_track.read().as_ref().map(|t| t.id.clone());
    let is_playing = *state.is_playing.read();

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
                    div { class: "center-pad", style: "padding-top:42px;color:#b3b3b3;font-size:15px;", "Загружаю альбом..." }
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
                        let alb_name_play = data.album.name.clone();
                        let alb_cov_play = data.album.cover_url.clone();
                        let alb_name_shuf = data.album.name.clone();
                        let alb_cov_shuf = data.album.cover_url.clone();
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
                                    onclick: move |_| {
                                        if !tracks_play.is_empty() {
                                            let mut q = state.queue;
                                            let mut qt = state.queue_title;
                                            let mut qc = state.queue_cover;
                                            q.set(tracks_play.clone());
                                            qt.set(alb_name_play.clone());
                                            qc.set(alb_cov_play.clone());
                                            state.play_from_queue(0);
                                        }
                                    },
                                    PlayIcon { size: 24, color: "#000000" }
                                }
                                button {
                                    class: "icon-btn",
                                    title: "Перемешать альбом",
                                    onclick: move |_| {
                                        let mut list = tracks_shuf.clone();
                                        if !list.is_empty() {
                                            let mut rng = rand::thread_rng();
                                            list.shuffle(&mut rng);
                                            let mut q = state.queue;
                                            let mut qt = state.queue_title;
                                            let mut qc = state.queue_cover;
                                            q.set(list);
                                            qt.set(alb_name_shuf.clone());
                                            qc.set(alb_cov_shuf.clone());
                                            state.play_from_queue(0);
                                        }
                                    },
                                    ShuffleIcon { size: 22 }
                                }
                            }

                            // Шапка таблицы альбома (без дублирующихся мини-обложек!)
                            div { id: "alb-table-head", class: "track-table-head album-mode",
                                div { style: "text-align:center;", "#" }
                                div { "Название" }
                                div { style: "display:flex;justify-content:flex-end;", ClockIcon { size: 15 } }
                            }

                            for (i, tr) in rows {
                                {
                                    let is_cur = cur_id.as_deref() == Some(tr.id.as_str());
                                    let liked = state.is_liked(&tr.id);
                                    let all_tr = data.tracks.clone();
                                    let alb_t = data.album.name.clone();
                                    let alb_c = data.album.cover_url.clone();
                                    let tr_like = tr.clone();
                                    let tr_menu = tr.clone();
                                    let art_c = tr.artist.clone();
                                    let art_id_c = Some(tr.artist_id.clone());
                                    rsx! {
                                        div {
                                            key: "alb-row-{tr.id}-{i}",
                                            class: if is_cur { "track-row album-mode playing" } else { "track-row album-mode" },
                                            onclick: move |_| {
                                                let mut q = state.queue;
                                                let mut qt = state.queue_title;
                                                let mut qc = state.queue_cover;
                                                q.set(all_tr.clone());
                                                qt.set(alb_t.clone());
                                                qc.set(alb_c.clone());
                                                state.play_from_queue(i);
                                            },
                                            div { class: "track-num-cell",
                                                span { class: "row-num-idle",
                                                    if is_cur { EqualizerIcon { playing: is_playing } } else { "{i + 1}" }
                                                }
                                                span { class: "row-play-hover", PlayIcon { size: 14, color: "#FFFFFF" } }
                                            }
                                            div { class: "meta",
                                                div { class: if is_cur { "title active" } else { "title" }, "{tr.title}" }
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
