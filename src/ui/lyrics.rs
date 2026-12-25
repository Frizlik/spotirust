use crate::ui::{accent_color_for, AppState};
use dioxus::prelude::*;

#[component]
pub fn LyricsView() -> Element {
    let state = use_context::<AppState>();
    let cur_opt = state.current_track.read().clone();
    let lyr_opt = state.current_lyrics.read().clone();
    let is_loading = *state.lyrics_loading.read();

    let accent = cur_opt
        .as_ref()
        .map(|t| accent_color_for(&t.title))
        .unwrap_or("#1f5366");

    rsx! {
        div { class: "center-scroll",
            div {
                class: "lyrics-stage",
                style: "background: linear-gradient(180deg, {accent} 0%, rgba(18,18,18,0.85) 55%, #121212 100%);",
                {
                    if let Some(tr) = cur_opt {
                        let art_click = tr.artist.clone();
                        let art_id = Some(tr.artist_id.clone());
                        rsx! {
                            div { class: "lyrics-header",
                                if !tr.cover_url.is_empty() {
                                    img { src: "{tr.cover_url}" }
                                }
                                div {
                                    div { style: "font-size:26px;font-weight:900;letter-spacing:-0.5px;", "{tr.title}" }
                                    div {
                                        class: "right-track-artist",
                                        onclick: move |_| state.open_artist(art_click.clone(), art_id.clone()),
                                        "{tr.artist}"
                                    }
                                    div {
                                        if let Some(ref l) = lyr_opt {
                                            if !l.synced.is_empty() {
                                                span { class: "lyrics-badge", "Синхронизированный текст • клик по строке перематывает" }
                                            } else if l.instrumental {
                                                span { class: "lyrics-badge", "Инструментальная композиция" }
                                            } else {
                                                span { class: "lyrics-badge", "Текст песни • {l.source}" }
                                            }
                                        }
                                    }
                                }
                            }

                            if is_loading {
                                div { style: "color:rgba(255,255,255,0.75);font-size:17px;font-weight:600;", "Загружаю текст песни..." }
                            } else if let Some(lyr) = lyr_opt {
                                if lyr.instrumental {
                                    div { style: "color:rgba(255,255,255,0.88);font-size:22px;font-weight:800;", "Это инструментальный трек без вокала." }
                                } else if !lyr.synced.is_empty() {
                                    div { class: "lyrics-body",
                                        for (idx_l, (ts, text)) in lyr.synced.into_iter().enumerate() {
                                            div {
                                                key: "lyr-{idx_l}",
                                                class: "lyric-line",
                                                "data-ts": "{ts:.2}",
                                                onclick: move |_| {
                                                    let _ = document::eval(&format!("window.__spDeck?.seekToSec({ts:.2})"));
                                                },
                                                "{text}"
                                            }
                                        }
                                    }
                                } else {
                                    div { class: "lyric-plain", "{lyr.plain}" }
                                }
                            } else {
                                div { style: "color:rgba(255,255,255,0.72);font-size:17px;line-height:1.55;max-width:540px;",
                                    "Текст для этого трека пока не найден в базе LRCLIB."
                                }
                            }
                        }
                    } else {
                        rsx! {
                            div { style: "color:rgba(255,255,255,0.75);font-size:18px;font-weight:700;padding-top:24px;",
                                "Включи любой трек, чтобы увидеть текст песни."
                            }
                        }
                    }
                }
            }
        }
    }
}
