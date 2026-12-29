use crate::artist as artist_api;
use crate::spotify::Track;
use crate::ui::icons::*;
use crate::ui::{accent_color_for, thumb_cover_url, AppState, LoadState};
use dioxus::prelude::*;

#[derive(Clone, Copy, PartialEq)]
enum DiscoFilter {
    Popular,
    Albums,
    Singles,
    Unreleased,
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
    let is_shuffle = *state.shuffle_enabled.read();
    let cached_ids = state.cached_track_ids.read().clone();
    let downloading_ids = state.downloading_track_ids.read().clone();
    let expand_top = *show_all_top.read();
    let cur_disco = *disco_filter.read();
    let (retry_name, retry_id) = state.last_artist_req.read().clone();
    let unreleased_state = state.artist_unreleased.read().clone();
    let unreleased_for = state.artist_unreleased_for.read().clone();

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
                    div { class: "skel-page",
                        div { class: "skel-hero",
                            div { class: "skel skel-hero-art round" }
                            div { class: "skel-hero-lines",
                                div { class: "skel skel-line short" }
                                div { class: "skel skel-line title" }
                                div { class: "skel skel-line med" }
                            }
                        }
                        div { class: "skel-rows",
                            for idx_s in 0..6 {
                                div { key: "art-sk-{idx_s}", class: "skel-row",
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
                        let top_dl_menu = top_tracks_all.clone();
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
                        let pname_unrel = prof.name.clone();
                        let pname_unrel_retry = prof.name.clone();
                        let pname_unrel_q = prof.name.clone();
                        let pcov_unrel_q = prof.image_url.clone();
                        let mut official_titles: Vec<String> = prof
                            .top_tracks
                            .iter()
                            .map(|t| t.track.title.clone())
                            .collect();
                        let mut album_refs: Vec<(String, String, String)> = Vec::new();
                        for d in &prof.discography {
                            official_titles.push(d.album.name.clone());
                            album_refs.push((
                                d.album.id.clone(),
                                d.album.name.clone(),
                                d.album.cover_url.clone(),
                            ));
                        }
                        let official_titles_retry = official_titles.clone();
                        let album_refs_retry = album_refs.clone();
                        let unrel_artist_id = retry_id.clone();
                        let unrel_artist_id_retry = retry_id.clone();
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
                                DiscoFilter::Unreleased => false,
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
                                    "data-sp-play-track": "1",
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
                                    class: if is_shuffle { "icon-btn on" } else { "icon-btn" },
                                    title: "Перемешать треки артиста (честный Fisher-Yates)",
                                    "data-sp-play-track": "1",
                                    onclick: move |_| {
                                        if !top_shuf.is_empty() {
                                            let mut qt = state.queue_title;
                                            let mut qs = state.queue_subtitle;
                                            let mut qd = state.queue_description;
                                            let mut qc = state.queue_cover;
                                            let mut ql = state.queue_is_liked;
                                            let mut pid = state.active_playlist_id;
                                            qt.set(pname_shuf.clone());
                                            qs.set("МИКС ПО ИСПОЛНИТЕЛЮ".into());
                                            qd.set(String::new());
                                            qc.set(pcov_shuf.clone());
                                            ql.set(false);
                                            pid.set(String::new());
                                            state.shuffle_and_play_list(top_shuf.clone());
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
                                    title: "Ещё",
                                    onclick: move |_| {
                                        let cur = *show_artist_menu.read();
                                        show_artist_menu.set(!cur);
                                    },
                                    MoreDotsIcon { size: 22 }
                                }

                                if *show_artist_menu.read() {
                                    div {
                                        class: "menu-backdrop",
                                        onclick: move |_| show_artist_menu.set(false),
                                    }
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
                                        if !top_dl_menu.is_empty() {
                                            button {
                                                class: "menu-item",
                                                onclick: move |_| {
                                                    show_artist_menu.set(false);
                                                    state.download_tracks_batch(top_dl_menu.clone());
                                                },
                                                span { "Скачать популярные" }
                                                DownloadCircleIcon { size: 15, downloaded: false }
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
                            for (i, row_key, item) in {
                                let mut seen = std::collections::HashMap::new();
                                visible_top
                                    .into_iter()
                                    .map(|(i, item)| {
                                        let rk = crate::ui::unique_track_row_key(
                                            &mut seen,
                                            &item.track.id,
                                        );
                                        (i, rk, item)
                                    })
                                    .collect::<Vec<_>>()
                            } {
                                {
                                    let is_cur = cur_id.as_deref() == Some(item.track.id.as_str())
                                        || cur_title.as_deref() == Some(item.track.title.as_str());
                                    let liked = state.is_liked(&item.track.id);
                                    let cached = cached_ids.contains(&item.track.id);
                                    let downloading = downloading_ids.contains(&item.track.id);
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
                                    let all_top_row = top_tracks_all.clone();
                                    let pname_row = prof.name.clone();
                                    let pcov_row = prof.image_url.clone();
                                    let tr_id_play = item.track.id.clone();
                                    let tr_dl = item.track.clone();
                                    let tr_like = item.track.clone();
                                    let tr_menu = item.track.clone();
                                    let tr_ctx = item.track.clone();
                                    let tr_hover = item.track.clone();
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
                                            key: "{row_key}",
                                            class: if is_cur { "track-row compact playing" } else { "track-row compact" },
                                            "data-sp-play-track": "1",
                                            onmouseenter: move |_| state.schedule_hover_preresolve(tr_hover.clone()),
                                            onclick: move |_| {
                                                state.play_list_for_track(
                                                    all_top_row.clone(),
                                                    &tr_id_play,
                                                    pname_row.clone(),
                                                    "ПОПУЛЯРНЫЕ ТРЕКИ".into(),
                                                    pcov_row.clone(),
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
                                            div { class: "track-main",
                                                if !item.track.cover_url.is_empty() {
                                                    img { class: "cover", style: "width:40px;height:40px;", src: "{thumb_cover_url(&item.track.cover_url, true)}", loading: "lazy", decoding: "async" }
                                                } else {
                                                    div { class: "cover cover-fallback", style: "width:40px;height:40px;", MusicNoteIcon { size: 18 } }
                                                }
                                                div { class: "meta",
                                                    div { class: if is_cur { "title-row active" } else { "title-row" },
                                                        if is_cur {
                                                            span { class: "mob-inline-eq",
                                                                EqualizerIcon { playing: is_playing }
                                                            }
                                                        }
                                                        div { class: if is_cur { "title active" } else { "title" }, "{item.track.title}" }
                                                    }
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
                                                div { class: "dur", "{dur_label}" }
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
                            if prof.top_tracks.len() > 5 {
                                div { class: "center-pad", style: "margin-top:10px;",
                                    button {
                                        class: "show-all",
                                        onclick: move |_| {
                                            let cur = *show_all_top.read();
                                            show_all_top.set(!cur);
                                        },
                                        if expand_top { "Свернуть" } else { "Ещё" }
                                    }
                                }
                            }

                            // БЛОК «МУЗЫКА» (ДИСКОГРАФИЯ + ЛЕНИВАЯ ВКЛАДКА «АНРЕЛИЗЫ»)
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
                                    button {
                                        class: if cur_disco == DiscoFilter::Popular { "pill active" } else { "pill" },
                                        onclick: move |_| disco_filter.set(DiscoFilter::Popular),
                                        "Популярные релизы"
                                    }
                                    button {
                                        class: if cur_disco == DiscoFilter::Albums { "pill active" } else { "pill" },
                                        onclick: move |_| disco_filter.set(DiscoFilter::Albums),
                                        "Альбомы"
                                    }
                                    button {
                                        class: if cur_disco == DiscoFilter::Singles { "pill active" } else { "pill" },
                                        onclick: move |_| disco_filter.set(DiscoFilter::Singles),
                                        "Синглы и EP"
                                    }
                                    button {
                                        class: if cur_disco == DiscoFilter::Unreleased { "pill active" } else { "pill" },
                                        onclick: move |_| {
                                            disco_filter.set(DiscoFilter::Unreleased);
                                            state.load_artist_unreleased(
                                                unrel_artist_id.clone(),
                                                pname_unrel.clone(),
                                                official_titles.clone(),
                                                album_refs.clone(),
                                            );
                                        },
                                        "Анрелизы"
                                    }
                                }

                                if cur_disco == DiscoFilter::Unreleased {
                                    {
                                        let is_for_this = unreleased_for.eq_ignore_ascii_case(&prof.name);
                                        if !is_for_this || matches!(unreleased_state, LoadState::Idle | LoadState::Loading) {
                                            rsx! {
                                                div { style: "padding:18px 4px;color:var(--text-subdued);font-size:14px;",
                                                    "Ищу анрелизы «{prof.name}» на SoundCloud и YouTube..."
                                                }
                                            }
                                        } else if let LoadState::Ready(unrel_tracks) = unreleased_state {
                                            if unrel_tracks.is_empty() {
                                                rsx! {
                                                    div { style: "padding:16px 4px;color:var(--text-subdued);font-size:13px;display:flex;align-items:center;gap:12px;flex-wrap:wrap;",
                                                        span { "Анрелиз-треки для «{prof.name}» не найдены." }
                                                        button {
                                                            class: "pill",
                                                            onclick: move |_| {
                                                                let mut uf = state.artist_unreleased_for;
                                                                uf.set(String::new());
                                                                state.load_artist_unreleased(
                                                                    unrel_artist_id_retry.clone(),
                                                                    pname_unrel_retry.clone(),
                                                                    official_titles_retry.clone(),
                                                                    album_refs_retry.clone(),
                                                                );
                                                            },
                                                            "Обновить"
                                                        }
                                                    }
                                                }
                                            } else {
                                                let all_unrel = unrel_tracks.clone();
                                                rsx! {
                                                    div { style: "display:flex;flex-direction:column;gap:2px;margin:0 -24px;",
                                                        for (ui, row_key, utr) in {
                                                            let mut seen = std::collections::HashMap::new();
                                                            unrel_tracks
                                                                .into_iter()
                                                                .enumerate()
                                                                .map(|(ui, utr)| {
                                                                    let rk = crate::ui::unique_track_row_key(&mut seen, &utr.id);
                                                                    (ui, rk, utr)
                                                                })
                                                                .collect::<Vec<_>>()
                                                        } {
                                                            {
                                                                let is_cur = cur_id.as_deref() == Some(utr.id.as_str());
                                                                let liked = state.is_liked(&utr.id);
                                                                let cached = cached_ids.contains(&utr.id);
                                                                let downloading = downloading_ids.contains(&utr.id);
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
                                                                let is_sc = utr.id.starts_with("sc:");
                                                                let badge_lbl = if is_sc { "SC" } else { "YT" };
                                                                let badge_cls = if is_sc { "unrel-badge sc" } else { "unrel-badge yt" };
                                                                let all_u_click = all_unrel.clone();
                                                                let utr_id_play = utr.id.clone();
                                                                let q_name = format!("{} • Анрелизы", pname_unrel_q);
                                                                let q_cov = if !utr.cover_url.is_empty() {
                                                                    utr.cover_url.clone()
                                                                } else {
                                                                    pcov_unrel_q.clone()
                                                                };
                                                                let tr_dl = utr.clone();
                                                                let tr_like = utr.clone();
                                                                let tr_menu = utr.clone();
                                                                let tr_ctx = utr.clone();
                                                                let dur_label = if utr.duration_ms > 0 {
                                                                    utr.duration_str()
                                                                } else {
                                                                    "—".to_string()
                                                                };
                                                                rsx! {
                                                                    div {
                                                                        key: "{row_key}",
                                                                        class: if is_cur { "track-row compact playing" } else { "track-row compact" },
                                                                        "data-sp-play-track": "1",
                                                                        onclick: move |_| {
                                                                            state.play_list_for_track(
                                                                                all_u_click.clone(),
                                                                                &utr_id_play,
                                                                                q_name.clone(),
                                                                                "АНРЕЛИЗЫ • SOUNDCLOUD / YOUTUBE".into(),
                                                                                q_cov.clone(),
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
                                                                                if is_cur { EqualizerIcon { playing: is_playing } } else { "{ui + 1}" }
                                                                            }
                                                                            span { class: "row-play-hover", PlayIcon { size: 14, color: "#FFFFFF" } }
                                                                        }
                                                                        div { class: "track-main",
                                                                            if !utr.cover_url.is_empty() {
                                                                                img { class: "cover", style: "width:40px;height:40px;", src: "{thumb_cover_url(&utr.cover_url, true)}", loading: "lazy", decoding: "async" }
                                                                            } else {
                                                                                div {
                                                                                    class: "cover",
                                                                                    style: "width:40px;height:40px;display:flex;align-items:center;justify-content:center;background:#242424;color:var(--text-subdued);",
                                                                                    WaveIcon { size: 18 }
                                                                                }
                                                                            }
                                                                            div { class: "meta",
                                                                                div { class: if is_cur { "title active" } else { "title" }, "{utr.title}" }
                                                                                div { class: "sub",
                                                                                    span { class: "{badge_cls}", "{badge_lbl}" }
                                                                                    span { class: "unrel-badge", "Unreleased" }
                                                                                    span { "{utr.artist}" }
                                                                                }
                                                                            }
                                                                        }
                                                                        div { class: "track-plays", "" }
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
                                                                            div { class: "dur", "{dur_label}" }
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
                                        } else {
                                            rsx! {
                                                div { style: "padding:16px 4px;color:var(--text-subdued);font-size:13px;",
                                                    "Не удалось загрузить анрелизы."
                                                }
                                            }
                                        }
                                    }
                                } else if !filtered_disco.is_empty() {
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
                                                            img { src: "{thumb_cover_url(&da.album.cover_url, false)}", loading: "lazy", decoding: "async" }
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
                                } else {
                                    div { style: "padding:12px 4px;color:var(--text-subdued);font-size:13px;",
                                        "Релизы в этой категории не найдены."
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
                                                    img { src: "{thumb_cover_url(&rel.image_url, false)}", loading: "lazy", decoding: "async" }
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
