use crate::ui::icons::*;
use crate::ui::{AppState, Page, RightView};
use dioxus::prelude::*;
use rand::seq::SliceRandom;

#[component]
pub fn PlayerBar() -> Element {
    let state = use_context::<AppState>();
    let mut autoplay_wave = state.autoplay_wave;
    let mut right_open = state.right_panel_open;
    let mut right_view = state.right_view;

    let cur_track = state.current_track.read().clone();
    let is_playing = *state.is_playing.read();
    let cf = *state.crossfade_secs.read();
    let vol = *state.volume_pct.read();
    let muted = *state.is_muted.read();
    let display_vol = if muted { 0 } else { vol };
    let cur_page = state.current_page();
    let rp_open = *right_open.read();
    let rp_view = *right_view.read();

    let dur_text = cur_track
        .as_ref()
        .map(|t| t.duration_str())
        .unwrap_or_else(|| "0:00".into());

    rsx! {
        div { class: "player-bar",
            // СЛЕВА (30%): обложка 56x56 + название + исполнитель + лайк
            div { class: "pb-left",
                {
                    if let Some(tr) = cur_track {
                        let liked = state.is_liked(&tr.id);
                        let tr_like = tr.clone();
                        let tr_alb = tr.clone();
                        let art_click = tr.artist.clone();
                        let art_id = Some(tr.artist_id.clone());
                        rsx! {
                            img {
                                class: "cover",
                                style: "width:56px;height:56px;cursor:pointer;",
                                src: "{tr.cover_url}",
                                onclick: move |_| {
                                    right_open.set(true);
                                    right_view.set(RightView::NowPlaying);
                                }
                            }
                            div { class: "meta",
                                div {
                                    class: "title artist-link",
                                    style: "color:#fff;",
                                    onclick: move |_| state.open_album_for_track(tr_alb.clone()),
                                    "{tr.title}"
                                }
                                div {
                                    class: "sub artist-link",
                                    onclick: move |_| state.open_artist(art_click.clone(), art_id.clone()),
                                    "{tr.artist}"
                                }
                            }
                            button {
                                class: if liked { "icon-btn on" } else { "icon-btn" },
                                title: if liked { "Удалить из любимых треков" } else { "Добавить в любимые треки" },
                                onclick: move |_| state.toggle_like(tr_like.clone()),
                                HeartIcon { size: 17, filled: liked }
                            }
                        }
                    } else {
                        rsx! {}
                    }
                }
            }

            // ЦЕНТР (40%): кнопки управления + интерактивный ползунок
            div { class: "pb-center",
                div { class: "pb-btns",
                    button {
                        class: "ctrl-btn",
                        title: "Перемешать очередь",
                        onclick: move |_| {
                            let mut q_sig = state.queue;
                            let mut list = q_sig.read().clone();
                            if list.len() > 1 {
                                let mut rng = rand::thread_rng();
                                list.shuffle(&mut rng);
                                q_sig.set(list);
                                state.play_from_queue(0);
                            }
                        },
                        ShuffleIcon { size: 17 }
                    }
                    button {
                        class: "ctrl-btn",
                        title: "Предыдущий трек",
                        onclick: move |_| {
                            if let Some(idx) = *state.current_idx.read() {
                                if idx > 0 {
                                    state.play_from_queue(idx - 1);
                                }
                            }
                        },
                        PrevIcon { size: 19 }
                    }
                    button {
                        class: "pb-play",
                        title: if is_playing { "Пауза" } else { "Воспроизвести" },
                        onclick: move |_| state.toggle_play(),
                        if is_playing {
                            PauseIcon { size: 16, color: "#000000" }
                        } else {
                            PlayIcon { size: 16, color: "#000000" }
                        }
                    }
                    button {
                        class: "ctrl-btn",
                        title: "Следующий трек",
                        onclick: move |_| {
                            if let Some(idx) = *state.current_idx.read() {
                                if idx + 1 < state.queue.read().len() {
                                    state.play_from_queue(idx + 1);
                                } else {
                                    state.on_track_ended();
                                }
                            }
                        },
                        NextIcon { size: 19 }
                    }
                    button {
                        class: if *autoplay_wave.read() { "ctrl-btn on" } else { "ctrl-btn" },
                        title: "Бесконечная волна",
                        onclick: move |_| {
                            let cur = *autoplay_wave.read();
                            autoplay_wave.set(!cur);
                        },
                        WaveIcon { size: 18 }
                    }
                }

                div { class: "pb-scrub-row",
                    span { id: "pb-cur", "0:00" }
                    input {
                        id: "pb-scrub",
                        class: "sp-range scrub",
                        r#type: "range",
                        min: "0",
                        max: "100",
                        value: "0",
                        oninput: move |e| {
                            let val = e.value();
                            let _ = document::eval(&format!(
                                "const el=document.getElementById('pb-scrub');if(el)el.style.setProperty('--pct', '{val}%'); window.__spDeck?.seek({val})"
                            ));
                        }
                    }
                    span { id: "pb-dur", "{dur_text}" }
                }
            }

            // СПРАВА (30%): Сейчас играет + Lyrics + Очередь + Crossfade + Громкость + Fullscreen
            div { class: "pb-right",
                button {
                    class: if rp_open && rp_view == RightView::NowPlaying { "ctrl-btn on" } else { "ctrl-btn" },
                    title: "Сейчас играет",
                    onclick: move |_| {
                        if rp_open && rp_view == RightView::NowPlaying {
                            right_open.set(false);
                        } else {
                            right_view.set(RightView::NowPlaying);
                            right_open.set(true);
                        }
                    },
                    NowPlayingPanelIcon { size: 16, filled: rp_open && rp_view == RightView::NowPlaying }
                }

                button {
                    class: if cur_page == Page::Lyrics { "ctrl-btn on" } else { "ctrl-btn" },
                    title: "Текст",
                    onclick: move |_| {
                        if cur_page == Page::Lyrics {
                            state.go_back();
                        } else {
                            state.navigate(Page::Lyrics);
                        }
                    },
                    LyricsIcon { size: 17 }
                }

                button {
                    class: if rp_open && rp_view == RightView::UpNext { "ctrl-btn on" } else { "ctrl-btn" },
                    title: "Очередь",
                    onclick: move |_| {
                        if rp_open && rp_view == RightView::UpNext {
                            right_open.set(false);
                        } else {
                            right_view.set(RightView::UpNext);
                            right_open.set(true);
                        }
                    },
                    QueueIcon { size: 17 }
                }

                button {
                    class: if cf > 0 { "cf-badge on" } else { "cf-badge" },
                    title: "Плавный переход между треками",
                    onclick: move |_| {
                        let next_cf = match cf {
                            0 => 3,
                            3 => 5,
                            5 => 8,
                            8 => 12,
                            _ => 0,
                        };
                        state.set_crossfade(next_cf);
                    },
                    "{cf}с"
                }

                button {
                    class: "ctrl-btn",
                    title: "Выключить / включить звук",
                    onclick: move |_| state.toggle_mute(),
                    VolumeIcon { size: 18, level: vol, muted }
                }

                input {
                    class: "sp-range vol",
                    r#type: "range",
                    min: "0",
                    max: "100",
                    value: "{display_vol}",
                    style: "--pct:{display_vol}%;",
                    oninput: move |e| {
                        if let Ok(v) = e.value().parse::<u32>() {
                            state.set_volume(v);
                        }
                    }
                }

                button {
                    class: "ctrl-btn",
                    title: "Полноэкранный режим",
                    onclick: move |_| {
                        let _ = document::eval("if (document.fullscreenElement) { document.exitFullscreen(); } else { document.documentElement.requestFullscreen?.(); }");
                    },
                    FullscreenIcon { size: 16 }
                }
            }
        }
    }
}
