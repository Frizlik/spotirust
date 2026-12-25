use crate::ui::icons::*;
use crate::ui::{extract_library_artists, AppState, Page};
use dioxus::prelude::*;

#[derive(Clone, Copy, PartialEq)]
enum HomeFilter {
    All,
    Music,
    Wave,
}

#[component]
pub fn HomeView() -> Element {
    let state = use_context::<AppState>();
    let mut filter = use_signal(|| HomeFilter::All);
    let cur_filter = *filter.read();

    let playlists = state.playlists.read().clone();
    let made_for_you = state.made_for_you.read().clone();
    let new_releases = state.new_releases.read().clone();
    let recent_tracks = state.recent_tracks.read().clone();
    let lib_artists = extract_library_artists(&state.liked_cache.read(), &state.queue.read());

    let radio_cards: Vec<crate::spotify::Playlist> = if made_for_you.len() > 5 {
        made_for_you.iter().skip(5).cloned().collect()
    } else {
        made_for_you.iter().rev().cloned().collect()
    };

    rsx! {
        div { class: "center-scroll",
            div { class: "home-grad",
                div { class: "home-pills",
                    button {
                        class: if cur_filter == HomeFilter::All { "pill active" } else { "pill" },
                        onclick: move |_| filter.set(HomeFilter::All),
                        "Все"
                    }
                    button {
                        class: if cur_filter == HomeFilter::Music { "pill active" } else { "pill" },
                        onclick: move |_| filter.set(HomeFilter::Music),
                        "Музыка"
                    }
                    button {
                        class: if cur_filter == HomeFilter::Wave { "pill active" } else { "pill" },
                        onclick: move |_| filter.set(HomeFilter::Wave),
                        "Волна и Радио"
                    }
                }

                // Сетка быстрого доступа (2x4 на широком экране, 2x3 на среднем)
                div { class: "quick-grid",
                    div {
                        class: "quick-tile",
                        onclick: move |_| state.start_my_wave(),
                        div { class: "quick-tile-box quick-tile-wave",
                            WaveIcon { size: 24 }
                        }
                        div { class: "quick-tile-name", "Моя волна" }
                        div { class: "quick-play",
                            PlayIcon { size: 17, color: "#000000" }
                        }
                    }

                    div {
                        class: "quick-tile",
                        onclick: move |_| state.open_liked(false),
                        div { class: "quick-tile-box quick-tile-liked",
                            WhiteHeartIcon { size: 22 }
                        }
                        div { class: "quick-tile-name", "Любимые треки" }
                        div {
                            class: "quick-play",
                            onclick: move |ev| {
                                ev.stop_propagation();
                                state.open_liked(true);
                            },
                            PlayIcon { size: 17, color: "#000000" }
                        }
                    }

                    for (pl, pl_open, pl_play) in playlists.iter().take(6).map(|p| (p.clone(), p.clone(), p.clone())) {
                        div {
                            key: "qt-{pl.id}",
                            class: "quick-tile",
                            onclick: move |_| state.open_playlist(pl_open.clone(), false),
                            img { src: "{pl.cover_url}" }
                            div { class: "quick-tile-name", "{pl.name}" }
                            div {
                                class: "quick-play",
                                onclick: move |ev| {
                                    ev.stop_propagation();
                                    state.open_playlist(pl_play.clone(), true);
                                },
                                PlayIcon { size: 17, color: "#000000" }
                            }
                        }
                    }
                }
            }

            div { class: "center-pad",
                // 1. Специально для тебя
                if !made_for_you.is_empty() && cur_filter != HomeFilter::Wave {
                    div { class: "section-head",
                        div { class: "section-title", "Специально для тебя" }
                        button {
                            class: "show-all",
                            onclick: move |_| state.run_search("Daily Mix".into()),
                            "Показать все"
                        }
                    }
                    div { class: "h-scroll",
                        for (pl, pl_open, pl_play) in made_for_you.iter().take(10).map(|p| (p.clone(), p.clone(), p.clone())) {
                            div {
                                key: "mfy-{pl.id}",
                                class: "card",
                                onclick: move |_| state.open_playlist(pl_open.clone(), false),
                                div { class: "card-img-wrap",
                                    img { src: "{pl.cover_url}" }
                                    div {
                                        class: "card-play",
                                        onclick: move |ev| {
                                            ev.stop_propagation();
                                            state.open_playlist(pl_play.clone(), true);
                                        },
                                        PlayIcon { size: 20, color: "#000000" }
                                    }
                                }
                                div { class: "card-name", "{pl.name}" }
                                div { class: "card-sub", "{pl.owner}" }
                            }
                        }
                    }
                }

                // 2. Популярные радиостанции
                if !radio_cards.is_empty() {
                    div { class: "section-head",
                        div { class: "section-title", "Популярные радиостанции" }
                        button {
                            class: "show-all",
                            onclick: move |_| state.start_my_wave(),
                            "Запустить волну"
                        }
                    }
                    div { class: "h-scroll",
                        for (pl, pl_open, pl_play) in radio_cards.iter().take(10).map(|p| (p.clone(), p.clone(), p.clone())) {
                            div {
                                key: "rad-{pl.id}",
                                class: "card",
                                onclick: move |_| state.open_playlist(pl_open.clone(), false),
                                div { class: "card-img-wrap",
                                    img { src: "{pl.cover_url}" }
                                    div {
                                        class: "card-play",
                                        onclick: move |ev| {
                                            ev.stop_propagation();
                                            state.open_playlist(pl_play.clone(), true);
                                        },
                                        PlayIcon { size: 20, color: "#000000" }
                                    }
                                }
                                div { class: "card-name", "{pl.name}" }
                                div { class: "card-sub", "Радио • {pl.owner}" }
                            }
                        }
                    }
                }

                // 3. Недавно прослушанные
                if !recent_tracks.is_empty() && cur_filter != HomeFilter::Wave {
                    div { class: "section-head",
                        div { class: "section-title", "Недавно прослушанные" }
                    }
                    div { class: "h-scroll",
                        for (idx_r, tr, all_rec) in recent_tracks.iter().take(12).enumerate().map(|(i, t)| (i, t.clone(), recent_tracks.clone())) {
                            div {
                                key: "rec-{tr.id}-{idx_r}",
                                class: "card",
                                onclick: move |_| {
                                    let mut q = state.queue;
                                    let mut qt = state.queue_title;
                                    q.set(all_rec.clone());
                                    qt.set("Недавно прослушанные".into());
                                    state.play_from_queue(idx_r);
                                },
                                div { class: "card-img-wrap",
                                    img { src: "{tr.cover_url}" }
                                    div { class: "card-play",
                                        PlayIcon { size: 20, color: "#000000" }
                                    }
                                }
                                div { class: "card-name", "{tr.title}" }
                                div { class: "card-sub", "{tr.artist}" }
                            }
                        }
                    }
                }

                // 4. Новые релизы
                if !new_releases.is_empty() && cur_filter != HomeFilter::Wave {
                    div { class: "section-head",
                        div { class: "section-title", "Новые релизы" }
                        button {
                            class: "show-all",
                            onclick: move |_| state.run_search("Новые релизы".into()),
                            "Показать все"
                        }
                    }
                    div { class: "h-scroll",
                        for (alb, alb_open, alb_play) in new_releases.iter().map(|a| (a.clone(), a.clone(), a.clone())) {
                            div {
                                key: "nr-{alb.id}",
                                class: "card",
                                onclick: move |_| state.open_album(alb_open.clone(), String::new(), "Альбом".into(), false),
                                div { class: "card-img-wrap",
                                    img { src: "{alb.cover_url}" }
                                    div {
                                        class: "card-play",
                                        onclick: move |ev| {
                                            ev.stop_propagation();
                                            state.open_album(alb_play.clone(), String::new(), "Альбом".into(), true);
                                        },
                                        PlayIcon { size: 20, color: "#000000" }
                                    }
                                }
                                div { class: "card-name", "{alb.name}" }
                                div { class: "card-sub", "{alb.artist}" }
                            }
                        }
                    }
                }

                // 5. Твои любимые исполнители (круглые карточки)
                if !lib_artists.is_empty() {
                    div { class: "section-head",
                        div { class: "section-title", "Твои любимые исполнители" }
                        button {
                            class: "show-all",
                            onclick: move |_| state.navigate(Page::Library),
                            "Показать все"
                        }
                    }
                    div { class: "h-scroll",
                        for (aname, sp_id, cov) in lib_artists.into_iter().take(14) {
                            {
                                let a_click = aname.clone();
                                let id_click = sp_id.clone();
                                let initial = aname.chars().next().unwrap_or('A');
                                rsx! {
                                    div {
                                        key: "ha-{aname}",
                                        class: "card artist-card",
                                        onclick: move |_| state.open_artist(a_click.clone(), id_click.clone()),
                                        div { class: "card-img-wrap",
                                            if !cov.is_empty() {
                                                img { src: "{cov}" }
                                            } else {
                                                div {
                                                    style: "width:148px;height:148px;border-radius:999px;background:linear-gradient(135deg,#1DB954,#1e3264);display:flex;align-items:center;justify-content:center;font-size:46px;font-weight:900;color:#fff;",
                                                    "{initial}"
                                                }
                                            }
                                            div { class: "card-play",
                                                PlayIcon { size: 20, color: "#000000" }
                                            }
                                        }
                                        div { class: "card-name", "{aname}" }
                                        div { class: "card-sub", "Исполнитель" }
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
