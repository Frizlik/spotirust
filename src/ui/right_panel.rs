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
        .take(30)
        .map(|(i, t)| (i, t.clone()))
        .collect();

    rsx! {
        div { class: if is_open { "right-col open" } else { "right-col" },
            div { class: "right-top",
                div { class: "right-heading", "{heading_text}" }
                button {
                    class: "icon-btn",
                    title: "Закрыть",
                    onclick: move |_| right_open.set(false),
                    CloseIcon { size: 16 }
                }
            }

            div { class: "rp-tabs",
                button {
                    class: if cur_view == RightView::NowPlaying { "rp-tab active" } else { "rp-tab" },
                    onclick: move |_| right_view.set(RightView::NowPlaying),
                    "Сейчас играет"
                }
                button {
                    class: if cur_view == RightView::UpNext { "rp-tab active" } else { "rp-tab" },
                    onclick: move |_| right_view.set(RightView::UpNext),
                    "Очередь"
                }
            }

            if cur_view == RightView::UpNext {
                {
                    let cur_tr_opt = { state.current_track.read().clone() };
                    if let Some(tr) = cur_tr_opt {
                        let tr_ctx = tr.clone();
                        rsx! {
                            div { style: "font-size:12px;font-weight:700;color:var(--text-subdued);", "Сейчас играет" }
                            div {
                                class: "row selected",
                                oncontextmenu: move |ev| {
                                    ev.prevent_default();
                                    let coords = ev.client_coordinates();
                                    state.open_track_menu(tr_ctx.clone(), coords.x, coords.y);
                                },
                                img { class: "cover", src: "{tr.cover_url}" }
                                div { class: "meta",
                                    div { class: "title active", "{tr.title}" }
                                    div { class: "sub", "{tr.artist}" }
                                }
                            }
                        }
                    } else {
                        rsx! {}
                    }
                }

                div { class: "rp-queue-actions", style: "margin-top:4px;gap:6px;flex-wrap:wrap;",
                    span { style: "font-size:12px;font-weight:700;color:var(--text-subdued);", "Далее в очереди" }
                    div { style: "display:flex;align-items:center;gap:6px;",
                        {
                            let auto_on = *state.autoplay_wave.read();
                            rsx! {
                                button {
                                    class: if auto_on { "rp-shuffle-btn active" } else { "rp-shuffle-btn" },
                                    style: if auto_on { "border-color:var(--accent);color:var(--bright-accent);" } else { "" },
                                    title: "Радио по треку (Autoplay): автоматически добавлять похожие треки в конец очереди",
                                    onclick: move |_| state.set_autoplay_wave(!auto_on),
                                    WaveIcon { size: 13 }
                                    span { "Autoplay" }
                                }
                            }
                        }
                        if upcoming.len() > 1 {
                            button {
                                class: "rp-shuffle-btn",
                                title: "Перемешать оставшуюся очередь",
                                onclick: move |_| state.shuffle_remaining_queue(),
                                ShuffleIcon { size: 13 }
                                span { "Перемешать" }
                            }
                        }
                    }
                }

                if upcoming.is_empty() {
                    div { style: "font-size:13px;color:var(--text-muted);padding:8px 4px;", "Очередь пуста." }
                } else {
                    for (row_key, tr_next) in {
                        let mut seen = std::collections::HashMap::new();
                        upcoming
                            .into_iter()
                            .map(|(_idx_next, tr_next)| {
                                let rk = crate::ui::unique_track_row_key(&mut seen, &tr_next.id);
                                (rk, tr_next)
                            })
                            .collect::<Vec<_>>()
                    } {
                        {
                            let tr_play = tr_next.clone();
                            let tr_rm_id = tr_next.id.clone();
                            let tr_ctx = tr_next.clone();
                            rsx! {
                                div {
                                    key: "{row_key}",
                                    class: "row",
                                    "data-sp-play-track": "1",
                                    onclick: move |_| state.play_track_in_queue(tr_play.clone()),
                                    oncontextmenu: move |ev| {
                                        ev.prevent_default();
                                        let coords = ev.client_coordinates();
                                        state.open_track_menu(tr_ctx.clone(), coords.x, coords.y);
                                    },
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
                                            state.remove_from_queue_by_id(&tr_rm_id);
                                        },
                                        CloseIcon { size: 14 }
                                    }
                                }
                            }
                        }
                    }
                }
            } else {
                {
                    let cur_tr_now = { state.current_track.read().clone() };
                    let art_sum_now = { state.current_artist_summary.read().clone() };
                    if let Some(tr) = cur_tr_now {
                        let liked = state.is_liked(&tr.id);
                        let is_cached = state.is_track_cached(&tr.id);
                        let is_downloading = state.is_track_downloading(&tr.id);
                        let tr_like = tr.clone();
                        let tr_dl = tr.clone();
                        let tr_alb = tr.clone();
                        let art_click = tr.artist.clone();
                        let art_id_click = Some(tr.artist_id.clone());
                        let art_card_click = tr.artist.clone();
                        let art_card_id = Some(tr.artist_id.clone());
                        let lyr_source = state
                            .current_lyrics
                            .read()
                            .as_ref()
                            .map(|l| l.source.clone())
                            .unwrap_or_default();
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
                        let dl_class = if is_cached {
                            "dl-btn visible cached"
                        } else if is_downloading {
                            "dl-btn visible loading"
                        } else {
                            "dl-btn visible"
                        };
                        let dl_title = if is_cached {
                            "Сохранено офлайн"
                        } else if is_downloading {
                            "Скачивание офлайн..."
                        } else {
                            "Скачать трек офлайн"
                        };
                        rsx! {
                            img { class: "right-cover", src: "{tr.cover_url}" }
                            div { class: "right-track-row",
                                div { style: "min-width:0;flex:1;",
                                    div {
                                        class: "right-track-title",
                                        style: "cursor:pointer;",
                                        onclick: move |_| state.open_album_for_track(tr_alb.clone()),
                                        "{tr.title}"
                                    }
                                    div {
                                        class: "right-track-artist",
                                        onclick: move |_| state.open_artist(art_click.clone(), art_id_click.clone()),
                                        "{tr.artist}"
                                    }
                                }
                                div { class: "right-track-actions",
                                    button {
                                        class: "{dl_class}",
                                        title: "{dl_title}",
                                        onclick: move |_| state.download_track(tr_dl.clone()),
                                        DownloadCircleIcon { size: 19, downloaded: is_cached }
                                    }
                                    button {
                                        class: if liked { "icon-btn on" } else { "icon-btn" },
                                        title: if liked { "Удалить из любимых треков" } else { "Добавить в любимые треки" },
                                        onclick: move |_| state.toggle_like(tr_like.clone()),
                                        HeartIcon { size: 20, filled: liked }
                                    }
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
                                div { style: "display:flex;justify-content:space-between;align-items:center;gap:8px;",
                                    span { style: "font-size:13px;font-weight:800;", "Предпросмотр текста" }
                                    div { style: "display:flex;align-items:center;gap:6px;",
                                        if !lyr_source.is_empty() {
                                            span {
                                                class: if lyr_source.eq_ignore_ascii_case("Genius") { "lyrics-source-badge genius" } else { "lyrics-source-badge" },
                                                style: "font-size:10px;padding:1px 7px;",
                                                "{lyr_source}"
                                            }
                                        }
                                        LyricsIcon { size: 15 }
                                    }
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
                            if let Some(summary) = art_sum_now {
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
                                                style: "font-size:12px;color:var(--text-subdued);line-height:1.42;display:-webkit-box;-webkit-line-clamp:3;-webkit-box-orient:vertical;overflow:hidden;",
                                                "{summary.bio}"
                                            }
                                        }
                                    }
                                }
                            }

                            // Карточка «Далее в очереди»
                            if let Some((_next_idx, next_tr)) = upcoming.first().cloned() {
                                {
                                    let next_play = next_tr.clone();
                                    let next_ctx = next_tr.clone();
                                    rsx! {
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
                                                "data-sp-play-track": "1",
                                                onclick: move |_| state.play_track_in_queue(next_play.clone()),
                                                oncontextmenu: move |ev| {
                                                    ev.prevent_default();
                                                    let coords = ev.client_coordinates();
                                                    state.open_track_menu(next_ctx.clone(), coords.x, coords.y);
                                                },
                                                img { class: "cover", src: "{next_tr.cover_url}" }
                                                div { class: "meta",
                                                    div { class: "title", "{next_tr.title}" }
                                                    div { class: "sub", "{next_tr.artist}" }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    } else {
                        rsx! {
                            div { style: "color:var(--text-muted);font-size:13px;margin-top:16px;line-height:1.55;",
                                "Включи любой трек, открой профиль артиста или запусти «Мою волну»."
                            }
                        }
                    }
                }
            }
        }
    }
}
