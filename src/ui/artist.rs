use crate::artist as artist_api;
use crate::spotify::Track;
use crate::ui::icons::*;
use crate::ui::AppState;
use dioxus::prelude::*;
use rand::seq::SliceRandom;

#[derive(Clone, Copy, PartialEq)]
enum DiscoFilter {
    Popular,
    Albums,
    Singles,
}

#[component]
pub fn ArtistView() -> Element {
    let state = use_context::<AppState>();
    let mut followed_artists = state.followed_artists;
    let mut show_all_top = use_signal(|| false);
    let mut disco_filter = use_signal(|| DiscoFilter::Popular);

    let is_loading = *state.artist_loading.read();
    let cur_id = state.current_track.read().as_ref().map(|t| t.id.clone());
    let cur_title = state.current_track.read().as_ref().map(|t| t.title.clone());
    let is_playing = *state.is_playing.read();
    let expand_top = *show_all_top.read();
    let cur_disco = *disco_filter.read();

    rsx! {
        div { class: "center-scroll",
            if is_loading {
                div { class: "center-pad", style: "padding-top:42px;color:#b3b3b3;", "Загружаю профиль исполнителя..." }
            } else {
                {
                    if let Some(prof) = state.artist_profile.read().clone() {
                        let prof_name_follow = prof.name.clone();
                        let is_following = followed_artists.read().contains(&prof.name.to_lowercase());
                        let top_tracks_all: Vec<Track> = prof.top_tracks.iter().map(|t| t.track.clone()).collect();
                        let top_play = top_tracks_all.clone();
                        let top_shuf = top_tracks_all.clone();
                        let first_for_radio = top_tracks_all.first().cloned();
                        let pname_play = prof.name.clone();
                        let pcov_play = prof.image_url.clone();
                        let pname_shuf = prof.name.clone();
                        let pcov_shuf = prof.image_url.clone();

                        let visible_count = if expand_top { prof.top_tracks.len() } else { prof.top_tracks.len().min(5) };
                        let visible_top: Vec<(usize, artist_api::ArtistTrack)> = prof
                            .top_tracks
                            .iter()
                            .take(visible_count)
                            .cloned()
                            .enumerate()
                            .collect();

                        let filtered_disco: Vec<artist_api::ArtistAlbum> = prof
                            .discography
                            .iter()
                            .filter(|d| match cur_disco {
                                DiscoFilter::Popular => true,
                                DiscoFilter::Albums => d.record_type == "Альбом" || d.record_type == "Сборник",
                                DiscoFilter::Singles => d.record_type == "Сингл" || d.record_type == "EP",
                            })
                            .cloned()
                            .collect();

                        rsx! {
                            // HERO BANNER АРТИСТА
                            div { class: "artist-hero",
                                if !prof.image_url.is_empty() {
                                    img { class: "artist-hero-bg", src: "{prof.image_url}" }
                                }
                                div { class: "artist-hero-content",
                                    if prof.verified {
                                        div { class: "verified-row",
                                            VerifiedIcon { size: 22 }
                                            span { "Подтверждённый исполнитель" }
                                        }
                                    }
                                    div { class: "artist-hero-name", "{prof.name}" }
                                    div { class: "artist-hero-stats",
                                        if prof.albums_count > 0 {
                                            "{artist_api::format_count(prof.fans_count)} {prof.listeners_label} • {prof.albums_count} релизов"
                                        } else {
                                            "{artist_api::format_count(prof.fans_count)} {prof.listeners_label}"
                                        }
                                    }
                                }
                            }

                            // ПАНЕЛЬ ДЕЙСТВИЙ
                            div { class: "action-bar",
                                button {
                                    class: "big-play-btn",
                                    title: "Слушать популярные треки",
                                    onclick: move |_| {
                                        if !top_play.is_empty() {
                                            state.open_playlist_view(
                                                pname_play.clone(),
                                                "ПОПУЛЯРНЫЕ ТРЕКИ".into(),
                                                String::new(),
                                                pcov_play.clone(),
                                                false,
                                                String::new(),
                                                top_play.clone(),
                                                true,
                                            );
                                        }
                                    },
                                    PlayIcon { size: 24, color: "#000000" }
                                }
                                button {
                                    class: "icon-btn",
                                    title: "Перемешать треки артиста",
                                    onclick: move |_| {
                                        let mut list = top_shuf.clone();
                                        if !list.is_empty() {
                                            let mut rng = rand::thread_rng();
                                            list.shuffle(&mut rng);
                                            state.open_playlist_view(
                                                pname_shuf.clone(),
                                                "МИКС ПО ИСПОЛНИТЕЛЮ".into(),
                                                String::new(),
                                                pcov_shuf.clone(),
                                                false,
                                                String::new(),
                                                list,
                                                true,
                                            );
                                        }
                                    },
                                    ShuffleIcon { size: 22 }
                                }
                                button {
                                    class: if is_following { "follow-btn on" } else { "follow-btn" },
                                    onclick: move |_| {
                                        let mut set = followed_artists.read().clone();
                                        let k = prof_name_follow.to_lowercase();
                                        if !set.remove(&k) {
                                            set.insert(k);
                                        }
                                        followed_artists.set(set);
                                    },
                                    if is_following { "Вы подписаны" } else { "Подписаться" }
                                }
                                if let Some(radio_seed) = first_for_radio {
                                    button {
                                        class: "follow-btn",
                                        onclick: move |_| state.start_radio_for_track(radio_seed.clone()),
                                        RadioIcon { size: 15 }
                                        span { "Радио исполнителя" }
                                    }
                                }
                            }

                            // ПОПУЛЯРНЫЕ ТРЕКИ (ТОП-5 + ПОКАЗАТЬ ЕЩЁ)
                            div { class: "center-pad",
                                div { class: "section-head", style: "margin-top:4px;",
                                    div { class: "section-title", "Популярные треки" }
                                }
                            }
                            for (i, item) in visible_top {
                                {
                                    let is_cur = cur_id.as_deref() == Some(item.track.id.as_str())
                                        || cur_title.as_deref() == Some(item.track.title.as_str());
                                    let liked = state.is_liked(&item.track.id);
                                    let all_top_row = top_tracks_all.clone();
                                    let pname_row = prof.name.clone();
                                    let pcov_row = prof.image_url.clone();
                                    let tr_like = item.track.clone();
                                    let tr_menu = item.track.clone();
                                    let dur_label = if item.track.duration_ms > 0 {
                                        item.track.duration_str()
                                    } else {
                                        "—".to_string()
                                    };
                                    rsx! {
                                        div {
                                            key: "art-top-{item.track.id}-{i}",
                                            class: if is_cur { "track-row compact playing" } else { "track-row compact" },
                                            onclick: move |_| {
                                                let mut q = state.queue;
                                                let mut qt = state.queue_title;
                                                let mut qs = state.queue_subtitle;
                                                let mut qc = state.queue_cover;
                                                q.set(all_top_row.clone());
                                                qt.set(pname_row.clone());
                                                qs.set("ПОПУЛЯРНЫЕ ТРЕКИ".into());
                                                qc.set(pcov_row.clone());
                                                state.play_from_queue(i);
                                            },
                                            div { class: "track-num-cell",
                                                span { class: "row-num-idle",
                                                    if is_cur { EqualizerIcon { playing: is_playing } } else { "{i + 1}" }
                                                }
                                                span { class: "row-play-hover", PlayIcon { size: 14, color: "#FFFFFF" } }
                                            }
                                            div { class: "track-main",
                                                img { class: "cover", src: "{item.track.cover_url}" }
                                                div { class: "meta",
                                                    div { class: if is_cur { "title active" } else { "title" }, "{item.track.title}" }
                                                    div { class: "sub", "{item.track.artist}" }
                                                }
                                            }
                                            div { class: "track-plays", "{artist_api::format_count(item.play_count)}" }
                                            div { class: "track-actions-cell",
                                                button {
                                                    class: if liked { "row-action-btn liked" } else { "row-action-btn" },
                                                    onclick: move |ev| {
                                                        ev.stop_propagation();
                                                        state.toggle_like(tr_like.clone());
                                                    },
                                                    HeartIcon { size: 16, filled: liked }
                                                }
                                                div { class: "dur", "{dur_label}" }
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
                            if prof.top_tracks.len() > 5 {
                                div { class: "center-pad", style: "margin-top:8px;",
                                    button {
                                        class: "show-all",
                                        onclick: move |_| {
                                            let cur = *show_all_top.read();
                                            show_all_top.set(!cur);
                                        },
                                        if expand_top { "Свернуть" } else { "Показать ещё" }
                                    }
                                }
                            }

                            // ДИСКОГРАФИЯ С ФИЛЬТРАМИ
                            if !prof.discography.is_empty() {
                                div { class: "center-pad",
                                    div { class: "section-head",
                                        div { class: "section-title", "Дискография" }
                                    }
                                    div { style: "display:flex;gap:8px;margin-bottom:14px;",
                                        button { class: if cur_disco == DiscoFilter::Popular { "pill active" } else { "pill" }, onclick: move |_| disco_filter.set(DiscoFilter::Popular), "Популярные релизы" }
                                        button { class: if cur_disco == DiscoFilter::Albums { "pill active" } else { "pill" }, onclick: move |_| disco_filter.set(DiscoFilter::Albums), "Альбомы" }
                                        button { class: if cur_disco == DiscoFilter::Singles { "pill active" } else { "pill" }, onclick: move |_| disco_filter.set(DiscoFilter::Singles), "Синглы и EP" }
                                    }
                                    div { class: "h-scroll",
                                        for (da, da_open, da_play) in filtered_disco.into_iter().map(|d| (d.clone(), d.clone(), d)) {
                                            div {
                                                key: "da-{da.album.id}",
                                                class: "card",
                                                onclick: move |_| state.open_album(da_open.album.clone(), da_open.release_year.clone(), da_open.record_type.clone(), false),
                                                div { class: "card-img-wrap",
                                                    img { src: "{da.album.cover_url}" }
                                                    div {
                                                        class: "card-play",
                                                        onclick: move |ev| {
                                                            ev.stop_propagation();
                                                            state.open_album(da_play.album.clone(), da_play.release_year.clone(), da_play.record_type.clone(), true);
                                                        },
                                                        PlayIcon { size: 20, color: "#000000" }
                                                    }
                                                }
                                                div { class: "card-name", "{da.album.name}" }
                                                div { class: "card-sub", "{da.release_year} • {da.record_type}" }
                                            }
                                        }
                                    }
                                }
                            }

                            // ПОКЛОННИКАМ ТАКЖЕ НРАВЯТСЯ
                            if !prof.related.is_empty() {
                                div { class: "center-pad",
                                    div { class: "section-head",
                                        div { class: "section-title", "Поклонникам также нравятся" }
                                    }
                                    div { class: "h-scroll",
                                        for (rel, rel_name) in prof.related.iter().map(|r| (r.clone(), r.name.clone())) {
                                            div {
                                                key: "rel-{rel.name}",
                                                class: "card artist-card",
                                                onclick: move |_| state.open_artist(rel_name.clone(), None),
                                                div { class: "card-img-wrap",
                                                    img { src: "{rel.image_url}" }
                                                    div { class: "card-play", PlayIcon { size: 20, color: "#000000" } }
                                                }
                                                div { class: "card-name", "{rel.name}" }
                                                div { class: "card-sub", "Исполнитель" }
                                            }
                                        }
                                    }
                                }
                            }

                            // ОБ ИСПОЛНИТЕЛЕ (БИОГРАФИЯ)
                            if !prof.bio.is_empty() {
                                div { class: "center-pad",
                                    div { class: "section-head",
                                        div { class: "section-title", "Об исполнителе" }
                                    }
                                    div { class: "artist-bio-card", "{prof.bio}" }
                                }
                            }
                        }
                    } else {
                        rsx! {}
                    }
                }
            }
        }
    }
}
