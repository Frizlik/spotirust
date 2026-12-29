use crate::stats::{self as stats_api, StatsPeriod};
use crate::ui::icons::*;
use crate::ui::AppState;
use dioxus::prelude::*;

fn format_listen_duration(total_secs: u64) -> String {
    let total_mins = total_secs / 60;
    let hours = total_mins / 60;
    let mins = total_mins % 60;
    if hours > 0 {
        format!("{hours} ч {mins} мин")
    } else {
        format!("{mins} мин")
    }
}

fn period_hint(period: StatsPeriod) -> &'static str {
    match period {
        StatsPeriod::Week => "за последние 7 дней",
        StatsPeriod::Month => "за последние 30 дней",
        StatsPeriod::AllTime => "за всё время",
    }
}

#[component]
pub fn StatsView() -> Element {
    let state = use_context::<AppState>();
    let mut period = use_signal(|| StatsPeriod::Week);
    let mut refresh_tick = use_signal(|| 0u64);

    let cur_period = *period.read();
    let _tick = *refresh_tick.read();
    let summary = stats_api::compute_summary(cur_period);

    let time_str = format_listen_duration(summary.total_secs);
    let p_hint = period_hint(cur_period);

    let max_track_plays = summary
        .top_tracks
        .first()
        .map(|t| t.play_count)
        .unwrap_or(1)
        .max(1);
    let max_artist_plays = summary
        .top_artists
        .first()
        .map(|a| a.play_count)
        .unwrap_or(1)
        .max(1);

    let all_top_tracks: Vec<crate::spotify::Track> = summary
        .top_tracks
        .iter()
        .map(|t| t.track.clone())
        .collect();

    rsx! {
        div { class: "center-scroll",
            div { class: "stats-page",
                // HERO-БЛОК MINI-WRAPPED
                div { class: "stats-hero",
                    div { style: "min-width:0;",
                        div { style: "display:flex;align-items:center;gap:12px;color:var(--bright-accent);",
                            StatsChartIcon { size: 28 }
                            div { class: "stats-hero-title", style: "color:var(--text-base);", "Статистика прослушиваний" }
                        }
                        div { class: "stats-hero-sub", "Локальный Mini-Wrapped • засчитываются треки дольше 30 сек" }
                    }

                    div { style: "display:flex;align-items:center;gap:8px;flex-wrap:wrap;",
                        button {
                            class: if cur_period == StatsPeriod::Week { "pill active" } else { "pill" },
                            onclick: move |_| period.set(StatsPeriod::Week),
                            "Неделя"
                        }
                        button {
                            class: if cur_period == StatsPeriod::Month { "pill active" } else { "pill" },
                            onclick: move |_| period.set(StatsPeriod::Month),
                            "Месяц"
                        }
                        button {
                            class: if cur_period == StatsPeriod::AllTime { "pill active" } else { "pill" },
                            onclick: move |_| period.set(StatsPeriod::AllTime),
                            "Всё время"
                        }
                        button {
                            class: "action-pill-btn",
                            title: "Очистить локальную историю прослушиваний",
                            onclick: move |_| {
                                match stats_api::clear_stats() {
                                    Ok(()) => {
                                        let next = refresh_tick.read().wrapping_add(1);
                                        refresh_tick.set(next);
                                        state.show_toast("История прослушиваний очищена", false);
                                    }
                                    Err(e) => state.show_toast(format!("Ошибка очистки: {e}"), true),
                                }
                            },
                            TrashIcon { size: 14 }
                            span { "Очистить" }
                        }
                    }
                }

                // 4 KPI-КАРТОЧКИ
                div { class: "stats-kpi-grid",
                    div { class: "stats-kpi-card",
                        div { class: "stats-kpi-label", "Общее время" }
                        div { class: "stats-kpi-val accent", "{time_str}" }
                        div { class: "stats-kpi-hint", "{p_hint}" }
                    }
                    div { class: "stats-kpi-card",
                        div { class: "stats-kpi-label", "Прослушиваний" }
                        div { class: "stats-kpi-val", "{summary.total_plays}" }
                        div { class: "stats-kpi-hint", "треков дольше 30 сек" }
                    }
                    div { class: "stats-kpi-card",
                        div { class: "stats-kpi-label", "Уникальных треков" }
                        div { class: "stats-kpi-val", "{summary.unique_tracks}" }
                        div { class: "stats-kpi-hint", "разных композиций" }
                    }
                    div { class: "stats-kpi-card",
                        div { class: "stats-kpi-label", "Уникальных артистов" }
                        div { class: "stats-kpi-val", "{summary.unique_artists}" }
                        div { class: "stats-kpi-hint", "в твоём вкусе" }
                    }
                }

                if summary.total_plays == 0 {
                    // Дружелюбный пустой экран
                    div {
                        class: "stats-section",
                        style: "align-items:center;text-align:center;padding:42px 24px;gap:12px;",
                        div { style: "color:var(--bright-accent);opacity:0.9;",
                            StatsChartIcon { size: 38 }
                        }
                        div { style: "font-size:19px;font-weight:800;", "Пока нет прослушиваний за этот период" }
                        div { style: "font-size:14px;color:var(--text-subdued);max-width:480px;line-height:1.55;",
                            "Любой трек, который ты слушаешь дольше 30 секунд, автоматически сохраняется локально и формирует твой персональный Mini-Wrapped."
                        }
                    }
                } else {
                    // 2 колонки: Топ-10 треков и Топ-10 исполнителей
                    div { class: "stats-grid-2",
                        // ТОП-10 ТРЕКОВ
                        div { class: "stats-section",
                            div { class: "stats-section-title",
                                span { "Топ-10 треков" }
                                span { style: "font-size:12px;font-weight:600;color:var(--text-subdued);", "{summary.top_tracks.len()} из {summary.unique_tracks}" }
                            }
                            for (idx, row_key, item) in {
                                let mut seen = std::collections::HashMap::new();
                                summary
                                    .top_tracks
                                    .iter()
                                    .enumerate()
                                    .map(|(idx, item)| {
                                        let rk = crate::ui::unique_track_row_key(
                                            &mut seen,
                                            &item.track.id,
                                        );
                                        (idx, rk, item)
                                    })
                                    .collect::<Vec<_>>()
                            } {
                                {
                                    let rank = idx + 1;
                                    let bar_pct = ((item.play_count.saturating_mul(100)) / max_track_plays).clamp(6, 100);
                                    let tracks_play = all_top_tracks.clone();
                                    let tr_id_play = item.track.id.clone();
                                    let tr_ctx = item.track.clone();
                                    let cov = item.track.cover_url.clone();
                                    let cov_play = cov.clone();
                                    let title = item.track.title.clone();
                                    let artist = item.track.artist.clone();
                                    let plays = item.play_count;
                                    rsx! {
                                        div {
                                            key: "{row_key}",
                                            class: "stats-rank-row",
                                            "data-sp-play-track": "1",
                                            onclick: move |_| {
                                                state.play_list_for_track(
                                                    tracks_play.clone(),
                                                    &tr_id_play,
                                                    "Статистика • Топ треков".to_string(),
                                                    "СТАТИСТИКА".into(),
                                                    cov_play.clone(),
                                                    false,
                                                );
                                            },
                                            oncontextmenu: move |ev| {
                                                ev.prevent_default();
                                                let coords = ev.client_coordinates();
                                                state.open_track_menu(tr_ctx.clone(), coords.x, coords.y);
                                            },
                                            div { class: "stats-rank-num", "{rank}" }
                                            if !cov.is_empty() {
                                                img {
                                                    class: "cover",
                                                    style: "width:40px;height:40px;",
                                                    src: "{cov}",
                                                }
                                            } else {
                                                div {
                                                    class: "cover",
                                                    style: "width:40px;height:40px;display:flex;align-items:center;justify-content:center;color:var(--text-subdued);",
                                                    PlayIcon { size: 14 }
                                                }
                                            }
                                            div { class: "stats-rank-meta",
                                                div { class: "title", "{title}" }
                                                div { class: "sub", "{artist}" }
                                                div { class: "stats-bar-wrap",
                                                    div {
                                                        class: "stats-bar-fill",
                                                        style: "width:{bar_pct}%;",
                                                    }
                                                }
                                            }
                                            div { class: "stats-rank-val", "{plays} просл." }
                                        }
                                    }
                                }
                            }
                        }

                        // ТОП-10 ИСПОЛНИТЕЛЕЙ
                        div { class: "stats-section",
                            div { class: "stats-section-title",
                                span { "Топ-10 исполнителей" }
                                span { style: "font-size:12px;font-weight:600;color:var(--text-subdued);", "{summary.top_artists.len()} из {summary.unique_artists}" }
                            }
                            for (idx, item) in summary.top_artists.iter().enumerate() {
                                {
                                    let rank = idx + 1;
                                    let bar_pct = ((item.play_count.saturating_mul(100)) / max_artist_plays).clamp(6, 100);
                                    let a_name = item.name.clone();
                                    let a_id = (!item.artist_id.is_empty()).then(|| item.artist_id.clone());
                                    let cov = item.cover_url.clone();
                                    let initial = item.name.chars().next().unwrap_or('A');
                                    let plays = item.play_count;
                                    let mins_text = format_listen_duration(item.total_secs);
                                    rsx! {
                                        div {
                                            key: "st-ar-{item.name}-{idx}",
                                            class: "stats-rank-row",
                                            onclick: move |_| state.open_artist(a_name.clone(), a_id.clone()),
                                            div { class: "stats-rank-num", "{rank}" }
                                            if !cov.is_empty() {
                                                img {
                                                    class: "cover round",
                                                    style: "width:40px;height:40px;",
                                                    src: "{cov}",
                                                }
                                            } else {
                                                div {
                                                    class: "cover round",
                                                    style: "width:40px;height:40px;display:flex;align-items:center;justify-content:center;font-weight:800;color:var(--bright-accent);background:#262626;",
                                                    "{initial}"
                                                }
                                            }
                                            div { class: "stats-rank-meta",
                                                div { class: "title", "{item.name}" }
                                                div { class: "sub", "{plays} просл. • {mins_text}" }
                                                div { class: "stats-bar-wrap",
                                                    div {
                                                        class: "stats-bar-fill",
                                                        style: "width:{bar_pct}%;",
                                                    }
                                                }
                                            }
                                            div { class: "stats-rank-val", "{mins_text}" }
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
