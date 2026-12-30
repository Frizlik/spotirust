use crate::ui::icons::*;
use crate::ui::{accent_color_for, AppState, Page, RepeatMode, SleepTimerMode};
use dioxus::prelude::*;

fn format_sleep_mm_ss(total_sec: u64) -> String {
    let mins = total_sec / 60;
    let secs = total_sec % 60;
    format!("{mins:02}:{secs:02}")
}

#[component]
pub fn LyricsView() -> Element {
    let state = use_context::<AppState>();
    let mut lyrics_tab = state.lyrics_tab;
    let mut clip_mode_bg = state.clip_mode_bg;
    let mut lyrics_fs = state.lyrics_fullscreen;
    let mut forced_embed_for_track = use_signal(|| None::<String>);
    let mut mp4_retried_for_track = use_signal(|| None::<String>);
    let mut show_sleep_menu = use_signal(|| false);

    let cur_opt = state.current_track.read().clone();
    let lyr_opt = state.current_lyrics.read().clone();
    let is_loading = *state.lyrics_loading.read();
    let is_playing = *state.is_playing.read();
    let is_fs = *lyrics_fs.read();
    let shuffle_on = *state.shuffle_enabled.read();
    let repeat_mode = *state.repeat_mode.read();
    let repeat_on = repeat_mode != RepeatMode::Off;
    let clip_opt = state.current_clip.read().clone();
    let clip_loading = *state.clip_loading.read();
    let cur_tab = *lyrics_tab.read();
    let bg_clip_on = *clip_mode_bg.read();
    let viz_pct = *state.viz_intensity.read();
    let source_label = state.current_audio_source.read().clone();
    let display_source = if !source_label.is_empty() {
        source_label
    } else {
        state.current_audio_badge.read().clone()
    };

    let accent = cur_opt
        .as_ref()
        .map(|t| accent_color_for(&t.title))
        .unwrap_or("#8c3342");

    let active_clip_url = clip_opt.as_ref().and_then(|c| c.stream_url.clone());
    let has_bg_clip = cur_tab == 0 && bg_clip_on && active_clip_url.is_some();

    let track_key = cur_opt
        .as_ref()
        .map(|t| format!("{}-{}-{}-{}", t.id, cur_tab, bg_clip_on, has_bg_clip))
        .unwrap_or_else(|| format!("empty-{cur_tab}"));

    use_effect(use_reactive!(|track_key, accent, has_bg_clip| {
        let _ = track_key;
        let cur_viz = *state.viz_intensity.peek();
        let bg_js = if has_bg_clip { "true" } else { "false" };
        let _ = document::eval(&format!(
            "setTimeout(function(){{ window.__spViz?.ensureStarted('{accent}', {cur_viz}, {bg_js}); window.__spDeck?.syncImmersiveUi(); }}, 30);"
        ));
    }));

    let queue_snapshot = state.queue.read().clone();
    let cur_idx = state.current_idx.read().unwrap_or(0);
    let upcoming: Vec<(usize, crate::spotify::Track)> = queue_snapshot
        .iter()
        .enumerate()
        .skip(cur_idx.saturating_add(1))
        .take(25)
        .map(|(i, t)| (i, t.clone()))
        .collect();

    let viz_canvas_class = if viz_pct == 0 {
        "imm-viz-canvas hidden"
    } else if cur_tab == 1 {
        "imm-viz-canvas dim"
    } else if has_bg_clip {
        "imm-viz-canvas with-clip"
    } else {
        "imm-viz-canvas"
    };

    rsx! {
        div {
            class: if is_fs { "imm-stage fullscreen" } else { "imm-stage" },
            tabindex: "0",
            style: "background: radial-gradient(circle at 65% 48%, {accent}55 0%, #121013 62%, #0a090b 100%);",
            onkeydown: move |e| {
                if e.key() == Key::Escape && { *lyrics_fs.read() } {
                    lyrics_fs.set(false);
                }
            },

            // Размытый фон из обложки текущего трека
            if let Some(ref tr_bg) = cur_opt {
                if !tr_bg.cover_url.is_empty() {
                    div {
                        class: "imm-bg-cover",
                        style: "background-image: url('{tr_bg.cover_url}');",
                    }
                }
            }

            // Фоновый клип (при включённом тумблере «Клип на фоне» на вкладке «Плеер и текст»)
            if cur_tab == 0 && bg_clip_on {
                if let Some(ref bg_url) = active_clip_url {
                    video {
                        id: "sp-clip-video",
                        class: "imm-bg-video sp-sync-clip-video",
                        src: "{bg_url}",
                        autoplay: true,
                        muted: true,
                        r#loop: true,
                        playsinline: true,
                        "webkit-playsinline": "true",
                    }
                    div { class: "imm-bg-scrim" }
                }
            }

            // Реактивный орбитальный визуализатор волн и частиц (автоматически приглушается при клипе на фоне)
            canvas {
                id: "sp-viz-canvas",
                class: "{viz_canvas_class}",
            }

            // ВЕРХНЯЯ ПАНЕЛЬ ИММЕРСИВНОГО ЭКРАНА
            div { class: "imm-topbar",
                div { class: "imm-top-left",
                    button {
                        class: "imm-pill-btn",
                        onclick: move |_| {
                            if *lyrics_fs.read() {
                                lyrics_fs.set(false);
                            } else if state.can_go_back() {
                                state.go_back();
                            } else {
                                state.navigate(Page::Home);
                            }
                        },
                        ChevronLeft { size: 15 }
                        span { "Свернуть" }
                    }
                    if !display_source.is_empty() {
                        button {
                            class: "imm-source-tag",
                            style: "border:none;cursor:pointer;",
                            title: "Сменить источник аудио (JioSaavn / YouTube / Офлайн)",
                            onclick: move |_| state.open_source_picker(),
                            "{display_source}"
                        }
                    }
                }

                div { class: "imm-tabs",
                    button {
                        class: if cur_tab == 0 { "imm-tab active" } else { "imm-tab" },
                        onclick: move |_| lyrics_tab.set(0),
                        "Плеер и текст"
                    }
                    button {
                        class: if cur_tab == 1 { "imm-tab active" } else { "imm-tab" },
                        onclick: move |_| {
                            lyrics_tab.set(1);
                            state.load_current_clip();
                        },
                        "Клип"
                    }
                    button {
                        class: if cur_tab == 2 { "imm-tab active" } else { "imm-tab" },
                        onclick: move |_| lyrics_tab.set(2),
                        "Очередь"
                    }
                }

                div { class: "imm-top-right",
                    div {
                        class: "imm-viz-ctrl",
                        title: "Интенсивность пульсации визуализатора (0% — выключить)",
                        span { class: "imm-viz-label", "Пульсация" }
                        input {
                            class: "sp-range imm-viz-range",
                            r#type: "range",
                            min: "0",
                            max: "100",
                            value: "{viz_pct}",
                            style: "--pct:{viz_pct}%;",
                            oninput: move |e| {
                                if let Ok(v) = e.value().parse::<u32>() {
                                    state.set_viz_intensity(v);
                                }
                            },
                            onchange: move |_| state.save_viz_intensity(),
                        }
                        span { class: "imm-viz-val", "{viz_pct}%" }
                    }
                    button {
                        class: if bg_clip_on { "imm-icon-btn on" } else { "imm-icon-btn" },
                        title: if bg_clip_on { "Выключить клип на фоне текста" } else { "Включить клип на фоне текста" },
                        onclick: move |_| {
                            let next = !*clip_mode_bg.read();
                            clip_mode_bg.set(next);
                            if next {
                                state.load_current_clip();
                            }
                        },
                        VideoClipIcon { size: 16 }
                    }
                    if let Some(ref tr_btn) = cur_opt {
                        {
                            let liked = state.is_liked(&tr_btn.id);
                            let tr_like = tr_btn.clone();
                            let tr_share = tr_btn.clone();
                            let art_go = tr_btn.artist.clone();
                            let art_go_id = Some(tr_btn.artist_id.clone());
                            let show_tr = *state.show_translated_lyrics.read();
                            let tr_loading = *state.translation_loading.read();
                            let has_lyr = lyr_opt.is_some();
                            rsx! {
                                if has_lyr {
                                    button {
                                        class: if show_tr { "imm-pill-btn strong" } else { "imm-pill-btn" },
                                        style: if show_tr { "border-color:var(--accent);color:var(--bright-accent);" } else { "" },
                                        disabled: tr_loading,
                                        title: "Перевести текст песни на русский (LRCLIB / Genius)",
                                        onclick: move |_| state.toggle_translate_lyrics(),
                                        TranslateIcon { size: 14 }
                                        span {
                                            if tr_loading {
                                                "Перевожу..."
                                            } else if show_tr {
                                                "Скрыть RU"
                                            } else {
                                                "Перевести (RU)"
                                            }
                                        }
                                    }
                                }
                                button {
                                    class: "imm-icon-btn",
                                    title: "Скопировать PNG-карточку трека в буфер обмена",
                                    onclick: move |_| state.copy_share_card(tr_share.clone(), None),
                                    ShareCardIcon { size: 15 }
                                }
                                button {
                                    class: if liked { "imm-icon-btn on" } else { "imm-icon-btn" },
                                    title: if liked { "Удалить из любимых треков" } else { "Добавить в любимые треки" },
                                    onclick: move |_| state.toggle_like(tr_like.clone()),
                                    HeartIcon { size: 16, filled: liked }
                                }
                                button {
                                    class: "imm-pill-btn",
                                    onclick: move |_| {
                                        lyrics_fs.set(false);
                                        state.open_artist(art_go.clone(), art_go_id.clone());
                                    },
                                    "К артисту"
                                }
                            }
                        }
                    }
                    {
                        let sleep_mode = *state.sleep_timer.read();
                        let sleep_rem = *state.sleep_remaining_secs.read();
                        let sleep_active = sleep_mode != SleepTimerMode::Off;
                        let sleep_badge = match sleep_mode {
                            SleepTimerMode::Off => String::new(),
                            SleepTimerMode::UntilUnix(_) => format_sleep_mm_ss(sleep_rem),
                            SleepTimerMode::EndOfTrack => "Трек".to_string(),
                        };
                        let menu_open = *show_sleep_menu.read();
                        rsx! {
                            div { style: "position:relative;display:inline-flex;align-items:center;",
                                button {
                                    class: if sleep_active { "imm-pill-btn strong" } else { "imm-icon-btn" },
                                    style: if sleep_active { "border-color:var(--accent);color:var(--bright-accent);" } else { "" },
                                    title: "Таймер сна",
                                    onclick: move |_| {
                                        let cur = *show_sleep_menu.read();
                                        show_sleep_menu.set(!cur);
                                    },
                                    SleepTimerIcon { size: 15 }
                                    if sleep_active {
                                        span { "{sleep_badge}" }
                                    }
                                }
                                if menu_open {
                                    div {
                                        class: "imm-sleep-popover",
                                        style: "position:absolute;top:40px;right:0;z-index:120;min-width:190px;background:rgba(24,24,28,0.96);border:1px solid rgba(255,255,255,0.14);border-radius:12px;padding:8px;box-shadow:0 16px 36px rgba(0,0,0,0.55);display:flex;flex-direction:column;gap:4px;backdrop-filter:blur(16px);",
                                        div { style: "font-size:11px;font-weight:700;color:#b3b3b3;padding:4px 8px;text-transform:uppercase;letter-spacing:0.6px;", "Таймер сна" }
                                        for mins in [15u64, 30, 60] {
                                            button {
                                                key: "imm-sleep-{mins}",
                                                class: "menu-item",
                                                onclick: move |_| {
                                                    state.set_sleep_timer_minutes(mins);
                                                    show_sleep_menu.set(false);
                                                },
                                                span { "{mins} мин" }
                                            }
                                        }
                                        button {
                                            class: "menu-item",
                                            onclick: move |_| {
                                                state.set_sleep_timer_end_of_track();
                                                show_sleep_menu.set(false);
                                            },
                                            span { "До конца трека" }
                                        }
                                        button {
                                            class: "menu-item",
                                            style: if sleep_active { "color:var(--text-negative);" } else { "opacity:0.65;" },
                                            onclick: move |_| {
                                                state.cancel_sleep_timer();
                                                show_sleep_menu.set(false);
                                            },
                                            span { "Выкл" }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    button {
                        class: if is_fs { "imm-icon-btn on" } else { "imm-icon-btn" },
                        title: if is_fs { "Свернуть из полноэкранного режима (Esc)" } else { "Во весь экран" },
                        onclick: move |_| {
                            let cur = { *lyrics_fs.read() };
                            lyrics_fs.set(!cur);
                        },
                        if is_fs {
                            ExitFullscreenIcon { size: 15 }
                        } else {
                            FullscreenIcon { size: 15 }
                        }
                    }
                }
            }

            // ОСНОВНАЯ ОБЛАСТЬ
            div { class: "imm-body",
                if let Some(tr) = cur_opt {
                    if cur_tab == 0 {
                        // ВКЛАДКА 0: ПЛЕЕР И ТЕКСТ (2 колонки, как на скриншоте)
                        div { class: "imm-split",
                            // ЛЕВАЯ КОЛОНКА: стеклянная карточка «Сейчас играет»
                            div { class: "imm-player-col",
                                div { class: "imm-player-card",
                                    div { class: "imm-card-head",
                                        div { class: "imm-cover-wrap",
                                            if !tr.cover_url.is_empty() {
                                                img { class: "imm-cover", src: "{tr.cover_url}" }
                                            }
                                        }
                                        div { class: "imm-card-meta",
                                            div { class: "imm-track-title", "{tr.title}" }
                                            {
                                                let a_name = tr.artist.clone();
                                                let a_id = Some(tr.artist_id.clone());
                                                rsx! {
                                                    div {
                                                        class: "imm-track-artist",
                                                        onclick: move |_| state.open_artist(a_name.clone(), a_id.clone()),
                                                        "{tr.artist}"
                                                    }
                                                }
                                            }
                                            if !tr.album_name.is_empty() {
                                                div { class: "imm-track-album", "{tr.album_name}" }
                                            }
                                        }
                                        div { class: "imm-card-toggles",
                                            button {
                                                class: if shuffle_on { "imm-mini-btn on" } else { "imm-mini-btn" },
                                                title: if shuffle_on { "Перемешивание включено" } else { "Перемешать очередь" },
                                                onclick: move |_| state.toggle_shuffle(),
                                                ShuffleIcon { size: 15 }
                                            }
                                            button {
                                                class: if repeat_on { "imm-mini-btn on" } else { "imm-mini-btn" },
                                                title: match repeat_mode {
                                                    RepeatMode::Off => "Повтор выключен",
                                                    RepeatMode::All => "Повтор очереди",
                                                    RepeatMode::One => "Повтор одного трека",
                                                },
                                                onclick: move |_| state.cycle_repeat_mode(),
                                                if repeat_mode == RepeatMode::One {
                                                    RepeatOneIcon { size: 15 }
                                                } else {
                                                    RepeatIcon { size: 15 }
                                                }
                                            }
                                        }
                                    }

                                    // Ползунок перемотки
                                    div { class: "imm-scrub-wrap",
                                        input {
                                            id: "imm-scrub",
                                            class: "sp-range imm-scrub",
                                            r#type: "range",
                                            min: "0",
                                            max: "100",
                                            step: "0.1",
                                            value: "0",
                                            oninput: move |e| {
                                                let v = e.value();
                                                if let Ok(pct) = v.parse::<f64>() {
                                                    state.seek_pct(pct);
                                                }
                                            }
                                        }
                                        div { class: "imm-time-row",
                                            span { id: "imm-cur", "0:00" }
                                            span { id: "imm-rem", "-{tr.duration_str()}" }
                                        }
                                    }

                                    // Кнопки управления
                                    div { class: "imm-controls",
                                        button {
                                            class: "ctrl-btn",
                                            title: "Предыдущий трек",
                                            "data-sp-play-track": "1",
                                            onclick: move |_| state.play_prev_track(),
                                            PrevIcon { size: 22 }
                                        }
                                        button {
                                            class: "imm-play-btn",
                                            title: if is_playing { "Пауза" } else { "Воспроизвести" },
                                            onclick: move |_| state.toggle_play(),
                                            if is_playing {
                                                PauseIcon { size: 22, color: "#000000" }
                                            } else {
                                                PlayIcon { size: 22, color: "#000000" }
                                            }
                                        }
                                        button {
                                            class: "ctrl-btn",
                                            title: "Следующий трек",
                                            "data-sp-play-track": "1",
                                            onclick: move |_| state.play_next_track(),
                                            NextIcon { size: 22 }
                                        }
                                    }
                                }

                                // Плашка ручной синхронизации текста (в левой колонке под карточкой плеера,
                                // чтобы никогда не перекрывать скроллящийся текст на десктопе и мобильных)
                                {
                                    let show_sync_bar = !is_loading
                                        && lyr_opt
                                            .as_ref()
                                            .map(|l| !l.instrumental && !l.synced.is_empty())
                                            .unwrap_or(false);
                                    let cur_offset = *state.lyrics_offset_sec.read();
                                    let off_label = if cur_offset.abs() < 0.05 {
                                        "0.0s".to_string()
                                    } else {
                                        format!("{cur_offset:+.1}s")
                                    };
                                    rsx! {
                                        if show_sync_bar {
                                            div { class: "imm-lyrics-sync-bar",
                                                span { class: "imm-sync-label", "Синхр." }
                                                button {
                                                    class: "imm-sync-btn",
                                                    title: "Сдвинуть текст раньше (-0.5с)",
                                                    onclick: move |_| state.adjust_lyrics_offset(-0.5),
                                                    "-0.5s"
                                                }
                                                button {
                                                    class: if cur_offset.abs() >= 0.05 { "imm-sync-btn active" } else { "imm-sync-btn" },
                                                    title: "Сбросить смещение синхронизации",
                                                    onclick: move |_| state.reset_lyrics_offset(),
                                                    "{off_label}"
                                                }
                                                button {
                                                    class: "imm-sync-btn",
                                                    title: "Сдвинуть текст позже (+0.5с)",
                                                    onclick: move |_| state.adjust_lyrics_offset(0.5),
                                                    "+0.5s"
                                                }
                                            }
                                        }
                                    }
                                }
                            }

                            // ПРАВАЯ КОЛОНКА: синхронизированный текст (караоке) + перевод RU
                            div { class: "imm-lyrics-col",
                                {
                                    let show_tr = *state.show_translated_lyrics.read();
                                    let cur_offset = *state.lyrics_offset_sec.read();
                                    let tr_id_key = tr.id.clone();
                                    let tr_lines = if show_tr {
                                        state.translated_lyrics.read().clone()
                                    } else {
                                        None
                                    };
                                    rsx! {
                                        if is_loading {
                                            div { class: "imm-empty-note", "Загружаю текст песни..." }
                                        } else if let Some(lyr) = lyr_opt {
                                            if lyr.instrumental {
                                                div { class: "imm-empty-note", "Это инструментальный трек без вокала." }
                                            } else if !lyr.synced.is_empty() {
                                                div { class: "imm-lyrics-list",
                                                    for (idx_l, (ts, text)) in lyr.synced.into_iter().enumerate() {
                                                        {
                                                            let ru_line = tr_lines
                                                                .as_ref()
                                                                .and_then(|v| v.get(idx_l))
                                                                .cloned()
                                                                .unwrap_or_default();
                                                            let show_sub = !ru_line.trim().is_empty()
                                                                && !ru_line.trim().eq_ignore_ascii_case(text.trim());
                                                            let seek_target = (ts - cur_offset).max(0.0);
                                                            rsx! {
                                                                div {
                                                                    key: "lyr-{tr_id_key}-{idx_l}",
                                                                    class: "lyric-line imm-lyric-line",
                                                                    "data-ts": "{ts:.3}",
                                                                    onclick: move |_| {
                                                                        state.seek_to_sec(seek_target, Some(idx_l));
                                                                    },
                                                                    "{text}"
                                                                    if show_sub {
                                                                        span { class: "imm-lyric-tr", "{ru_line}" }
                                                                    }
                                                                }
                                                            }
                                                        }
                                                    }
                                                }
                                            } else {
                                                {
                                                    let is_genius = lyr.source.eq_ignore_ascii_case("Genius");
                                                    let src_label = if lyr.source.is_empty() {
                                                        "Текст".to_string()
                                                    } else {
                                                        lyr.source.clone()
                                                    };
                                                    let plain_lines: Vec<String> = lyr.plain.lines().map(ToString::to_string).collect();
                                                    rsx! {
                                                        div { style: "display:flex;flex-direction:column;gap:14px;",
                                                            span {
                                                                class: if is_genius { "lyrics-source-badge genius" } else { "lyrics-source-badge" },
                                                                title: "Источник текста: {src_label}",
                                                                "{src_label}"
                                                            }
                                                            if let Some(ref tr_vec) = tr_lines {
                                                                div { style: "display:flex;flex-direction:column;gap:10px;max-width:760px;",
                                                                    for (li, line) in plain_lines.into_iter().enumerate() {
                                                                        {
                                                                            let ru = tr_vec.get(li).cloned().unwrap_or_default();
                                                                            let has_ru = !ru.trim().is_empty()
                                                                                && !ru.trim().eq_ignore_ascii_case(line.trim());
                                                                            rsx! {
                                                                                div { key: "pl-tr-{li}", class: "lyric-plain-row",
                                                                                    if line.trim().is_empty() {
                                                                                        div { style: "height:10px;" }
                                                                                    } else {
                                                                                        div { class: "lyric-plain", style: "line-height:1.4;", "{line}" }
                                                                                        if has_ru {
                                                                                            div { class: "lyric-plain-tr", "{ru}" }
                                                                                        }
                                                                                    }
                                                                                }
                                                                            }
                                                                        }
                                                                    }
                                                                }
                                                            } else {
                                                                div { class: "lyric-plain", "{lyr.plain}" }
                                                            }
                                                        }
                                                    }
                                                }
                                            }
                                        } else {
                                            div { class: "imm-empty-note",
                                                "Текст для этого трека пока не найден в базах LRCLIB и Genius."
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    } else if cur_tab == 1 {
                        // ВКЛАДКА 1: РЕЖИМ КЛИПА (как «Переключить на клип» в Spotify)
                        div { class: "imm-clip-stage",
                            if clip_loading {
                                div { class: "imm-clip-placeholder",
                                    div { class: "imm-clip-spinner" }
                                    div { style: "font-size:16px;font-weight:700;", "Ищу официальный клип..." }
                                    div { style: "font-size:13px;color:rgba(255,255,255,0.6);", "{tr.artist} — {tr.title}" }
                                }
                            } else if let Some(clip) = clip_opt {
                                {
                                    let has_stream = clip.stream_url.is_some();
                                    let has_vid_id = !clip.video_id.is_empty();
                                    let forced_here = forced_embed_for_track.read().as_deref() == Some(tr.id.as_str());
                                    let already_retried = mp4_retried_for_track.read().as_deref() == Some(tr.id.as_str());
                                    // Если прямой MP4 найден — на iOS вообще не рендерим YouTube iframe,
                                    // пока оба MP4-источника (основной + авто-фолбэк) не завершились ошибкой.
                                    let use_embed = !has_stream || forced_here;
                                    let tr_id_err = tr.id.clone();
                                    let tr_id_toggle = tr.id.clone();
                                    let clip_vid_err = clip.video_id.clone();
                                    let embed_url = clip.embed_proxy_url.clone().unwrap_or_else(|| {
                                        format!(
                                            "https://www.youtube.com/embed/{}?playsinline=1&rel=0&autoplay=1&mute=1&origin=https://www.youtube.com",
                                            clip.video_id
                                        )
                                    });
                                    rsx! {
                                        if !use_embed {
                                            if let Some(ref vid_url) = clip.stream_url {
                                                div { class: "imm-clip-box",
                                                    video {
                                                        key: "clip-mp4-{vid_url}",
                                                        id: "sp-clip-video",
                                                        class: "imm-clip-video sp-sync-clip-video",
                                                        src: "{vid_url}",
                                                        poster: "{clip.thumbnail_url}",
                                                        autoplay: true,
                                                        muted: true,
                                                        controls: true,
                                                        playsinline: true,
                                                        "webkit-playsinline": "true",
                                                        onerror: move |_| {
                                                            if !already_retried && !clip_vid_err.is_empty() {
                                                                mp4_retried_for_track.set(Some(tr_id_err.clone()));
                                                                state.retry_clip_mp4_fallback(clip_vid_err.clone());
                                                            } else {
                                                                forced_embed_for_track.set(Some(tr_id_err.clone()));
                                                            }
                                                        },
                                                    }
                                                    div { class: "imm-clip-overlay-top",
                                                        if has_vid_id && !cfg!(target_os = "ios") {
                                                            button {
                                                                class: "imm-pill-btn",
                                                                title: "Переключить на встроенный плеер YouTube",
                                                                onclick: move |_| {
                                                                    forced_embed_for_track.set(Some(tr_id_toggle.clone()));
                                                                },
                                                                span { "YouTube Embed" }
                                                            }
                                                        }
                                                        button {
                                                            class: "imm-pill-btn strong",
                                                            onclick: move |_| {
                                                                clip_mode_bg.set(true);
                                                                lyrics_tab.set(0);
                                                            },
                                                            VideoClipIcon { size: 15 }
                                                            span { "Сделать фоном для текста" }
                                                        }
                                                    }
                                                }
                                            }
                                        } else if has_vid_id {
                                            div { class: "imm-clip-box",
                                                iframe {
                                                    class: "imm-clip-iframe",
                                                    src: "{embed_url}",
                                                    referrerpolicy: "strict-origin-when-cross-origin",
                                                    allow: "autoplay; encrypted-media; picture-in-picture; fullscreen",
                                                    allowfullscreen: true,
                                                    "playsinline": "1",
                                                }
                                                div { class: "imm-clip-overlay-top",
                                                    if has_stream {
                                                        button {
                                                            class: "imm-pill-btn",
                                                            title: "Переключить на прямой видеопоток mp4",
                                                            onclick: move |_| {
                                                                forced_embed_for_track.set(None);
                                                            },
                                                            span { "Прямой mp4" }
                                                        }
                                                    } else {
                                                        button {
                                                            class: "imm-pill-btn",
                                                            title: "Попробовать загрузить прямой mp4-поток",
                                                            onclick: move |_| {
                                                                forced_embed_for_track.set(None);
                                                                mp4_retried_for_track.set(None);
                                                                state.reload_current_clip();
                                                            },
                                                            span { "Повторить mp4" }
                                                        }
                                                    }
                                                }
                                            }
                                        } else {
                                            div { class: "imm-clip-placeholder",
                                                div { style: "font-size:17px;font-weight:700;", "Видеопоток клипа недоступен." }
                                                button {
                                                    class: "white-pill-btn",
                                                    onclick: move |_| {
                                                        forced_embed_for_track.set(None);
                                                        mp4_retried_for_track.set(None);
                                                        state.reload_current_clip();
                                                    },
                                                    "Повторить mp4"
                                                }
                                            }
                                        }
                                        if has_stream || has_vid_id {
                                            div { class: "imm-clip-meta-bar",
                                                div { class: "imm-clip-title", "{clip.title}" }
                                                div { class: "imm-clip-ch", "{clip.channel}" }
                                            }
                                            // Компактная бегущая строка синхронизированного текста под клипом
                                            if let Some(lyr) = lyr_opt {
                                                if !lyr.synced.is_empty() {
                                                    {
                                                        let cur_offset = *state.lyrics_offset_sec.read();
                                                        let tr_id_key = tr.id.clone();
                                                        rsx! {
                                                            div { class: "imm-clip-lyric-strip",
                                                                for (idx_l, (ts, text)) in lyr.synced.into_iter().enumerate() {
                                                                    {
                                                                        let seek_target = (ts - cur_offset).max(0.0);
                                                                        rsx! {
                                                                            span {
                                                                                key: "clyr-{tr_id_key}-{idx_l}",
                                                                                class: "lyric-line imm-clip-lyric-item",
                                                                                "data-ts": "{ts:.3}",
                                                                                onclick: move |_| {
                                                                                    state.seek_to_sec(seek_target, Some(idx_l));
                                                                                },
                                                                                "{text}"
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
                                div { class: "imm-clip-placeholder",
                                    VideoClipIcon { size: 36 }
                                    div { style: "font-size:17px;font-weight:700;", "Официальный клип для этого трека не найден или заблокирован." }
                                    div { style: "font-size:13px;color:rgba(255,255,255,0.6);", "Звук продолжает играть без пауз. Попробуй повторить поиск клипа." }
                                    button {
                                        class: "white-pill-btn",
                                        onclick: move |_| state.reload_current_clip(),
                                        "Повторить"
                                    }
                                }
                            }
                        }
                    } else {
                        // ВКЛАДКА 2: ОЧЕРЕДЬ
                        div { class: "imm-queue-wrap",
                            div { class: "imm-queue-panel",
                                div { style: "font-size:13px;font-weight:700;color:rgba(255,255,255,0.65);margin-bottom:8px;", "Сейчас играет" }
                                div { class: "row selected",
                                    img { class: "cover", src: "{tr.cover_url}" }
                                    div { class: "meta",
                                        div { class: "title active", "{tr.title}" }
                                        div { class: "sub", "{tr.artist}" }
                                    }
                                    div { class: "dur", "{tr.duration_str()}" }
                                }
                                div { style: "display:flex;align-items:center;justify-content:space-between;gap:8px;margin:16px 0 8px;",
                                    div { style: "font-size:13px;font-weight:700;color:rgba(255,255,255,0.65);", "Далее в очереди" }
                                    {
                                        let auto_on = *state.autoplay_wave.read();
                                        rsx! {
                                            button {
                                                class: if auto_on { "imm-pill-btn strong" } else { "imm-pill-btn" },
                                                style: if auto_on { "border-color:var(--accent);color:var(--bright-accent);" } else { "" },
                                                onclick: move |_| state.set_autoplay_wave(!auto_on),
                                                WaveIcon { size: 13 }
                                                span { "Радио по треку (Autoplay)" }
                                            }
                                        }
                                    }
                                }
                                if upcoming.is_empty() {
                                    div { style: "font-size:14px;color:rgba(255,255,255,0.55);padding:12px 4px;", "Очередь пуста." }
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
                                            rsx! {
                                                div {
                                                    key: "{row_key}",
                                                    class: "row",
                                                    "data-sp-play-track": "1",
                                                    onclick: move |_| state.play_track_in_queue(tr_play.clone()),
                                                    img { class: "cover", src: "{tr_next.cover_url}" }
                                                    div { class: "meta",
                                                        div { class: "title", "{tr_next.title}" }
                                                        div { class: "sub", "{tr_next.artist}" }
                                                    }
                                                    div { class: "dur", "{tr_next.duration_str()}" }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                } else {
                    div { class: "imm-empty-note", style: "margin:auto;text-align:center;",
                        "Включи любой трек, чтобы открыть режим «Плеер и текст» и клипы."
                    }
                }
            }
        }
    }
}
