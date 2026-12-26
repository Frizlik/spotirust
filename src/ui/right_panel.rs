use crate::artist as artist_api;
use crate::ui::icons::*;
use crate::ui::{AppState, Page, RightView};
use dioxus::prelude::*;

#[component]
pub fn RightPanel() -> Element {
    let state = use_context::<AppState>();
    let mut right_open = state.right_panel_open;
    let mut right_view = state.right_view;

    let is_open = *right_open.read();
    let cur_view = *right_view.read();
    let queue_title = state.queue_title.read().clone();
    let heading_text = if cur_view == RightView::NowPlaying {
        if queue_title.is_empty() {
            "Сейчас играет".to_string()
        } else {
            queue_title
        }
    } else {
        "Очередь".to_string()
    };
    let queue_snapshot = state.queue.read().clone();
    let cur_idx = state.current_idx.read().unwrap_or(0);
    let upcoming: Vec<(usize, crate::spotify::Track)> = queue_snapshot
        .iter()
        .enumerate()
        .skip(cur_idx.saturating_add(1))
        .take(20)
        .map(|(i, t)| (i, t.clone()))
        .collect();

    rsx! {
        div { class: if is_open { "right-col open" } else { "right-col" },
            div { class: "right-top",
                div { class: "right-heading", "{heading_text}" }
                div { style: "display:flex;align-items:center;gap:4px;",
                    button {
                        class: "pill",
                        style: "font-size:11px;padding:4px 10px;",
                        onclick: move |_| {
                            let next = if *right_view.read() == RightView::NowPlaying {
                                RightView::UpNext
                            } else {
                                RightView::NowPlaying
                            };
                            right_view.set(next);
                        },
                        if cur_view == RightView::NowPlaying { "Очередь" } else { "Сейчас играет" }
                    }
                    button {
                        class: "icon-btn",
                        title: "Закрыть",
                        onclick: move |_| right_open.set(false),
                        CloseIcon { size: 16 }
                    }
                }
            }

            if cur_view == RightView::UpNext {
                if let Some(tr) = state.current_track.read().clone() {
                    div { style: "font-size:12px;font-weight:700;color:#b3b3b3;", "Сейчас играет" }
                    div { class: "row selected",
                        img { class: "cover", src: "{tr.cover_url}" }
                        div { class: "meta",
                            div { class: "title active", "{tr.title}" }
                            div { class: "sub", "{tr.artist}" }
                        }
                    }
                }
                div { style: "font-size:12px;font-weight:700;color:#b3b3b3;margin-top:4px;", "Далее в очереди" }
                if upcoming.is_empty() {
                    div { style: "font-size:13px;color:#888;padding:8px 4px;", "Очередь пуста." }
                } else {
                    for (idx_next, tr_next) in upcoming {
                        div {
                            key: "rp-up-{tr_next.id}-{idx_next}",
                            class: "row",
                            onclick: move |_| state.play_from_queue(idx_next),
                            img { class: "cover", src: "{tr_next.cover_url}" }
                            div { class: "meta",
                                div { class: "title", "{tr_next.title}" }
                                div { class: "sub", "{tr_next.artist}" }
                            }
                            button {
                                class: "icon-btn",
                                title: "Удалить из очереди",
                                onclick: move |ev| {
                                    ev.stop_propagation();
                                    state.remove_from_queue(idx_next);
                                },
                                CloseIcon { size: 14 }
                            }
                        }
                    }
                }
            } else {
                {
                    if let Some(tr) = state.current_track.read().clone() {
                        let liked = state.is_liked(&tr.id);
                        let tr_like = tr.clone();
                        let art_click = tr.artist.clone();
                        let art_id_click = Some(tr.artist_id.clone());
                        let art_card_click = tr.artist.clone();
                        let art_card_id = Some(tr.artist_id.clone());
                        let lyr_preview = state.current_lyrics.read().as_ref().map(|l| {
                            if l.instrumental {
                                "Инструментальная композиция".to_string()
                            } else if !l.synced.is_empty() {
                                l.synced
                                    .iter()
                                    .take(4)
                                    .map(|(_, line)| line.as_str())
                                    .collect::<Vec<_>>()
                                    .join("\n")
                            } else {
                                l.plain.lines().take(4).collect::<Vec<_>>().join("\n")
                            }
                        });
                        rsx! {
                            img { class: "right-cover", src: "{tr.cover_url}" }
                            div { class: "right-track-row",
                                div { style: "min-width:0;",
                                    div { class: "right-track-title", "{tr.title}" }
                                    div {
                                        class: "right-track-artist",
                                        onclick: move |_| state.open_artist(art_click.clone(), art_id_click.clone()),
                                        "{tr.artist}"
                                    }
                                }
                                button {
                                    class: if liked { "icon-btn on" } else { "icon-btn" },
                                    title: if liked { "Удалить из любимых треков" } else { "Добавить в любимые треки" },
                                    onclick: move |_| state.toggle_like(tr_like.clone()),
                                    HeartIcon { size: 20, filled: liked }
                                }
                            }

                            // Кнопка режима клипа (как «Переключить на клип» в Spotify)
                            button {
                                class: "clip-switch-btn",
                                onclick: move |_| state.open_clip_view(),
                                VideoClipIcon { size: 16 }
                                span { "Переключить на клип" }
                            }

                            // Предпросмотр текста песни
                            div {
                                class: "lyrics-card-mini",
                                onclick: move |_| state.navigate(Page::Lyrics),
                                div { style: "display:flex;justify-content:space-between;align-items:center;",
                                    span { style: "font-size:13px;font-weight:800;", "Текст" }
                                    LyricsIcon { size: 15 }
                                }
                                if *state.lyrics_loading.read() {
                                    div { class: "lyrics-card-mini-text", style: "opacity:0.7;", "Загружаю текст песни..." }
                                } else if let Some(prev) = lyr_preview {
                                    div { class: "lyrics-card-mini-text", "{prev}" }
                                } else {
                                    div { class: "lyrics-card-mini-text", style: "opacity:0.65;", "Нажми, чтобы открыть экран текста" }
                                }
                            }

                            // Карточка «Об исполнителе»
                            if let Some(summary) = state.current_artist_summary.read().clone() {
                                div {
                                    class: "about-artist-card",
                                    onclick: move |_| state.open_artist(art_card_click.clone(), art_card_id.clone()),
                                    div { class: "about-artist-banner",
                                        if !summary.image_url.is_empty() {
                                            img { src: "{summary.image_url}" }
                                        }
                                        div { class: "about-artist-tag", "Об исполнителе" }
                                    }
                                    div { class: "about-artist-body",
                                        div { class: "about-artist-name", "{summary.name}" }
                                        div { class: "about-artist-stat",
                                            "{artist_api::format_count(summary.fans_count)} {summary.listeners_label}"
                                        }
                                        if !summary.bio.is_empty() {
                                            div {
                                                style: "font-size:12px;color:#b3b3b3;line-height:1.42;display:-webkit-box;-webkit-line-clamp:3;-webkit-box-orient:vertical;overflow:hidden;",
                                                "{summary.bio}"
                                            }
                                        }
                                    }
                                }
                            }

                            // Карточка «Далее в очереди»
                            if let Some((next_idx, next_tr)) = upcoming.first().cloned() {
                                div { class: "upnext-card",
                                    div { class: "upnext-head",
                                        span { "Далее в очереди" }
                                        button {
                                            class: "show-all",
                                            onclick: move |_| right_view.set(RightView::UpNext),
                                            "Показать все"
                                        }
                                    }
                                    div {
                                        class: "row",
                                        style: "padding:4px 0;",
                                        onclick: move |_| state.play_from_queue(next_idx),
                                        img { class: "cover", src: "{next_tr.cover_url}" }
                                        div { class: "meta",
                                            div { class: "title", "{next_tr.title}" }
                                            div { class: "sub", "{next_tr.artist}" }
                                        }
                                    }
                                }
                            }
                        }
                    } else {
                        rsx! {
                            div { style: "color:#a7a7a7;font-size:13px;margin-top:16px;line-height:1.55;",
                                "Включи любой трек, открой профиль артиста или запусти «Мою волну»."
                            }
                        }
                    }
                }
            }
        }
    }
}
