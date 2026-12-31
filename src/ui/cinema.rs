//! Нативная вкладка «Кино» (каталог Netflix через TMDB API без авторизации,
//! карточка фильма/сериала с сезонами и сериями, «Продолжить просмотр» и полноэкранный
//! нативный видеоплеер `<video playsinline controls>` с `hls.js` / нативным HLS на iOS).

use crate::cinema::{
    self,
    resolver::{self, CinemaResolveRequest, ResolvedCinemaStream},
    tmdb, CinemaCatalog, CinemaDetail, CinemaEpisode, CinemaItem, CinemaMediaType,
    CinemaWatchProgress,
};
use crate::ui::icons::*;
use crate::ui::{AppState, Page};
use dioxus::prelude::*;
use std::collections::HashSet;

#[derive(Clone, Debug, PartialEq)]
struct ActiveCinemaPlayback {
    item: CinemaItem,
    season: Option<u32>,
    episode: Option<u32>,
    episode_title: String,
    stream: ResolvedCinemaStream,
    active_translation_idx: usize,
    active_variant_idx: usize,
    active_source_idx: usize,
    active_subtitle_idx: Option<usize>,
    is_iframe_mode: bool,
    player_err: String,
    resume_sec: f64,
    reload_nonce: u32,
}

/// Переключает активный источник (или перезагружает текущий при `reload = true`).
fn apply_cinema_source(
    mut active_playback: Signal<Option<ActiveCinemaPlayback>>,
    mut hls_active_level: Signal<i32>,
    idx: usize,
    reload: bool,
) {
    let cur_opt = { active_playback.read().clone() };
    let Some(mut pb) = cur_opt else { return };
    let Some(src) = pb.stream.sources.get(idx).cloned() else { return };
    let was_iframe = pb.is_iframe_mode;
    let sub_js: i32 = pb.active_subtitle_idx.map(|i| i as i32).unwrap_or(-1);
    pb.active_source_idx = idx;
    pb.is_iframe_mode = src.is_iframe;
    pb.player_err = String::new();
    if reload {
        pb.reload_nonce = pb.reload_nonce.wrapping_add(1);
    }
    active_playback.set(Some(pb));
    hls_active_level.set(-1);
    if src.is_iframe {
        let _ = document::eval("window.__spCinemaPlayer?.detach()");
    } else {
        let u_js = serde_json::to_string(&src.url).unwrap_or_else(|_| "\"\"".into());
        let h_js = if src.is_hls { "true" } else { "false" };
        if was_iframe || reload {
            let _ = document::eval(&format!(
                "setTimeout(function(){{ window.__spCinemaPlayer?.attach('sp-cinema-video', {u_js}, {h_js}, 0, {sub_js}); }}, 60);"
            ));
        } else {
            let _ = document::eval(&format!(
                "window.__spCinemaPlayer?.switchSource({u_js}, {h_js}, {sub_js})"
            ));
        }
    }
}
fn format_cinema_time(secs: f64) -> String {
    let total = secs.max(0.0).floor() as u64;
    let h = total / 3600;
    let m = (total % 3600) / 60;
    let s = total % 60;
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

#[component]
pub fn CinemaView() -> Element {
    let state = use_context::<AppState>();

    let mut catalog = use_signal(|| Option::<CinemaCatalog>::None);
    let mut catalog_loading = use_signal(|| false);
    let mut catalog_err = use_signal(String::new);
    let mut last_loaded_key = use_signal(String::new);

    let mut search_input = use_signal(String::new);
    let mut search_results = use_signal(|| Option::<Vec<CinemaItem>>::None);
    let search_loading = use_signal(|| false);

    let mut progress_list = use_signal(cinema::load_watch_progress);

    let mut selected_detail = use_signal(|| Option::<CinemaDetail>::None);
    let detail_loading = use_signal(|| false);
    let mut selected_season = use_signal(|| 1u32);
    let mut season_episodes = use_signal(Vec::<CinemaEpisode>::new);
    let mut episodes_loading = use_signal(|| false);

    let mut custom_stream_open = use_signal(|| false);
    let mut custom_stream_url = use_signal(String::new);
    let mut custom_stream_referer = use_signal(String::new);
    let mut modal_provider_urls = use_signal(move || state.cinema_provider_url.read().clone());
    let mut modal_providers_list_url =
        use_signal(move || state.cinema_providers_url.read().clone());
    let mut remote_providers_preview = use_signal(resolver::cached_remote_providers);
    let mut failed_ep_stills = use_signal(HashSet::<String>::new);

    let mut active_playback = use_signal(|| Option::<ActiveCinemaPlayback>::None);
    let mut source_sheet_open = use_signal(|| false);
    let mut pruning_providers = use_signal(|| false);
    let mut resolving_stream = use_signal(|| false);
    let mut resolve_error = use_signal(String::new);
    let mut hls_levels_json = use_signal(String::new);
    let mut hls_active_level = use_signal(|| -1i32);
    let mut hls_active_info = use_signal(String::new);
    let mut hls_audio_json = use_signal(String::new);
    let mut hls_active_audio = use_signal(|| 0i32);

    let tmdb_key = state.tmdb_api_key.read().clone();
    let region = state.cinema_region.read().clone();
    let load_sig_key = format!("{}|{}", tmdb_key.trim(), region);

    // Синхронизируем глобальный флаг открытого видеоплеера (скрытие таббара на iOS + AVAudioSession для PiP)
    use_effect(move || {
        let open = active_playback.read().is_some();
        let mut sig = state.cinema_player_open;
        if *sig.peek() != open {
            sig.set(open);
        }
        crate::media_controls::set_cinema_active(open);
        if !open && *source_sheet_open.peek() {
            source_sheet_open.set(false);
        }
    });
    use_drop(move || {
        let mut sig = state.cinema_player_open;
        sig.set(false);
        crate::media_controls::set_cinema_active(false);
    });

    // Обновляем удалённый список провайдеров при открытии вкладки «Кино»
    use_effect(move || {
        let providers_url = state.cinema_providers_url.read().clone();
        spawn(async move {
            let _ = resolver::refresh_remote_providers(&providers_url).await;
            remote_providers_preview.set(resolver::cached_remote_providers());
        });
    });

    // Автозагрузка каталога при открытии вкладки или смене ключа/региона
    use_effect(use_reactive!(|load_sig_key, tmdb_key, region| {
        if *last_loaded_key.peek() == load_sig_key && catalog.peek().is_some() {
            return;
        }
        last_loaded_key.set(load_sig_key.clone());
        catalog_loading.set(true);
        catalog_err.set(String::new());
        let k = tmdb_key.clone();
        let r = region.clone();
        spawn(async move {
            match tmdb::fetch_netflix_catalog(&k, &r, false).await {
                Ok(cat) => {
                    catalog.set(Some(cat));
                    catalog_err.set(String::new());
                }
                Err(e) => {
                    catalog_err.set(e);
                }
            }
            catalog_loading.set(false);
        });
    }));

    let open_item_detail = move |item: CinemaItem| {
        let mut detail_loading = detail_loading;
        let mut resolve_error = resolve_error;
        let mut custom_stream_open = custom_stream_open;
        let mut selected_detail = selected_detail;
        let mut selected_season = selected_season;
        let mut season_episodes = season_episodes;
        let mut failed_ep_stills = failed_ep_stills;
        let k = state.tmdb_api_key.read().clone();
        detail_loading.set(true);
        resolve_error.set(String::new());
        custom_stream_open.set(false);
        failed_ep_stills.write().clear();
        selected_detail.set(Some(CinemaDetail {
            item: item.clone(),
            imdb_id: item.imdb_id.clone(),
            kp_id: None,
            runtime_min: 0,
            tagline: String::new(),
            seasons: Vec::new(),
            initial_episodes: Vec::new(),
        }));
        season_episodes.set(Vec::new());
        spawn(async move {
            if let Ok(det) = tmdb::fetch_detail(&k, &item).await {
                let first_s = det.seasons.first().map(|s| s.season_number).unwrap_or(1);
                selected_season.set(first_s);
                season_episodes.set(det.initial_episodes.clone());
                selected_detail.set(Some(det));
            }
            detail_loading.set(false);
        });
    };

    let launch_stream = move |detail: CinemaDetail,
                              season: Option<u32>,
                              episode: Option<u32>,
                              ep_title: String,
                              resume_override: Option<f64>| {
        let mut resolving_stream = resolving_stream;
        let mut resolve_error = resolve_error;
        let mut hls_levels_json = hls_levels_json;
        let mut hls_active_level = hls_active_level;
        let mut hls_active_info = hls_active_info;
        let mut hls_audio_json = hls_audio_json;
        let mut hls_active_audio = hls_active_audio;
        let mut active_playback = active_playback;
        // Интеграция с музыкальным плеером: ставим музыку на паузу (`userPaused = true`), не сбрасывая очередь!
        state.pause_audio();
        let mut playing_sig = state.is_playing;
        playing_sig.set(false);

        let prov = state.cinema_provider_url.read().clone();
        let prov_list = state.cinema_providers_url.read().clone();
        let ru_only = *state.cinema_ru_only.read();
        let saved_pos = resume_override.unwrap_or_else(|| {
            cinema::get_watch_progress_for(detail.item.media_type, detail.item.id)
                .filter(|p| p.season == season && p.episode == episode)
                .map(|p| p.position_sec)
                .unwrap_or(0.0)
        });

        let req = CinemaResolveRequest {
            tmdb_id: detail.item.id,
            imdb_id: detail.imdb_id.clone().or_else(|| detail.item.imdb_id.clone()),
            kp_id: detail.kp_id.clone(),
            title: detail.item.title.clone(),
            original_title: detail.item.original_title.clone(),
            year: detail.item.year.clone(),
            media_type: detail.item.media_type,
            season,
            episode,
        };

        resolving_stream.set(true);
        resolve_error.set(String::new());
        hls_levels_json.set(String::new());
        hls_active_level.set(-1);
        hls_active_info.set(String::new());
        hls_audio_json.set(String::new());
        hls_active_audio.set(0);

        let item_for_pb = detail.item.clone();
        spawn(async move {
            match resolver::resolve_cinema_stream_ex(req, &prov, &prov_list, ru_only).await {
                Ok(stream) => {
                    if let Some(ref warn) = stream.api_warning {
                        state.show_toast(warn.clone(), true);
                    }
                    let initial_is_iframe = stream.primary_is_iframe
                        || stream.sources.first().map(|s| s.is_iframe).unwrap_or(false);
                    let url_js = serde_json::to_string(&stream.primary_url)
                        .unwrap_or_else(|_| "\"\"".to_string());
                    let is_hls_js = if stream.is_hls { "true" } else { "false" };
                    let def_tr = stream.default_translation_idx;
                    let def_sub = stream.default_subtitle_idx;
                    let def_sub_js: i32 = def_sub.map(|i| i as i32).unwrap_or(-1);
                    let pb = ActiveCinemaPlayback {
                        item: item_for_pb,
                        season,
                        episode,
                        episode_title: ep_title,
                        stream,
                        active_translation_idx: def_tr,
                        active_variant_idx: 0,
                        active_source_idx: 0,
                        active_subtitle_idx: def_sub,
                        is_iframe_mode: initial_is_iframe,
                        player_err: String::new(),
                        resume_sec: saved_pos,
                        reload_nonce: 0,
                    };
                    let mut cpo = state.cinema_player_open;
                    cpo.set(true);
                    active_playback.set(Some(pb));
                    resolving_stream.set(false);
                    if initial_is_iframe {
                        let _ = document::eval("window.__spCinemaPlayer?.detach()");
                    } else {
                        let _ = document::eval(&format!(
                            "setTimeout(function(){{ window.__spCinemaPlayer?.attach('sp-cinema-video', {url_js}, {is_hls_js}, {saved_pos:.2}, {def_sub_js}); }}, 60);"
                        ));
                    }
                }
                Err(e) => {
                    resolving_stream.set(false);
                    resolve_error.set(e);
                }
            }
        });
    };

    let run_search = move || {
        let mut search_results = search_results;
        let mut search_loading = search_loading;
        let q = search_input.read().trim().to_string();
        if q.is_empty() {
            search_results.set(None);
            return;
        }
        let k = state.tmdb_api_key.read().clone();
        let r = state.cinema_region.read().clone();
        search_loading.set(true);
        spawn(async move {
            match tmdb::search_catalog(&k, &q, &r).await {
                Ok(list) => search_results.set(Some(list)),
                Err(_) => search_results.set(Some(Vec::new())),
            }
            search_loading.set(false);
        });
    };

    let cat_opt = catalog.read().clone();
    let is_cat_loading = *catalog_loading.read();
    let err_txt = catalog_err.read().clone();
    let search_res_opt = search_results.read().clone();
    let is_search_loading = *search_loading.read();
    let detail_opt = selected_detail.read().clone();
    let is_det_loading = *detail_loading.read();
    let pb_opt = active_playback.read().clone();
    let is_resolving = *resolving_stream.read();
    let res_err = resolve_error.read().clone();
    let progress_items = progress_list.read().clone();
    let cur_season = *selected_season.read();
    let cur_episodes = season_episodes.read().clone();
    let eps_loading = *episodes_loading.read();

    // Разбираем доступные HLS уровни качества и встроенные HLS аудиодорожки из JS-моста
    let hls_levels: Vec<(i32, String)> = {
        let raw = hls_levels_json.read().clone();
        if raw.trim().is_empty() {
            Vec::new()
        } else {
            serde_json::from_str::<Vec<(i32, String)>>(&raw).unwrap_or_default()
        }
    };
    let cur_hls_lvl = *hls_active_level.read();
    let cur_hls_info = hls_active_info.read().clone();
    let hls_audio_tracks: Vec<(i32, String, String)> = {
        let raw = hls_audio_json.read().clone();
        if raw.trim().is_empty() {
            Vec::new()
        } else {
            serde_json::from_str::<serde_json::Value>(&raw)
                .ok()
                .and_then(|v| {
                    v.get("tracks")?
                        .as_array()
                        .map(|arr| {
                            arr.iter()
                                .filter_map(|t| {
                                    let a = t.as_array()?;
                                    let idx = a.first()?.as_i64()? as i32;
                                    let lbl = a.get(1)?.as_str()?.to_string();
                                    let lang = a.get(2).and_then(|x| x.as_str()).unwrap_or("").to_string();
                                    Some((idx, lbl, lang))
                                })
                                .collect()
                        })
                })
                .unwrap_or_default()
        }
    };
    let cur_hls_audio = *hls_active_audio.read();

    rsx! {
        div { class: "center-scroll",
            // Скрытые мосты для сохранения прогресса просмотра и списка HLS-уровней из JS
            input {
                id: "sp-cinema-progress-input",
                style: "position:fixed;left:-9999px;top:-9999px;width:1px;height:1px;opacity:0;pointer-events:none;",
                oninput: move |ev| {
                    let raw = ev.value();
                    let mut parts = raw.split('|');
                    let pos = parts.next().and_then(|s| s.parse::<f64>().ok()).unwrap_or(0.0);
                    let dur = parts.next().and_then(|s| s.parse::<f64>().ok()).unwrap_or(0.0);
                    if let Some(pb) = active_playback.read().clone() {
                        if pos >= 3.0 {
                            cinema::save_watch_progress_entry(CinemaWatchProgress {
                                key: pb.item.progress_key(),
                                tmdb_id: pb.item.id,
                                media_type: pb.item.media_type,
                                title: pb.item.title.clone(),
                                original_title: pb.item.original_title.clone(),
                                poster_url: pb.item.poster_url.clone(),
                                backdrop_url: pb.item.backdrop_url.clone(),
                                year: pb.item.year.clone(),
                                catalog_source: pb.item.catalog_source.clone(),
                                season: pb.season,
                                episode: pb.episode,
                                position_sec: pos,
                                duration_sec: dur,
                                updated_at_unix: cinema::now_unix_secs(),
                            });
                            progress_list.set(cinema::load_watch_progress());
                        }
                    }
                }
            }
            input {
                id: "sp-cinema-hls-levels",
                style: "position:fixed;left:-9999px;top:-9999px;width:1px;height:1px;opacity:0;pointer-events:none;",
                oninput: move |ev| {
                    hls_levels_json.set(ev.value());
                }
            }
            input {
                id: "sp-cinema-hls-active-info",
                style: "position:fixed;left:-9999px;top:-9999px;width:1px;height:1px;opacity:0;pointer-events:none;",
                oninput: move |ev| {
                    hls_active_info.set(ev.value());
                }
            }
            input {
                id: "sp-cinema-hls-audio",
                style: "position:fixed;left:-9999px;top:-9999px;width:1px;height:1px;opacity:0;pointer-events:none;",
                oninput: move |ev| {
                    let val = ev.value();
                    if let Ok(parsed) = serde_json::from_str::<serde_json::Value>(&val) {
                        if let Some(a) = parsed.get("active").and_then(|x| x.as_i64()) {
                            hls_active_audio.set(a as i32);
                        }
                    }
                    hls_audio_json.set(val);
                }
            }
            // Мост автоматического фолбэка при ошибке/таймауте видеопотока (переход на следующий источник / iframe)
            input {
                id: "sp-cinema-stream-error",
                style: "position:fixed;left:-9999px;top:-9999px;width:1px;height:1px;opacity:0;pointer-events:none;",
                oninput: move |ev| {
                    let reason = ev.value().split('|').next().unwrap_or("err").to_string();
                    let cur_opt = { active_playback.read().clone() };
                    let Some(mut pb) = cur_opt else {
                        return;
                    };
                    let next_idx = pb.active_source_idx + 1;
                    if let Some(next_src) = pb.stream.sources.get(next_idx).cloned() {
                        eprintln!(
                            "[Cinema] provider=auto-failover from={} to={} iframe={} reason={reason}",
                            pb.active_source_idx, next_src.label, next_src.is_iframe
                        );
                        let was_iframe = pb.is_iframe_mode;
                        pb.active_source_idx = next_idx;
                        pb.is_iframe_mode = next_src.is_iframe;
                        pb.player_err = String::new();
                        let sub_js: i32 = pb.active_subtitle_idx.map(|i| i as i32).unwrap_or(-1);
                        active_playback.set(Some(pb));
                        if next_src.is_iframe {
                            let _ = document::eval("window.__spCinemaPlayer?.detach()");
                        } else {
                            let u_js = serde_json::to_string(&next_src.url).unwrap_or_else(|_| "\"\"".into());
                            let h_js = if next_src.is_hls { "true" } else { "false" };
                            if was_iframe {
                                let _ = document::eval(&format!(
                                    "setTimeout(function(){{ window.__spCinemaPlayer?.attach('sp-cinema-video', {u_js}, {h_js}, 0, {sub_js}); }}, 60);"
                                ));
                            } else {
                                let _ = document::eval(&format!(
                                    "window.__spCinemaPlayer?.switchSource({u_js}, {h_js}, {sub_js})"
                                ));
                            }
                        }
                    } else {
                        pb.player_err = format!("Поток не запустился ({reason}). Попробуй сменить источник или качество.");
                        active_playback.set(Some(pb));
                    }
                }
            }
            // Скрытый триггер закрытия плеера по клавише Esc на ПК
            if active_playback.read().is_some() {
                button {
                    id: "sp-cinema-close-trigger",
                    style: "position:fixed;left:-9999px;top:-9999px;width:1px;height:1px;opacity:0;pointer-events:none;",
                    onclick: move |_| {
                        source_sheet_open.set(false);
                        let _ = document::eval("window.__spCinemaPlayer?.detach()");
                        let mut cpo = state.cinema_player_open;
                        cpo.set(false);
                        active_playback.set(None);
                    },
                }
            }

            // ПОЛНОЭКРАННЫЙ НАТИВНЫЙ ВИДЕОПЛЕЕР (Windows + iOS + Android)
            if let Some(pb) = pb_opt {
                {
                    let next_ep_opt = if pb.item.media_type == CinemaMediaType::Tv {
                        if let (Some(s_num), Some(e_num)) = (pb.season, pb.episode) {
                            cur_episodes
                                .iter()
                                .find(|e| {
                                    e.season_number == s_num
                                        && e.episode_number > e_num
                                        && !e.is_unreleased()
                                })
                                .cloned()
                        } else {
                            None
                        }
                    } else {
                        None
                    };
                    let title_line = match (pb.season, pb.episode) {
                        (Some(s), Some(e)) => format!("{} • S{:02}E{:02}", pb.item.title, s, e),
                        _ => pb.item.title.clone(),
                    };
                    let det_for_next = detail_opt.clone();
                    let translations = pb.stream.translations.clone();
                    let active_tr_idx = pb
                        .active_translation_idx
                        .min(translations.len().saturating_sub(1));
                    let variants = translations
                        .get(active_tr_idx)
                        .map(|t| t.variants.clone())
                        .unwrap_or_default();
                    let subtitles = pb.stream.subtitles.clone();
                    let sources = pb.stream.sources.clone();
                    let active_src_idx = pb.active_source_idx.min(sources.len().saturating_sub(1));
                    let active_var = pb.active_variant_idx.min(variants.len().saturating_sub(1));
                    let active_sub = pb.active_subtitle_idx;
                    let is_iframe = pb.is_iframe_mode;
                    let active_iframe_url = sources
                        .get(active_src_idx)
                        .map(|s| s.url.clone())
                        .unwrap_or_else(|| pb.stream.primary_url.clone());
                    let p_err = pb.player_err.clone();
                    let reload_nonce = pb.reload_nonce;
                    let active_src_obj = sources.get(active_src_idx);
                    let source_lbl = active_src_obj
                        .map(|s| s.label.clone())
                        .unwrap_or_else(|| pb.stream.source_label.clone());
                    let active_is_ru = active_src_obj
                        .map(|s| s.is_russian)
                        .unwrap_or_else(|| source_lbl.starts_with("RU • "));
                    let source_clean_lbl = source_lbl
                        .strip_prefix("RU • ")
                        .or_else(|| source_lbl.strip_prefix("EN • "))
                        .unwrap_or(&source_lbl)
                        .to_string();
                    let alive_sources_cnt = sources.iter().filter(|s| !s.unavailable).count();
                    let sheet_is_open = *source_sheet_open.read();
                    let auto_lbl = if cur_hls_lvl == -1 && !cur_hls_info.is_empty() {
                        format!("Авто ({cur_hls_info})")
                    } else {
                        "Авто".to_string()
                    };

                    rsx! {
                        div {
                            class: if is_iframe {
                                "cinema-player-overlay hud-visible iframe-mode"
                            } else {
                                "cinema-player-overlay hud-visible"
                            },
                            onmousemove: move |_| {
                                let _ = document::eval("window.__spCinemaPlayer?.pokeHud()");
                            },
                            onclick: move |_| {
                                let _ = document::eval("window.__spCinemaPlayer?.pokeHud()");
                            },
                            // Строка 1 — единая шапка плеера (Windows + iOS, всегда видима, z-index: 100001)
                            div { class: "cinema-player-header cinema-player-topbar",
                                div { class: "cinema-header-left",
                                    button {
                                        class: "imm-pill-btn cinema-back-btn",
                                        title: "Назад (Esc)",
                                        onclick: move |_| {
                                            source_sheet_open.set(false);
                                            let _ = document::eval("window.__spCinemaPlayer?.detach()");
                                            let mut cpo = state.cinema_player_open;
                                            cpo.set(false);
                                            active_playback.set(None);
                                        },
                                        ChevronLeft { size: 15 }
                                        span { class: "cinema-back-txt", "Назад" }
                                    }
                                    div { class: "cinema-player-title-wrap",
                                        div { class: "cinema-player-title", "{title_line}" }
                                        div { class: "cinema-player-sub", "{source_lbl}" }
                                    }
                                }
                                div { class: "cinema-topbar-actions",
                                    button {
                                        class: if sheet_is_open {
                                            "imm-pill-btn cinema-source-chip active"
                                        } else {
                                            "imm-pill-btn cinema-source-chip"
                                        },
                                        title: "Выбрать провайдера / озвучку видеопотока",
                                        onclick: move |ev| {
                                            ev.stop_propagation();
                                            let next = !*source_sheet_open.read();
                                            source_sheet_open.set(next);
                                        },
                                        span {
                                            class: if active_is_ru {
                                                "cinema-lang-badge ru"
                                            } else {
                                                "cinema-lang-badge en"
                                            },
                                            if active_is_ru { "RU" } else { "EN" }
                                        }
                                        span { class: "cinema-source-chip-txt",
                                            if sources.len() > 1 {
                                                "{source_clean_lbl} ({active_src_idx + 1}/{sources.len()}) ▾"
                                            } else {
                                                "{source_clean_lbl} ▾"
                                            }
                                        }
                                    }
                                    if let (Some(next_ep), Some(det_n)) = (next_ep_opt, det_for_next) {
                                        button {
                                            class: "green-pill-btn cinema-next-ep-btn",
                                            title: "Следующая серия (E{next_ep.episode_number})",
                                            onclick: move |_| {
                                                source_sheet_open.set(false);
                                                let _ = document::eval("window.__spCinemaPlayer?.detach()");
                                                launch_stream(
                                                    det_n.clone(),
                                                    Some(next_ep.season_number),
                                                    Some(next_ep.episode_number),
                                                    next_ep.name.clone(),
                                                    Some(0.0),
                                                );
                                            },
                                            span { "E{next_ep.episode_number}" }
                                            NextIcon { size: 13 }
                                        }
                                    }
                                    button {
                                        class: "icon-btn cinema-pip-btn",
                                        title: "Картинка в картинке (PiP)",
                                        onclick: move |ev| {
                                            ev.stop_propagation();
                                            let mode_js = if is_iframe { "true" } else { "false" };
                                            let _ = document::eval(&format!(
                                                "window.__spCinemaPlayer?.requestPip({mode_js})"
                                            ));
                                        },
                                        PipIcon { size: 16 }
                                    }
                                    button {
                                        class: "icon-btn cinema-close-btn",
                                        title: "Закрыть плеер (Esc)",
                                        onclick: move |_| {
                                            source_sheet_open.set(false);
                                            let _ = document::eval("window.__spCinemaPlayer?.detach()");
                                            let mut cpo = state.cinema_player_open;
                                            cpo.set(false);
                                            active_playback.set(None);
                                        },
                                        CloseIcon { size: 19 }
                                    }
                                }
                            }

                            // Строка 2 — сцена видео (flex: 1 1 auto; min-height: 0; z-index: 1)
                            div { class: "cinema-player-stage cinema-video-stage",
                                if !p_err.is_empty() {
                                    div { class: "cinema-error-toast",
                                        onclick: move |ev| ev.stop_propagation(),
                                        span { "{p_err}" }
                                        button {
                                            class: "pill",
                                            style: "padding:5px 10px;font-size:12px;",
                                            onclick: move |ev| {
                                                ev.stop_propagation();
                                                apply_cinema_source(active_playback, hls_active_level, active_src_idx, true);
                                            },
                                            "Повторить"
                                        }
                                        if sources.len() > 1 {
                                            button {
                                                class: "green-pill-btn",
                                                style: "padding:5px 10px;font-size:12px;",
                                                onclick: move |ev| {
                                                    ev.stop_propagation();
                                                    source_sheet_open.set(true);
                                                },
                                                "Источники"
                                            }
                                        }
                                    }
                                }

                                if is_iframe {
                                    iframe {
                                        id: "sp-cinema-iframe",
                                        key: "ciframe-{active_src_idx}-{reload_nonce}",
                                        class: "cinema-iframe-el",
                                        style: "flex:1;width:100%;height:100%;min-height:0;border:none;",
                                        src: "{active_iframe_url}",
                                        referrerpolicy: "no-referrer",
                                        allow: "autoplay; fullscreen; picture-in-picture; encrypted-media",
                                        allowfullscreen: true,
                                        onerror: move |_| {
                                            let cur_opt = { active_playback.read().clone() };
                                            let Some(mut pb_err) = cur_opt else {
                                                return;
                                            };
                                            let next_idx = pb_err.active_source_idx + 1;
                                            if let Some(next_src) = pb_err.stream.sources.get(next_idx).cloned() {
                                                let was_iframe = pb_err.is_iframe_mode;
                                                pb_err.active_source_idx = next_idx;
                                                pb_err.is_iframe_mode = next_src.is_iframe;
                                                pb_err.player_err = String::new();
                                                active_playback.set(Some(pb_err));
                                                if !next_src.is_iframe {
                                                    let u_js = serde_json::to_string(&next_src.url).unwrap_or_else(|_| "\"\"".into());
                                                    let h_js = if next_src.is_hls { "true" } else { "false" };
                                                    if was_iframe {
                                                        let _ = document::eval(&format!(
                                                            "setTimeout(function(){{ window.__spCinemaPlayer?.attach('sp-cinema-video', {u_js}, {h_js}, 0, -1); }}, 60);"
                                                        ));
                                                    } else {
                                                        let _ = document::eval(&format!(
                                                            "window.__spCinemaPlayer?.switchSource({u_js}, {h_js}, -1)"
                                                        ));
                                                    }
                                                }
                                            } else {
                                                pb_err.player_err = "Источник iframe не загрузился. Попробуй переключить источник.".to_string();
                                                active_playback.set(Some(pb_err));
                                            }
                                        },
                                    }
                                } else {
                                    video {
                                        id: "sp-cinema-video",
                                        class: "cinema-video-el",
                                        controls: true,
                                        autoplay: true,
                                        playsinline: true,
                                        "webkit-playsinline": "true",
                                        "crossorigin": "anonymous",
                                        for (si, sub) in subtitles.iter().enumerate() {
                                            track {
                                                key: "csub-{si}",
                                                kind: "subtitles",
                                                label: "{sub.label}",
                                                srclang: "{sub.lang}",
                                                src: "{sub.url}",
                                                default: active_sub == Some(si),
                                            }
                                        }
                                    }
                                }
                            }

                            // Выпадающее меню выбора провайдера (ПК, z-index: 100002) / шторка снизу (iOS)
                            // с фиксированным перехватчиком кликов (z-index: 100001) поверх iframe
                            if sheet_is_open {
                                div {
                                    class: "cinema-source-sheet-backdrop",
                                    onclick: move |ev| {
                                        ev.stop_propagation();
                                        source_sheet_open.set(false);
                                    },
                                }
                                div {
                                    class: "cinema-source-sheet",
                                    onclick: move |ev| ev.stop_propagation(),
                                    div { class: "cinema-source-sheet-grabber" }
                                    div { class: "cinema-source-sheet-head",
                                        div {
                                            div { class: "cinema-source-sheet-title", "Источники видео" }
                                            div { class: "cinema-source-sheet-sub",
                                                if sources.is_empty() {
                                                    "Список источников пуст"
                                                } else {
                                                    "Доступно: {alive_sources_cnt} из {sources.len()}"
                                                }
                                            }
                                        }
                                        div { style: "display:flex;align-items:center;gap:6px;",
                                            button {
                                                class: "pill",
                                                style: "padding:5px 10px;font-size:12px;",
                                                onclick: move |_| {
                                                    source_sheet_open.set(false);
                                                    apply_cinema_source(active_playback, hls_active_level, active_src_idx, true);
                                                },
                                                "Повторить"
                                            }
                                            button {
                                                class: "icon-btn",
                                                style: "color:#fff;",
                                                onclick: move |_| source_sheet_open.set(false),
                                                CloseIcon { size: 17 }
                                            }
                                        }
                                    }
                                    div { class: "cinema-source-sheet-list",
                                        for (si, s) in sources.iter().enumerate() {
                                            {
                                                let is_cur = si == active_src_idx;
                                                let is_dead = s.unavailable;
                                                let dead_note = if s.status_note.is_empty() {
                                                    "недоступен".to_string()
                                                } else {
                                                    format!("недоступен ({})", s.status_note)
                                                };
                                                let item_cls = match (is_cur, is_dead) {
                                                    (true, true) => "cinema-source-item active unavailable",
                                                    (true, false) => "cinema-source-item active",
                                                    (false, true) => "cinema-source-item unavailable",
                                                    (false, false) => "cinema-source-item",
                                                };
                                                let clean_lbl = s
                                                    .label
                                                    .strip_prefix("RU • ")
                                                    .or_else(|| s.label.strip_prefix("EN • "))
                                                    .unwrap_or(&s.label)
                                                    .to_string();
                                                let lang_cls = if s.is_russian {
                                                    "cinema-lang-badge ru"
                                                } else {
                                                    "cinema-lang-badge en"
                                                };
                                                let lang_txt = if s.is_russian { "RU" } else { "EN" };
                                                rsx! {
                                                    button {
                                                        key: "csheet-{si}",
                                                        class: "{item_cls}",
                                                        title: "{s.url}",
                                                        onclick: move |_| {
                                                            apply_cinema_source(active_playback, hls_active_level, si, si == active_src_idx);
                                                            source_sheet_open.set(false);
                                                        },
                                                        div { class: "cinema-source-item-main",
                                                            div { class: "cinema-source-item-top",
                                                                span { class: "{lang_cls}", "{lang_txt}" }
                                                                span { class: "cinema-source-item-name", "{clean_lbl}" }
                                                            }
                                                            span { class: "cinema-source-item-host", "Источник {si + 1}" }
                                                        }
                                                        if is_dead {
                                                            span { class: "cinema-source-badge-dead", "{dead_note}" }
                                                        } else if is_cur {
                                                            span { class: "cinema-source-badge-active", "Активен" }
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }

                            // Панель управления качеством (скрыта в iframe-режиме), русской озвучкой и субтитрами (.vtt)
                            if !is_iframe {
                            div { class: "cinema-player-controls-bar",
                                // Качество видео:
                                // 1) для hls.js (.m3u8 на Desktop/Android) — живые hls.levels (`hls.currentLevel = index`, `-1` Авто)
                                // 2) для прямых потоков и iOS (нативный HLS / отдельные URL под каждое разрешение) — variants с сохранением video.currentTime
                                if !hls_levels.is_empty() {
                                    div { class: "cinema-ctrl-group",
                                        span { class: "cinema-ctrl-label", "Качество:" }
                                        button {
                                            class: if cur_hls_lvl == -1 { "pill active" } else { "pill" },
                                            onclick: move |_| {
                                                hls_active_level.set(-1);
                                                let _ = document::eval("window.__spCinemaPlayer?.setHlsLevel(-1)");
                                            },
                                            "{auto_lbl}"
                                        }
                                        for (lvl_idx, lvl_lbl) in hls_levels.clone() {
                                            button {
                                                key: "hlslvl-{lvl_idx}",
                                                class: if cur_hls_lvl == lvl_idx { "pill active" } else { "pill" },
                                                onclick: move |_| {
                                                    hls_active_level.set(lvl_idx);
                                                    let _ = document::eval(&format!(
                                                        "window.__spCinemaPlayer?.setHlsLevel({lvl_idx})"
                                                    ));
                                                },
                                                "{lvl_lbl}"
                                            }
                                        }
                                    }
                                } else if !variants.is_empty() {
                                    div { class: "cinema-ctrl-group",
                                        span { class: "cinema-ctrl-label", "Качество:" }
                                        for (vi, v) in variants.iter().enumerate() {
                                            {
                                                let v_url = v.url.clone();
                                                let v_hls = v.is_hls;
                                                let v_lbl = v.label.clone();
                                                rsx! {
                                                    button {
                                                        key: "cvar-{active_tr_idx}-{vi}",
                                                        class: if active_var == vi { "pill active" } else { "pill" },
                                                        onclick: move |_| {
                                                            let cur_opt = { active_playback.read().clone() };
                                                            let sub_js: i32 = cur_opt
                                                                .as_ref()
                                                                .and_then(|p| p.active_subtitle_idx)
                                                                .map(|i| i as i32)
                                                                .unwrap_or(-1);
                                                            if let Some(mut cur_pb) = cur_opt {
                                                                cur_pb.active_variant_idx = vi;
                                                                active_playback.set(Some(cur_pb));
                                                            }
                                                            hls_active_level.set(-1);
                                                            let u_js = serde_json::to_string(&v_url).unwrap_or_else(|_| "\"\"".into());
                                                            let h_js = if v_hls { "true" } else { "false" };
                                                            let _ = document::eval(&format!(
                                                                "window.__spCinemaPlayer?.switchSource({u_js}, {h_js}, {sub_js})"
                                                            ));
                                                        },
                                                        "{v_lbl}"
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }

                                // Озвучка (приоритет русскоязычных студий/дубляжа + переключение с сохранением video.currentTime)
                                if translations.len() > 1 || (translations.len() == 1 && hls_audio_tracks.is_empty()) {
                                    div { class: "cinema-ctrl-group",
                                        span { class: "cinema-ctrl-label", "Озвучка:" }
                                        for (ti, tr_item) in translations.iter().enumerate() {
                                            {
                                                let tr_lbl = tr_item.label.clone();
                                                let tr_is_ru = tr_item.is_russian;
                                                let tr_vars = tr_item.variants.clone();
                                                let subs_snap = subtitles.clone();
                                                rsx! {
                                                    button {
                                                        key: "ctrans-{ti}",
                                                        class: if active_tr_idx == ti { "pill active" } else { "pill" },
                                                        onclick: move |_| {
                                                            let cur_opt = { active_playback.read().clone() };
                                                            // Пытаемся сохранить выбранное ранее разрешение при смене озвучки
                                                            let prev_height = cur_opt
                                                                .as_ref()
                                                                .and_then(|p| {
                                                                    p.stream
                                                                        .translations
                                                                        .get(p.active_translation_idx)
                                                                        .and_then(|t| t.variants.get(p.active_variant_idx))
                                                                })
                                                                .map(|v| v.height)
                                                                .unwrap_or(0);
                                                            let new_v_idx = if prev_height > 0 {
                                                                tr_vars
                                                                    .iter()
                                                                    .position(|v| v.height == prev_height)
                                                                    .unwrap_or(0)
                                                            } else {
                                                                0
                                                            };
                                                            let Some(target_v) = tr_vars.get(new_v_idx) else {
                                                                return;
                                                            };
                                                            // Если пользователь переключился на оригинал, автоматически включаем русские субтитры (если есть)
                                                            let next_sub = if !tr_is_ru {
                                                                subs_snap.iter().position(|s| s.is_russian)
                                                            } else {
                                                                cur_opt.as_ref().and_then(|p| p.active_subtitle_idx)
                                                            };
                                                            if let Some(mut cur_pb) = cur_opt {
                                                                cur_pb.active_translation_idx = ti;
                                                                cur_pb.active_variant_idx = new_v_idx;
                                                                cur_pb.active_subtitle_idx = next_sub;
                                                                active_playback.set(Some(cur_pb));
                                                            }
                                                            hls_active_level.set(-1);
                                                            let sub_js: i32 = next_sub.map(|i| i as i32).unwrap_or(-1);
                                                            let u_js = serde_json::to_string(&target_v.url).unwrap_or_else(|_| "\"\"".into());
                                                            let h_js = if target_v.is_hls { "true" } else { "false" };
                                                            let _ = document::eval(&format!(
                                                                "window.__spCinemaPlayer?.switchSource({u_js}, {h_js}, {sub_js})"
                                                            ));
                                                        },
                                                        "{tr_lbl}"
                                                    }
                                                }
                                            }
                                        }
                                    }
                                } else if !hls_audio_tracks.is_empty() {
                                    div { class: "cinema-ctrl-group",
                                        span { class: "cinema-ctrl-label", "Озвучка (HLS):" }
                                        for (a_idx, a_lbl, _a_lang) in hls_audio_tracks.clone() {
                                            button {
                                                key: "chlsaud-{a_idx}",
                                                class: if cur_hls_audio == a_idx { "pill active" } else { "pill" },
                                                onclick: move |_| {
                                                    hls_active_audio.set(a_idx);
                                                    let _ = document::eval(&format!(
                                                        "window.__spCinemaPlayer?.setAudioTrack({a_idx})"
                                                    ));
                                                },
                                                "{a_lbl}"
                                            }
                                        }
                                    }
                                }

                                // Субтитры (.vtt)
                                if !subtitles.is_empty() {
                                    div { class: "cinema-ctrl-group",
                                        span { class: "cinema-ctrl-label", "Субтитры:" }
                                        button {
                                            class: if active_sub.is_none() { "pill active" } else { "pill" },
                                            onclick: move |_| {
                                                let cur_opt = { active_playback.read().clone() };
                                                if let Some(mut cur_pb) = cur_opt {
                                                    cur_pb.active_subtitle_idx = None;
                                                    active_playback.set(Some(cur_pb));
                                                }
                                                let _ = document::eval("window.__spCinemaPlayer?.setSubtitleTrack(-1)");
                                            },
                                            "Выкл"
                                        }
                                        for (si, sub) in subtitles.iter().enumerate() {
                                            {
                                                let s_lbl = sub.label.clone();
                                                rsx! {
                                                    button {
                                                        key: "csubbtn-{si}",
                                                        class: if active_sub == Some(si) { "pill active" } else { "pill" },
                                                        onclick: move |_| {
                                                            let cur_opt = { active_playback.read().clone() };
                                                            if let Some(mut cur_pb) = cur_opt {
                                                                cur_pb.active_subtitle_idx = Some(si);
                                                                active_playback.set(Some(cur_pb));
                                                            }
                                                            let _ = document::eval(&format!(
                                                                "window.__spCinemaPlayer?.setSubtitleTrack({si})"
                                                            ));
                                                        },
                                                        "{s_lbl}"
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
                }
            }

            // КАРТОЧКА ФИЛЬМА / СЕРИАЛА (подробности, сезоны, серии, запуск)
            if let Some(det) = detail_opt {
                {
                    let bg_url = if !det.item.backdrop_url.is_empty() {
                        det.item.backdrop_url.clone()
                    } else {
                        det.item.poster_url.clone()
                    };
                    let saved_prog = cinema::get_watch_progress_for(det.item.media_type, det.item.id);
                    let det_play = det.clone();
                    let det_direct = det.clone();
                    let has_seasons = !det.seasons.is_empty();
                    let first_released_ep = cur_episodes
                        .iter()
                        .find(|e| !e.is_unreleased())
                        .or_else(|| cur_episodes.first());
                    let first_ep_num = first_released_ep.map(|e| e.episode_number).unwrap_or(1);
                    let first_ep_name = first_released_ep
                        .map(|e| e.name.clone())
                        .unwrap_or_default();
                    let watch_btn_label = if let Some(ref sp) = saved_prog {
                        if let (Some(s), Some(e)) = (sp.season, sp.episode) {
                            format!("Продолжить S{s}E{e} ({})", format_cinema_time(sp.position_sec))
                        } else {
                            format!("Продолжить ({})", format_cinema_time(sp.position_sec))
                        }
                    } else {
                        "Смотреть".to_string()
                    };

                    rsx! {
                        div { class: "cinema-detail-wrap mob-safe-top",
                            div {
                                class: "cinema-detail-hero",
                                style: if !bg_url.is_empty() {
                                    format!("background-image: linear-gradient(180deg, rgba(16,16,20,0.45) 0%, rgba(16,16,20,0.92) 78%, var(--bg-base) 100%), url('{bg_url}');")
                                } else {
                                    "background: linear-gradient(135deg, #2a0d12 0%, #121212 100%);".to_string()
                                },
                                div { style: "display:flex;align-items:center;justify-content:space-between;gap:10px;margin-bottom:18px;",
                                    button {
                                        class: "imm-pill-btn",
                                        onclick: move |_| {
                                            selected_detail.set(None);
                                            resolve_error.set(String::new());
                                        },
                                        ChevronLeft { size: 15 }
                                        span { "К каталогу «Кино»" }
                                    }
                                    if is_det_loading {
                                        span { style: "font-size:12px;color:#b3b3b3;", "Загрузка данных..." }
                                    }
                                }

                                div { class: "cinema-detail-main",
                                    if !det.item.poster_url.is_empty() {
                                        img { class: "cinema-detail-poster", src: "{det.item.poster_url}" }
                                    }
                                    div { class: "cinema-detail-info",
                                        div { class: "cinema-badges-row",
                                            span { class: "cinema-badge netflix", "NETFLIX" }
                                            span { class: "cinema-badge", "{det.item.media_type.label_ru()}" }
                                            if !det.item.year.is_empty() {
                                                span { class: "cinema-badge", "{det.item.year}" }
                                            }
                                            if det.item.rating > 0.1 {
                                                span { class: "cinema-badge rating", "★ {det.item.rating:.1}" }
                                            }
                                            if det.runtime_min > 0 {
                                                span { class: "cinema-badge", "{det.runtime_min} мин" }
                                            }
                                        }
                                        div { class: "cinema-detail-title", "{det.item.title}" }
                                        if !det.item.original_title.is_empty() && det.item.original_title != det.item.title {
                                            div { class: "cinema-detail-orig", "{det.item.original_title}" }
                                        }
                                        if !det.tagline.is_empty() {
                                            div { style: "font-size:13px;font-style:italic;color:rgba(255,255,255,0.72);", "«{det.tagline}»" }
                                        }
                                        if !det.item.genres.is_empty() {
                                            div { class: "cinema-genres",
                                                for g in det.item.genres.iter() {
                                                    span { key: "cg-{g}", class: "cinema-genre-chip", "{g}" }
                                                }
                                            }
                                        }
                                        if !det.item.overview.is_empty() {
                                            p { class: "cinema-overview", "{det.item.overview}" }
                                        }

                                        div { class: "cinema-actions-row",
                                            button {
                                                class: "cinema-watch-btn",
                                                disabled: is_resolving,
                                                onclick: move |_| {
                                                    let (s_opt, e_opt, ep_t, res_s) = if let Some(ref sp) = saved_prog {
                                                        (sp.season, sp.episode, String::new(), Some(sp.position_sec))
                                                    } else if det_play.item.media_type == CinemaMediaType::Tv {
                                                        (Some(cur_season), Some(first_ep_num), first_ep_name.clone(), None)
                                                    } else {
                                                        (None, None, String::new(), None)
                                                    };
                                                    launch_stream(det_play.clone(), s_opt, e_opt, ep_t, res_s);
                                                },
                                                PlayIcon { size: 18, color: "#ffffff" }
                                                span {
                                                    if is_resolving {
                                                        "Поиск видеопотока..."
                                                    } else {
                                                        "{watch_btn_label}"
                                                    }
                                                }
                                            }
                                            button {
                                                class: "pill",
                                                style: "padding:10px 16px;display:inline-flex;align-items:center;gap:6px;",
                                                onclick: move |_| {
                                                    modal_provider_urls.set(state.cinema_provider_url.read().clone());
                                                    modal_providers_list_url.set(state.cinema_providers_url.read().clone());
                                                    remote_providers_preview.set(resolver::cached_remote_providers());
                                                    custom_stream_open.set(true);
                                                },
                                                SettingsIcon { size: 15 }
                                                span { "Провайдер / Настройки" }
                                            }
                                        }

                                        if *custom_stream_open.read() {
                                            div {
                                                class: "modal-bg",
                                                onclick: move |_| custom_stream_open.set(false),
                                                div {
                                                    class: "modal",
                                                    onclick: move |ev| ev.stop_propagation(),
                                                    div { style: "display:flex;align-items:center;justify-content:space-between;gap:10px;",
                                                        h3 { style: "margin:0;", "Провайдер / Настройки потока" }
                                                        button {
                                                            class: "icon-btn",
                                                            onclick: move |_| custom_stream_open.set(false),
                                                            CloseIcon { size: 18 }
                                                        }
                                                    }
                                                    div { style: "font-size:12.5px;color:var(--text-subdued);line-height:1.45;",
                                                        "Укажи один или несколько URL провайдеров (JSON API или iframe-шаблон с {{imdb_id}}, {{tmdb_id}}, {{kp_id}}, {{season}}, {{episode}}) через «;» или перенос строки — они опрашиваются параллельно без YouTube и трейлеров."
                                                    }
                                                    textarea {
                                                        class: "modal-input",
                                                        rows: "2",
                                                        placeholder: "https://provider.example/resolve ; https://embed.example/{{imdb_id}}?s={{season}}&e={{episode}}",
                                                        value: "{modal_provider_urls}",
                                                        oninput: move |e| modal_provider_urls.set(e.value()),
                                                    }
                                                    input {
                                                        class: "modal-input",
                                                        placeholder: "URL списка провайдеров (опционально — текстовый файл, по URL на строку)",
                                                        value: "{modal_providers_list_url}",
                                                        oninput: move |e| modal_providers_list_url.set(e.value()),
                                                    }
                                                    {
                                                        let rem_list = remote_providers_preview.read().clone();
                                                        let api_cnt = rem_list.iter().filter(|l| {
                                                            let low = l.trim().to_ascii_lowercase();
                                                            low.starts_with("api:") || low.starts_with("json:")
                                                        }).count();
                                                        let preview_txt = rem_list.join("\n");
                                                        rsx! {
                                                            div { style: "font-size:11.5px;color:var(--text-subdued);background:rgba(255,255,255,0.04);border:1px solid rgba(255,255,255,0.08);border-radius:8px;padding:8px 10px;",
                                                                div { style: "font-weight:700;color:#d6d6de;margin-bottom:4px;",
                                                                    "Загруженный список: {rem_list.len()} шт. (RU api: {api_cnt})"
                                                                }
                                                                if !rem_list.is_empty() {
                                                                    pre { style: "margin:0;white-space:pre-wrap;word-break:break-all;font-family:monospace;font-size:11px;max-height:84px;overflow-y:auto;color:#a8b3c2;",
                                                                        "{preview_txt}"
                                                                    }
                                                                }
                                                            }
                                                        }
                                                    }
                                                    div { style: "display:flex;align-items:center;justify-content:space-between;gap:10px;padding:6px 2px;",
                                                        div {
                                                            div { style: "font-size:13px;font-weight:700;color:#fff;", "Только русская озвучка" }
                                                            div { style: "font-size:11.5px;color:var(--text-subdued);", "Скрывает зарубежные (EN) фолбэк-балансеры" }
                                                        }
                                                        button {
                                                            class: if *state.cinema_ru_only.read() { "pill active" } else { "pill" },
                                                            onclick: move |_| {
                                                                let next = !*state.cinema_ru_only.read();
                                                                state.set_cinema_ru_only(next);
                                                            },
                                                            if *state.cinema_ru_only.read() { "Вкл" } else { "Выкл" }
                                                        }
                                                    }
                                                    div { style: "display:flex;gap:8px;justify-content:flex-end;flex-wrap:wrap;",
                                                        button {
                                                            class: "pill",
                                                            style: "padding:9px 14px;display:inline-flex;align-items:center;gap:6px;",
                                                            disabled: *pruning_providers.read(),
                                                            onclick: move |_| {
                                                                let cur_custom = modal_provider_urls.read().clone();
                                                                let cur_list = modal_providers_list_url.read().clone();
                                                                pruning_providers.set(true);
                                                                state.show_toast("Проверяю источники (3.5с таймаут)...", false);
                                                                spawn(async move {
                                                                    match resolver::prune_dead_providers(&cur_custom, &cur_list).await {
                                                                        Ok(rep) => {
                                                                            if rep.alive_count == 0 {
                                                                                state.show_toast("Ни один источник не ответил — список сохранён без изменений", true);
                                                                            } else {
                                                                                if rep.used_custom_list {
                                                                                    let cleaned = rep.kept_lines.join("\n");
                                                                                    modal_provider_urls.set(cleaned.clone());
                                                                                    state.set_cinema_config(
                                                                                        state.tmdb_api_key.read().clone(),
                                                                                        cleaned,
                                                                                        state.cinema_region.read().clone(),
                                                                                    );
                                                                                }
                                                                                state.show_toast(
                                                                                    format!("Рабочих: {}, удалено мёртвых: {}", rep.alive_count, rep.removed_count),
                                                                                    false,
                                                                                );
                                                                                remote_providers_preview.set(resolver::cached_remote_providers());
                                                                            }
                                                                        }
                                                                        Err(e) => state.show_toast(e, true),
                                                                    }
                                                                    pruning_providers.set(false);
                                                                });
                                                            },
                                                            span {
                                                                if *pruning_providers.read() {
                                                                    "Проверка..."
                                                                } else {
                                                                    "Проверить и убрать мёртвые"
                                                                }
                                                            }
                                                        }
                                                        button {
                                                            class: "pill",
                                                            style: "padding:9px 14px;display:inline-flex;align-items:center;gap:6px;",
                                                            onclick: move |_| {
                                                                let u = modal_providers_list_url.read().clone();
                                                                spawn(async move {
                                                                    match resolver::refresh_remote_providers(&u).await {
                                                                        Ok(n) => {
                                                                            let rem = resolver::cached_remote_providers();
                                                                            let api_n = rem.iter().filter(|l| {
                                                                                let low = l.trim().to_ascii_lowercase();
                                                                                low.starts_with("api:") || low.starts_with("json:")
                                                                            }).count();
                                                                            remote_providers_preview.set(rem);
                                                                            state.show_toast(format!("Список обновлён: {n} шт. (api: {api_n})"), false);
                                                                        }
                                                                        Err(e) => state.show_toast(e, true),
                                                                    }
                                                                });
                                                            },
                                                            UpdateArrowIcon { size: 14 }
                                                            span { "Обновить сейчас" }
                                                        }
                                                        button {
                                                            class: "green-pill-btn",
                                                            onclick: move |_| {
                                                                let provs = modal_provider_urls.read().clone();
                                                                let list_u = modal_providers_list_url.read().clone();
                                                                state.set_cinema_config(
                                                                    state.tmdb_api_key.read().clone(),
                                                                    provs,
                                                                    state.cinema_region.read().clone(),
                                                                );
                                                                state.set_cinema_providers_url(list_u);
                                                                resolve_error.set(String::new());
                                                                custom_stream_open.set(false);
                                                                state.show_toast("Провайдеры «Кино» сохранены", false);
                                                            },
                                                            "Сохранить провайдеры"
                                                        }
                                                    }
                                                    div { style: "height:1px;background:rgba(255,255,255,0.08);margin:4px 0;" }
                                                    div { style: "font-size:12px;font-weight:700;color:var(--text-subdued);",
                                                        "Или запустить прямую ссылку .m3u8 / .mp4 через локальный прокси 127.0.0.1:"
                                                    }
                                                    input {
                                                        class: "modal-input",
                                                        placeholder: "https://.../playlist.m3u8 или video.mp4",
                                                        value: "{custom_stream_url}",
                                                        oninput: move |e| custom_stream_url.set(e.value()),
                                                    }
                                                    input {
                                                        class: "modal-input",
                                                        placeholder: "Referer (опционально, например https://example.com/)",
                                                        value: "{custom_stream_referer}",
                                                        oninput: move |e| custom_stream_referer.set(e.value()),
                                                    }
                                                    div { style: "display:flex;gap:8px;flex-wrap:wrap;justify-content:flex-end;margin-top:4px;",
                                                        button {
                                                            class: "pill",
                                                            style: "padding:9px 14px;display:inline-flex;align-items:center;gap:6px;",
                                                            onclick: move |_| {
                                                                custom_stream_open.set(false);
                                                                state.navigate(Page::Settings);
                                                            },
                                                            SettingsIcon { size: 14 }
                                                            span { "Все настройки «Кино»" }
                                                        }
                                                        button {
                                                            class: "green-pill-btn",
                                                            onclick: move |_| {
                                                                let raw_u = custom_stream_url.read().clone();
                                                                let raw_r = custom_stream_referer.read().trim().to_string();
                                                                let ref_opt = if raw_r.is_empty() { None } else { Some(raw_r) };
                                                                let item_d = det_direct.item.clone();
                                                                state.pause_audio();
                                                                let mut p_sig = state.is_playing;
                                                                p_sig.set(false);
                                                                custom_stream_open.set(false);
                                                                resolving_stream.set(true);
                                                                resolve_error.set(String::new());
                                                                spawn(async move {
                                                                    match resolver::proxy_direct_cinema_url(&raw_u, ref_opt).await {
                                                                        Ok(stream) => {
                                                                            let u_js = serde_json::to_string(&stream.primary_url).unwrap_or_else(|_| "\"\"".into());
                                                                            let h_js = if stream.is_hls { "true" } else { "false" };
                                                                            let def_tr = stream.default_translation_idx;
                                                                            let def_sub = stream.default_subtitle_idx;
                                                                            let def_sub_js: i32 = def_sub.map(|i| i as i32).unwrap_or(-1);
                                                                            let mut cpo = state.cinema_player_open;
                                                                            cpo.set(true);
                                                                            active_playback.set(Some(ActiveCinemaPlayback {
                                                                                item: item_d,
                                                                                season: None,
                                                                                episode: None,
                                                                                episode_title: String::new(),
                                                                                stream,
                                                                                active_translation_idx: def_tr,
                                                                                active_variant_idx: 0,
                                                                                active_source_idx: 0,
                                                                                active_subtitle_idx: def_sub,
                                                                                is_iframe_mode: false,
                                                                                player_err: String::new(),
                                                                                resume_sec: 0.0,
                                                                                reload_nonce: 0,
                                                                            }));
                                                                            resolving_stream.set(false);
                                                                            let _ = document::eval(&format!(
                                                                                "setTimeout(function(){{ window.__spCinemaPlayer?.attach('sp-cinema-video', {u_js}, {h_js}, 0, {def_sub_js}); }}, 60);"
                                                                            ));
                                                                        }
                                                                        Err(e) => {
                                                                            resolving_stream.set(false);
                                                                            resolve_error.set(e);
                                                                        }
                                                                    }
                                                                });
                                                            },
                                                            "Запустить через прокси"
                                                        }
                                                    }
                                                }
                                            }
                                        }

                                        if !res_err.is_empty() {
                                            div {
                                                style: "margin-top:8px;display:flex;align-items:center;justify-content:space-between;gap:10px;flex-wrap:wrap;font-size:12.5px;color:var(--text-negative);background:rgba(243,114,127,0.12);border:1px solid rgba(243,114,127,0.3);padding:10px 12px;border-radius:10px;",
                                                span { "{res_err}" }
                                                button {
                                                    class: "pill",
                                                    style: "padding:6px 12px;font-size:12px;",
                                                    onclick: move |_| {
                                                        modal_provider_urls.set(state.cinema_provider_url.read().clone());
                                                        modal_providers_list_url.set(state.cinema_providers_url.read().clone());
                                                        custom_stream_open.set(true);
                                                    },
                                                    "Сменить источник"
                                                }
                                            }
                                        }
                                    }
                                }
                            }

                            // СЕЗОНЫ И СЕРИИ (для сериалов)
                            if has_seasons {
                                div { class: "cinema-seasons-section",
                                    div { class: "cinema-seasons-tabs",
                                        for s in det.seasons.iter() {
                                            {
                                                let snum = s.season_number;
                                                let sname = s.name.clone();
                                                let tid_s = det.item.id;
                                                let imdb_s = det.imdb_id.clone().or_else(|| det.item.imdb_id.clone());
                                                let src_s = det.item.catalog_source.clone();
                                                rsx! {
                                                    button {
                                                        key: "cseason-{snum}",
                                                        class: if cur_season == snum { "pill active" } else { "pill" },
                                                        onclick: move |_| {
                                                            selected_season.set(snum);
                                                            episodes_loading.set(true);
                                                            let k = state.tmdb_api_key.read().clone();
                                                            let src = src_s.clone();
                                                            let im = imdb_s.clone();
                                                            spawn(async move {
                                                                let eps = tmdb::fetch_season_episodes(&k, tid_s, im.as_deref(), snum, &src)
                                                                    .await
                                                                    .unwrap_or_default();
                                                                season_episodes.set(eps);
                                                                episodes_loading.set(false);
                                                            });
                                                        },
                                                        "{sname}"
                                                    }
                                                }
                                            }
                                        }
                                    }

                                    if eps_loading {
                                        div { style: "padding:16px 0;font-size:13px;color:var(--text-subdued);", "Загружаю список серий..." }
                                    } else if cur_episodes.is_empty() {
                                        div { style: "padding:16px 0;font-size:13px;color:var(--text-subdued);", "Серии для этого сезона пока недоступны." }
                                    } else {
                                        div { class: "cinema-episodes-list",
                                            for ep in cur_episodes.iter() {
                                                {
                                                    let ep_num = ep.episode_number;
                                                    let ep_s = ep.season_number;
                                                    let ep_name = ep.name.clone();
                                                    let det_ep = det.clone();
                                                    let is_unreleased = ep.is_unreleased();
                                                    let still_key = format!("{}-{}-{}", det.item.id, ep_s, ep_num);
                                                    let still_key_err = still_key.clone();
                                                    let show_still_img = !is_unreleased
                                                        && ep.still_url.starts_with("https://")
                                                        && !failed_ep_stills.read().contains(&still_key);
                                                    let fallback_bg = if !det.item.backdrop_url.is_empty() {
                                                        det.item.backdrop_url.clone()
                                                    } else {
                                                        det.item.poster_url.clone()
                                                    };
                                                    let placeholder_style = if !fallback_bg.is_empty() {
                                                        format!(
                                                            "background-image: linear-gradient(135deg, rgba(16,16,22,0.72), rgba(16,16,22,0.92)), url('{fallback_bg}'); background-size: cover; background-position: center;"
                                                        )
                                                    } else {
                                                        String::new()
                                                    };
                                                    rsx! {
                                                        div {
                                                            key: "cep-{ep_s}-{ep_num}",
                                                            class: if is_unreleased {
                                                                "cinema-episode-row unreleased"
                                                            } else {
                                                                "cinema-episode-row"
                                                            },
                                                            onclick: move |_| {
                                                                if is_unreleased {
                                                                    return;
                                                                }
                                                                launch_stream(
                                                                    det_ep.clone(),
                                                                    Some(ep_s),
                                                                    Some(ep_num),
                                                                    ep_name.clone(),
                                                                    None,
                                                                );
                                                            },
                                                            div { class: "cinema-ep-num", "{ep_num}" }
                                                            if show_still_img {
                                                                img {
                                                                    class: "cinema-ep-still",
                                                                    src: "{ep.still_url}",
                                                                    loading: "lazy",
                                                                    onerror: move |_| {
                                                                        failed_ep_stills.write().insert(still_key_err.clone());
                                                                    },
                                                                }
                                                            } else {
                                                                div {
                                                                    class: "cinema-ep-still placeholder",
                                                                    style: "{placeholder_style}",
                                                                    span { class: "cinema-ep-placeholder-num", "S{ep_s}E{ep_num}" }
                                                                }
                                                            }
                                                            div { class: "cinema-ep-meta",
                                                                div { class: "cinema-ep-title",
                                                                    "{ep.name}"
                                                                    if ep.runtime_min > 0 {
                                                                        span { class: "cinema-ep-dur", " • {ep.runtime_min} мин" }
                                                                    } else if is_unreleased && !ep.air_date.is_empty() {
                                                                        span { class: "cinema-ep-dur", " • {ep.air_date}" }
                                                                    }
                                                                }
                                                                if !ep.overview.is_empty() {
                                                                    div { class: "cinema-ep-desc", "{ep.overview}" }
                                                                } else if is_unreleased {
                                                                    div { class: "cinema-ep-desc", "Премьера ещё не состоялась." }
                                                                }
                                                            }
                                                            if is_unreleased {
                                                                div { class: "cinema-ep-play soon", title: "Серия ещё не вышла", "Скоро" }
                                                            } else {
                                                                div { class: "cinema-ep-play",
                                                                    PlayIcon { size: 15, color: "#ffffff" }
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
                        }
                    }
                }
            } else {
                // ГЛАВНЫЙ КАТАЛОГ ВКЛАДКИ «КИНО» (подборки Netflix + поиск + «Продолжить просмотр»)
                div { class: "center-pad mob-safe-top cinema-home",
                    div { class: "cinema-header-bar",
                        div { style: "display:flex;align-items:center;gap:12px;",
                            div { class: "cinema-logo-badge", CinemaIcon { size: 20 } }
                            div {
                                div { style: "font-size:26px;font-weight:900;letter-spacing:-0.6px;", "Кино" }
                                if let Some(ref c) = cat_opt {
                                    div { style: "font-size:12px;color:var(--text-subdued);", "{c.source} • Регион {c.region}" }
                                }
                            }
                        }
                        div { class: "cinema-header-controls",
                            div { class: "cinema-search-wrap",
                                SearchIcon { size: 16 }
                                input {
                                    class: "cinema-search-input",
                                    placeholder: "Поиск фильмов и сериалов...",
                                    value: "{search_input}",
                                    oninput: move |e| {
                                        let v = e.value();
                                        search_input.set(v.clone());
                                        if v.trim().is_empty() {
                                            search_results.set(None);
                                        }
                                    },
                                    onkeydown: move |e| {
                                        if e.key() == Key::Enter {
                                            run_search();
                                        }
                                    }
                                }
                                if !search_input.read().is_empty() {
                                    button {
                                        class: "icon-btn",
                                        style: "padding:4px;",
                                        onclick: move |_| {
                                            search_input.set(String::new());
                                            search_results.set(None);
                                        },
                                        CloseIcon { size: 14 }
                                    }
                                }
                            }
                            button {
                                class: "pill",
                                onclick: move |_| run_search(),
                                "Найти"
                            }
                            button {
                                class: if region == "RU" { "pill active" } else { "pill" },
                                onclick: move |_| {
                                    state.set_cinema_config(
                                        state.tmdb_api_key.read().clone(),
                                        state.cinema_provider_url.read().clone(),
                                        "RU".to_string(),
                                    );
                                },
                                "RU"
                            }
                            button {
                                class: if region == "US" { "pill active" } else { "pill" },
                                onclick: move |_| {
                                    state.set_cinema_config(
                                        state.tmdb_api_key.read().clone(),
                                        state.cinema_provider_url.read().clone(),
                                        "US".to_string(),
                                    );
                                },
                                "US"
                            }
                            button {
                                class: "icon-btn",
                                title: "Настройки «Кино»",
                                onclick: move |_| state.navigate(Page::Settings),
                                SettingsIcon { size: 18 }
                            }
                        }
                    }

                    // РЕЗУЛЬТАТЫ ПОИСКА
                    if is_search_loading {
                        div { style: "padding:32px 0;text-align:center;color:var(--text-subdued);", "Ищу в каталоге «Кино»..." }
                    } else if let Some(results) = search_res_opt {
                        div { class: "section-head",
                            div { class: "section-title", "Результаты поиска ({results.len()})" }
                            button {
                                class: "pill",
                                onclick: move |_| {
                                    search_input.set(String::new());
                                    search_results.set(None);
                                },
                                "Сбросить"
                            }
                        }
                        if results.is_empty() {
                            div { style: "padding:24px 0;color:var(--text-subdued);", "Ничего не найдено по запросу." }
                        } else {
                            div { class: "cinema-grid",
                                for item in results {
                                    {
                                        let item_c = item.clone();
                                        rsx! {
                                            div {
                                                key: "csr-{item.media_type.as_str()}-{item.id}",
                                                class: "cinema-card",
                                                onclick: move |_| open_item_detail(item_c.clone()),
                                                div { class: "cinema-poster-wrap",
                                                    if !item.poster_url.is_empty() {
                                                        img { class: "cinema-poster", src: "{item.poster_url}", loading: "lazy" }
                                                    } else {
                                                        div { class: "cinema-poster placeholder", CinemaIcon { size: 32 } }
                                                    }
                                                    if item.rating > 0.1 {
                                                        span { class: "cinema-card-rating", "★ {item.rating:.1}" }
                                                    }
                                                    span { class: "cinema-card-type", "{item.media_type.label_ru()}" }
                                                }
                                                div { class: "cinema-card-title", "{item.title}" }
                                                div { class: "cinema-card-sub", "{item.year}" }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    } else if is_cat_loading && cat_opt.is_none() {
                        div { style: "padding:48px 0;text-align:center;color:var(--text-subdued);", "Загружаю подборки Netflix..." }
                    } else if !err_txt.is_empty() && cat_opt.is_none() {
                        div { class: "settings-card", style: "margin-top:16px;",
                            div { style: "color:var(--text-negative);font-weight:700;", "{err_txt}" }
                            button {
                                class: "green-pill-btn",
                                style: "width:fit-content;margin-top:8px;",
                                onclick: move |_| {
                                    last_loaded_key.set(String::new());
                                },
                                "Повторить"
                            }
                        }
                    } else if let Some(cat) = cat_opt {
                        // ПРОДОЛЖИТЬ ПРОСМОТР
                        if !progress_items.is_empty() {
                            div { class: "section-head",
                                div { class: "section-title", "Продолжить просмотр" }
                            }
                            div { class: "cinema-row",
                                for prog in progress_items.iter().take(12) {
                                    {
                                        let pct = prog.progress_pct();
                                        let item_p = prog.to_cinema_item();
                                        let sub_txt = match (prog.season, prog.episode) {
                                            (Some(s), Some(e)) => format!("S{s}E{e} • {}", format_cinema_time(prog.position_sec)),
                                            _ => format_cinema_time(prog.position_sec),
                                        };
                                        rsx! {
                                            div {
                                                key: "cprog-{prog.key}",
                                                class: "cinema-card",
                                                onclick: move |_| open_item_detail(item_p.clone()),
                                                div { class: "cinema-poster-wrap",
                                                    if !prog.poster_url.is_empty() {
                                                        img { class: "cinema-poster", src: "{prog.poster_url}", loading: "lazy" }
                                                    } else {
                                                        div { class: "cinema-poster placeholder", CinemaIcon { size: 30 } }
                                                    }
                                                    div { class: "cinema-prog-track",
                                                        div { class: "cinema-prog-fill", style: "width:{pct}%;" }
                                                    }
                                                }
                                                div { class: "cinema-card-title", "{prog.title}" }
                                                div { class: "cinema-card-sub", "{sub_txt}" }
                                            }
                                        }
                                    }
                                }
                            }
                        }

                        // HERO BANNER (главный хит)
                        if let Some(hero) = cat.trending.first().cloned() {
                            {
                                let h_bg = if !hero.backdrop_url.is_empty() {
                                    hero.backdrop_url.clone()
                                } else {
                                    hero.poster_url.clone()
                                };
                                let hero_open = hero.clone();
                                rsx! {
                                    div {
                                        class: "cinema-hero-banner",
                                        style: if !h_bg.is_empty() {
                                            format!("background-image: linear-gradient(95deg, rgba(14,14,18,0.95) 0%, rgba(14,14,18,0.62) 55%, rgba(14,14,18,0.28) 100%), url('{h_bg}');")
                                        } else {
                                            "background: linear-gradient(135deg, #3a0d14 0%, #141418 100%);".to_string()
                                        },
                                        div { class: "cinema-badges-row",
                                            span { class: "cinema-badge netflix", "NETFLIX • В ТРЕНДЕ" }
                                            if hero.rating > 0.1 {
                                                span { class: "cinema-badge rating", "★ {hero.rating:.1}" }
                                            }
                                            if !hero.year.is_empty() {
                                                span { class: "cinema-badge", "{hero.year}" }
                                            }
                                        }
                                        div { class: "cinema-hero-title", "{hero.title}" }
                                        if !hero.overview.is_empty() {
                                            div { class: "cinema-hero-desc", "{hero.overview}" }
                                        }
                                        div { style: "display:flex;gap:10px;margin-top:12px;",
                                            button {
                                                class: "cinema-watch-btn",
                                                onclick: move |_| open_item_detail(hero_open.clone()),
                                                PlayIcon { size: 17, color: "#ffffff" }
                                                span { "Смотреть" }
                                            }
                                        }
                                    }
                                }
                            }
                        }

                        // 4 ПОДБОРКИ NETFLIX
                        for (shelf_id, shelf_title, items) in [
                            ("trending", "В тренде на Netflix", cat.trending),
                            ("movies", "Популярные фильмы", cat.popular_movies),
                            ("tv", "Популярные сериалы", cat.popular_tv),
                            ("new", "Новинки", cat.new_releases),
                        ] {
                            if !items.is_empty() {
                                div { key: "cshelf-{shelf_id}",
                                    div { class: "section-head",
                                        div { class: "section-title", "{shelf_title}" }
                                    }
                                    div { class: "cinema-row",
                                        for item in items {
                                            {
                                                let item_click = item.clone();
                                                rsx! {
                                                    div {
                                                        key: "citem-{shelf_id}-{item.media_type.as_str()}-{item.id}",
                                                        class: "cinema-card",
                                                        onclick: move |_| open_item_detail(item_click.clone()),
                                                        div { class: "cinema-poster-wrap",
                                                            if !item.poster_url.is_empty() {
                                                                img { class: "cinema-poster", src: "{item.poster_url}", loading: "lazy" }
                                                            } else {
                                                                div { class: "cinema-poster placeholder", CinemaIcon { size: 30 } }
                                                            }
                                                            if item.rating > 0.1 {
                                                                span { class: "cinema-card-rating", "★ {item.rating:.1}" }
                                                            }
                                                            span { class: "cinema-card-type", "{item.media_type.label_ru()}" }
                                                        }
                                                        div { class: "cinema-card-title", "{item.title}" }
                                                        div { class: "cinema-card-sub", "{item.year}" }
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
            }
        }
    }
}
