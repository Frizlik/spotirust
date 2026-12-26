use crate::artist as artist_api;
use crate::spotify::Track;
use crate::ui::icons::*;
use crate::ui::{accent_color_for, AppState, LoadState};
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
    let mut show_artist_menu = use_signal(|| false);

    let art_state = state.artist_state.read().clone();
    let cur_id = state.current_track.read().as_ref().map(|t| t.id.clone());
    let cur_title = state.current_track.read().as_ref().map(|t| t.title.clone());
    let is_playing = *state.is_playing.read();
    let expand_top = *show_all_top.read();
    let cur_disco = *disco_filter.read();
    let (retry_name, retry_id) = state.last_artist_req.read().clone();

    rsx! {
        div {
            id: "artist-scroll-host",
            class: "center-scroll",
            onscroll: move |_| {
                let _ = document::eval(
                    "const h=document.getElementById('artist-scroll-host');const b=document.getElementById('artist-sticky-bar');if(h&&b){b.classList.toggle('visible',h.scrollTop>220);}",
                );
            },
            match art_state {
                LoadState::Idle => rsx! {
                    div { class: "center-pad", style: "padding-top:46px;color:#b3b3b3;font-size:15px;",
                        "Выбери любого исполнителя, чтобы открыть его профиль."
                    }
                },
                LoadState::Loading => rsx! {
                    div { class: "center-pad", style: "padding-top:46px;color:#b3b3b3;font-size:15px;",
                        "Загружаю профиль исполнителя..."
                    }
                },
                LoadState::Error(err_msg) => rsx! {
                    div { class: "center-pad", style: "padding-top:36px;",
                        div { class: "artist-error-box",
                            div { style: "font-size:18px;font-weight:800;", "Не удалось открыть профиль исполнителя" }
                            div { style: "font-size:13px;color:#b3b3b3;line-height:1.5;", "{err_msg}" }
                            button {
                                class: "green-pill-btn",
                                style: "align-self:flex-start;",
                                onclick: move |_| state.open_artist(retry_name.clone(), retry_id.clone()),
                                "Повторить"
                            }
                        }
                    }
                },
                LoadState::Ready(prof) => {
                        let accent = accent_color_for(&prof.name);
                        let prof_name_follow = prof.name.clone();
                        let is_following = followed_artists.read().contains(&prof.name.to_lowercase());
                        let top_tracks_all: Vec<Track> = prof.top_tracks.iter().map(|t| t.track.clone()).collect();
                        let top_play = top_tracks_all.clone();
                        let top_sticky = top_tracks_all.clone();
                        let top_shuf = top_tracks_all.clone();
                        let top_this_is = top_tracks_all.clone();
                        let first_for_radio_menu = top_tracks_all.first().cloned();
                        let first_for_radio_card = top_tracks_all.first().cloned();

                        let pname_play = prof.name.clone();
                        let pcov_play = prof.image_url.clone();
                        let pname_sticky = prof.name.clone();
                        let pcov_sticky = prof.image_url.clone();
                        let pname_shuf = prof.name.clone();
                        let pcov_shuf = prof.image_url.clone();
                        let pname_this_is = prof.name.clone();
                        let pcov_this_is = prof.image_url.clone();
                        let pname_search = prof.name.clone();
                        let pname_disco_all = prof.name.clone();
                        let pname_radio_fb = prof.name.clone();
                        let initial = prof.name.chars().next().unwrap_or('A');
                        let latest_release = prof.discography.first().cloned();

                        let visible_count = if expand_top { prof.top_tracks.len() } else { prof.top_tracks.len().min(5) };
                        let visible_top: Vec<(usize, artist_api::ArtistTrack)> = prof
                            .top_tracks
                            .iter()
                            .take(visible_count)
                            .cloned()
                            .enumerate()
                            .collect();

                        let filtered_disco: Vec<(usize, artist_api::ArtistAlbum)> = prof
                            .discography
                            .iter()
                            .enumerate()
                            .filter(|(_, d)| match cur_disco {
                                DiscoFilter::Popular => true,
                                DiscoFilter::Albums => d.record_type == "Альбом" || d.record_type == "Сборник",
                                DiscoFilter::Singles => d.record_type == "Сингл" || d.record_type == "EP",
                            })
                            .map(|(i, d)| (i, d.clone()))
                            .collect();

                        rsx! {
                            // ЛИПКАЯ ШАПКА ПРИ СКРОЛЛЕ НИЖЕ HERO
                            div {
                                id: "artist-sticky-bar",
                                class: "artist-sticky-bar",
                                style: "background:{accent};",
                                button {
                                    class: "big-play-btn",
                                    style: "width:44px;height:44px;",
                                    onclick: move |_| {
                                        if !top_sticky.is_empty() {
                                            state.open_playlist_view(
                                                pname_sticky.clone(),
                                                "ПОПУЛЯРНЫЕ ТРЕКИ".into(),
                                                String::new(),
                                                pcov_sticky.clone(),
                                                false,
                                                String::new(),
                                                top_sticky.clone(),
                                                true,
                                            );
                                        }
                                    },
                                    PlayIcon { size: 20, color: "#000000" }
                                }
                                div { style: "font-size:22px;font-weight:900;letter-spacing:-0.4px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;",
                                    "{prof.name}"
                                }
                            }

                            // HERO-ШАПКА 1-В-1 SPOTIFY (слева круглое фото 220px, справа гигантское имя)
                            div {
                                class: "artist-hero-spotify",
                                style: "background: linear-gradient(180deg, {accent} 0%, rgba(18,18,18,0.72) 78%, #121212 100%);",
                                if !prof.image_url.is_empty() {
                                    img { class: "artist-hero-avatar", src: "{prof.image_url}" }
                                } else {
                                    div { class: "artist-hero-avatar artist-hero-avatar-fallback", "{initial}" }
                                }
                                div { class: "artist-hero-info",
                                    if prof.verified {
                                        div { class: "verified-row",
                                            VerifiedIcon { size: 22 }
                                            span { "Подтверждённый исполнитель" }
                                        }
                                    }
                                    div { class: "artist-hero-name-xl", "{prof.name}" }
                                    div { class: "artist-hero-stats",
                                        "{artist_api::format_count(prof.fans_count)} {prof.listeners_label}"
                                    }
                                }
                            }

                            // ПАНЕЛЬ ДЕЙСТВИЙ ПОД ШАПКОЙ
                            div { class: "action-bar", style: "position:relative;",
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

                                // Мини-превью последнего релиза
                                if let Some(latest) = latest_release {
                                    {
                                        let lat_title = latest.album.name.clone();
                                        let lat_cov = latest.album.cover_url.clone();
                                        let lat_alb = latest.album.clone();
                                        let lat_yr = latest.release_year.clone();
                                        let lat_rt = latest.record_type.clone();
                                        rsx! {
                                            div {
                                                class: "latest-release-thumb",
                                                title: "Последний релиз: {lat_title}",
                                                onclick: move |_| state.open_album(
                                                    lat_alb.clone(),
                                                    lat_yr.clone(),
                                                    lat_rt.clone(),
                                                    false,
                                                ),
                                                img { src: "{lat_cov}" }
                                            }
                                        }
                                    }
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

                                button {
                                    class: "icon-btn",
                                    title: "Еще",
                                    onclick: move |_| {
                                        let cur = *show_artist_menu.read();
                                        show_artist_menu.set(!cur);
                                    },
                                    MoreDotsIcon { size: 22 }
                                }

                                if *show_artist_menu.read() {
                                    div {
                                        class: "profile-menu",
                                        style: "top:68px;left:260px;right:auto;",
                                        if let Some(seed) = first_for_radio_menu {
                                            button {
                                                class: "menu-item",
                                                onclick: move |_| {
                                                    show_artist_menu.set(false);
                                                    state.start_radio_for_track(seed.clone());
                                                },
                                                span { "Радио исполнителя" }
                                                RadioIcon { size: 15 }
                                            }
                                        }
                                        button {
                                            class: "menu-item",
                                            onclick: move |_| {
                                                show_artist_menu.set(false);
                                                state.run_search(pname_search.clone());
                                            },
                                            span { "Найти все треки" }
                                            SearchIcon { size: 15 }
                                        }
                                    }
                                }
                            }

                            // БЛОК «ПОПУЛЯРНЫЕ ТРЕКИ» (ТОП-5 + КНОПКА «ЕЩЁ»)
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
                                    let plays_label = if item.play_count > 0 {
                                        artist_api::format_count(item.play_count)
                                    } else {
                                        String::new()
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
                                                img { class: "cover", style: "width:40px;height:40px;", src: "{item.track.cover_url}" }
                                                div { class: "meta",
                                                    div { class: if is_cur { "title active" } else { "title" }, "{item.track.title}" }
                                                    div { class: "sub",
                                                        if item.explicit {
                                                            span { class: "explicit-badge", "E" }
                                                        }
                                                        span { "{item.track.artist}" }
                                                    }
                                                }
                                            }
                                            div { class: "track-plays", "{plays_label}" }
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
                                div { class: "center-pad", style: "margin-top:10px;",
                                    button {
                                        class: "show-all",
                                        onclick: move |_| {
                                            let cur = *show_all_top.read();
                                            show_all_top.set(!cur);
                                        },
                                        if expand_top { "Свернуть" } else { "Еще" }
                                    }
                                }
                            }

                            // БЛОК «МУЗЫКА» (ДИСКОГРАФИЯ) + ФИЛЬТРЫ
                            if !prof.discography.is_empty() {
                                div { class: "center-pad",
                                    div { class: "section-head",
                                        div { class: "section-title", "Музыка" }
                                        button {
                                            class: "show-all",
                                            onclick: move |_| state.run_search(pname_disco_all.clone()),
                                            "Показать все"
                                        }
                                    }
                                    div { style: "display:flex;gap:8px;margin-bottom:14px;flex-wrap:wrap;",
                                        button { class: if cur_disco == DiscoFilter::Popular { "pill active" } else { "pill" }, onclick: move |_| disco_filter.set(DiscoFilter::Popular), "Популярные релизы" }
                                        button { class: if cur_disco == DiscoFilter::Albums { "pill active" } else { "pill" }, onclick: move |_| disco_filter.set(DiscoFilter::Albums), "Альбомы" }
                                        button { class: if cur_disco == DiscoFilter::Singles { "pill active" } else { "pill" }, onclick: move |_| disco_filter.set(DiscoFilter::Singles), "Синглы и EP" }
                                    }
                                    div { class: "h-scroll",
                                        for (orig_i, da) in filtered_disco {
                                            {
                                                let da_open = da.clone();
                                                let da_play = da.clone();
                                                let sub_line = if orig_i == 0 {
                                                    format!("Последний релиз • {}", da.record_type)
                                                } else if !da.release_year.is_empty() {
                                                    format!("{} • {}", da.release_year, da.record_type)
                                                } else {
                                                    da.record_type.clone()
                                                };
                                                rsx! {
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
                                                        div { class: "card-sub", "{sub_line}" }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }

                            // БЛОК «{ИМЯ АРТИСТА} И НЕ ТОЛЬКО.» (This Is ... + ...: радио)
                            div { class: "center-pad",
                                div { class: "section-head",
                                    div { class: "section-title", "{prof.name} и не только." }
                                }
                                div { class: "h-scroll",
                                    div {
                                        class: "card",
                                        onclick: move |_| {
                                            if !top_this_is.is_empty() {
                                                state.open_playlist_view(
                                                    format!("This Is {pname_this_is}"),
                                                    "ПЛЕЙЛИСТ • SPOTIFY".into(),
                                                    format!("Главные хиты {pname_this_is} в одном плейлисте."),
                                                    pcov_this_is.clone(),
                                                    false,
                                                    format!("thisis:{pname_this_is}"),
                                                    top_this_is.clone(),
                                                    true,
                                                );
                                            }
                                        },
                                        div { class: "card-img-wrap",
                                            div { class: "this-is-cover",
                                                if !prof.image_url.is_empty() {
                                                    img { src: "{prof.image_url}" }
                                                }
                                                div { class: "this-is-tag", "THIS IS" }
                                                div { class: "this-is-name", "{prof.name}" }
                                            }
                                            div { class: "card-play", PlayIcon { size: 20, color: "#000000" } }
                                        }
                                        div { class: "card-name", "This Is {prof.name}" }
                                        div { class: "card-sub", "Главные треки исполнителя" }
                                    }

                                    div {
                                        class: "card",
                                        onclick: move |_| {
                                            if let Some(ref seed) = first_for_radio_card {
                                                state.start_radio_for_track(seed.clone());
                                            } else {
                                                state.run_search(pname_radio_fb.clone());
                                            }
                                        },
                                        div { class: "card-img-wrap",
                                            div { class: "artist-radio-cover",
                                                if !prof.image_url.is_empty() {
                                                    img { src: "{prof.image_url}" }
                                                }
                                                div { class: "this-is-tag", "RADIO" }
                                                div { class: "this-is-name", "{prof.name}" }
                                            }
                                            div { class: "card-play", PlayIcon { size: 20, color: "#000000" } }
                                        }
                                        div { class: "card-name", "{prof.name}: радио" }
                                        div { class: "card-sub", "Волна по стилю {prof.name} и похожих артистов" }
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
                                        for (rel, rel_name, rel_id) in prof.related.iter().map(|r| (r.clone(), r.name.clone(), r.spotify_id.clone())) {
                                            div {
                                                key: "rel-{rel.name}",
                                                class: "card artist-card",
                                                onclick: move |_| state.open_artist(rel_name.clone(), rel_id.clone()),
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
                }
            }
        }
    }
}
