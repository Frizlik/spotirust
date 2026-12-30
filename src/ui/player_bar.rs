use crate::ui::icons::*;
use crate::ui::{
    AppState, Page, RepeatMode, RightView, SleepTimerMode, EQ_BAND_LABELS, EQ_PRESET_NAMES,
};
use dioxus::prelude::*;

fn format_mm_ss(total_sec: u64) -> String {
    let mins = total_sec / 60;
    let secs = total_sec % 60;
    format!("{mins:02}:{secs:02}")
}

fn format_loop_time(sec: f64) -> String {
    let total = sec.max(0.0).floor() as u64;
    let mins = total / 60;
    let secs = total % 60;
    format!("{mins}:{secs:02}")
}

fn format_db(gain: f32) -> String {
    let rounded = (gain * 2.0).round() / 2.0;
    if rounded.abs() < 0.05 {
        "0".to_string()
    } else if rounded.fract().abs() < 0.05 {
        format!("{rounded:+.0}")
    } else {
        format!("{rounded:+.1}")
    }
}

#[component]
pub fn PlayerBar() -> Element {
    let state = use_context::<AppState>();
    let mut right_open = state.right_panel_open;
    let mut right_view = state.right_view;
    let mut show_dsp = state.show_dsp_panel;

    let cur_track = state.current_track.read().clone();
    let is_playing = *state.is_playing.read();
    let is_loading_track = *state.is_loading_track.read();
    let shuffle_on = *state.shuffle_enabled.read();
    let repeat_mode = *state.repeat_mode.read();
    let vol = *state.volume_pct.read();
    let muted = *state.is_muted.read();
    let display_vol = if muted { 0 } else { vol };
    let cur_page = state.current_page();
    let rp_open = *right_open.read();
    let rp_view = *right_view.read();

    let dsp_open = *show_dsp.read();
    let norm_enabled = *state.audio_normalization_enabled.read();
    let eq_enabled = *state.eq_enabled.read();
    let eq_preset = state.eq_preset.read().clone();
    let eq_gains = *state.eq_gains.read();
    let playback_rate = *state.playback_rate.read();
    let preserves_pitch = *state.preserves_pitch.read();
    let reverb_pct = *state.reverb_pct.read();
    let audio_8d = *state.audio_8d_enabled.read();
    let slowed_reverb_on = state.is_slowed_reverb_active();
    let loop_a = *state.loop_a_sec.read();
    let loop_b = *state.loop_b_sec.read();
    let sleep_timer = *state.sleep_timer.read();
    let sleep_rem = *state.sleep_remaining_secs.read();

    let dsp_active = eq_enabled
        || (playback_rate - 1.0).abs() > 0.01
        || reverb_pct > 0
        || audio_8d
        || loop_a.is_some()
        || sleep_timer != SleepTimerMode::Off;

    let raw_badge = state.current_audio_badge.read().clone();
    let badge_text = if raw_badge.trim().is_empty() {
        "Авто".to_string()
    } else {
        raw_badge
    };
    let is_offline_badge = badge_text == "Офлайн" || badge_text == "Локально";

    let dur_text = cur_track
        .as_ref()
        .map(|t| t.duration_str())
        .unwrap_or_else(|| "0:00".into());

    let track_dur_secs = cur_track
        .as_ref()
        .map(|t| (t.duration_ms as f64) / 1000.0)
        .unwrap_or(0.0);
    let ab_style = match (loop_a, loop_b) {
        (Some(a), Some(b)) if b > a && track_dur_secs > 0.0 => {
            let left = ((a / track_dur_secs) * 100.0).clamp(0.0, 100.0);
            let right = ((b / track_dur_secs) * 100.0).clamp(left, 100.0);
            let width = (right - left).max(0.8);
            format!("display:block;left:{left:.2}%;width:{width:.2}%;")
        }
        _ => "display:none;".to_string(),
    };

    let repeat_title = match repeat_mode {
        RepeatMode::Off => "Включить повтор очереди",
        RepeatMode::All => "Включить повтор одного трека",
        RepeatMode::One => "Выключить повтор",
    };
    let play_title = if is_loading_track {
        "Загрузка трека..."
    } else if is_playing {
        "Пауза"
    } else {
        "Воспроизвести"
    };

    let rate_pct = ((playback_rate - 0.5) / 1.0 * 100.0).clamp(0.0, 100.0);
    let loop_a_label = match loop_a {
        Some(a) => format!("A: {}", format_loop_time(a)),
        None => "Точка A".to_string(),
    };
    let loop_b_label = match loop_b {
        Some(b) => format!("B: {}", format_loop_time(b)),
        None => "Точка B".to_string(),
    };
    let has_loop = loop_a.is_some() || loop_b.is_some();

    rsx! {
        // ПЛАВАЮЩИЙ POPOVER «ЗВУКОВОЙ КОМБАЙН» (Фича 4: 10-band EQ, Loopy Loop A-B, Speed/Pitch, Sleep Timer)
        if dsp_open {
            div {
                class: "menu-backdrop",
                onclick: move |_| show_dsp.set(false),
            }
            div { class: "dsp-popover",
                div { class: "dsp-head",
                    div { class: "dsp-title",
                        EqualizerSlidersIcon { size: 17, active: dsp_active }
                        span { "Звуковой комбайн" }
                    }
                    button {
                        class: "icon-btn",
                        title: "Закрыть",
                        onclick: move |_| show_dsp.set(false),
                        CloseIcon { size: 15 }
                    }
                }

                // 1. 10-полосный эквалайзер и нормализация громкости
                div { class: "dsp-section",
                    div { class: "dsp-toggle-row", style: "margin-bottom:6px;",
                        span { "Нормализация громкости" }
                        button {
                            class: if norm_enabled { "toggle-switch on" } else { "toggle-switch" },
                            title: "Выравнивать громкость между YouTube, SoundCloud и JioSaavn",
                            onclick: move |_| state.set_audio_normalization_enabled(!norm_enabled),
                        }
                    }
                    div { class: "dsp-sec-label",
                        span { "10-полосный эквалайзер" }
                        button {
                            class: if eq_enabled { "toggle-switch on" } else { "toggle-switch" },
                            title: if eq_enabled { "Выключить эквалайзер" } else { "Включить эквалайзер" },
                            onclick: move |_| state.set_eq_enabled(!eq_enabled),
                        }
                    }

                    div { class: "dsp-chips",
                        for preset in EQ_PRESET_NAMES {
                            button {
                                key: "eq-preset-{preset}",
                                class: if eq_preset == preset { "dsp-chip active" } else { "dsp-chip" },
                                onclick: move |_| state.set_eq_preset(preset),
                                "{preset}"
                            }
                        }
                    }

                    div {
                        class: "eq-grid",
                        style: if !eq_enabled { "opacity:0.55;" } else { "" },
                        for (i, label) in EQ_BAND_LABELS.iter().enumerate() {
                            {
                                let gain = eq_gains[i];
                                let pct = ((gain + 12.0) / 24.0 * 100.0).clamp(0.0, 100.0);
                                let db_txt = format_db(gain);
                                rsx! {
                                    div { key: "eq-band-{i}", class: "eq-band",
                                        span { class: "eq-db", "{db_txt}" }
                                        div { class: "eq-slider-wrap",
                                            input {
                                                class: "eq-slider-v",
                                                r#type: "range",
                                                min: "-12",
                                                max: "12",
                                                step: "0.5",
                                                value: "{gain:.1}",
                                                style: "--pct:{pct:.1}%;",
                                                oninput: move |e| {
                                                    if let Ok(v) = e.value().parse::<f32>() {
                                                        state.set_eq_band(i, v);
                                                    }
                                                }
                                            }
                                        }
                                        span { class: "eq-freq", "{label}" }
                                    }
                                }
                            }
                        }
                    }
                }

                // 2. Loopy Loop (A-B повтор)
                div { class: "dsp-section",
                    div { class: "dsp-sec-label",
                        span {
                            style: "display:inline-flex;align-items:center;gap:6px;",
                            LoopABIcon { size: 13 }
                            "Loopy Loop (A–B повтор)"
                        }
                        if loop_a.is_some() && loop_b.is_some() {
                            span { style: "color:var(--bright-accent);", "Активен" }
                        }
                    }
                    div { class: "ab-row",
                        button {
                            class: if loop_a.is_some() { "ab-btn active" } else { "ab-btn" },
                            title: "Зафиксировать точку A на текущей позиции",
                            onclick: move |_| state.mark_loop_point(false),
                            "{loop_a_label}"
                        }
                        button {
                            class: if loop_b.is_some() { "ab-btn active" } else { "ab-btn" },
                            title: "Зафиксировать точку B на текущей позиции",
                            onclick: move |_| state.mark_loop_point(true),
                            "{loop_b_label}"
                        }
                        button {
                            class: "ab-btn",
                            disabled: !has_loop,
                            style: if !has_loop { "opacity:0.45;cursor:default;" } else { "" },
                            title: "Сбросить A–B повтор",
                            onclick: move |_| state.clear_loop_ab(),
                            "Сброс"
                        }
                    }
                }

                // 3. Скорость и тон
                div { class: "dsp-section",
                    div { class: "dsp-sec-label",
                        span {
                            style: "display:inline-flex;align-items:center;gap:6px;",
                            SpeedIcon { size: 13 }
                            "Скорость и тон"
                        }
                        button {
                            class: if (playback_rate - 1.0).abs() <= 0.01 { "dsp-chip active" } else { "dsp-chip" },
                            style: "padding:2px 9px;font-size:11px;text-transform:none;",
                            title: "Сбросить скорость на 1.00x",
                            onclick: move |_| state.set_playback_rate(1.0),
                            "1.0x"
                        }
                    }
                    div { class: "dsp-speed-row",
                        span { style: "font-size:11px;color:var(--text-subdued);", "0.5x" }
                        input {
                            class: "sp-range",
                            style: "flex:1;--pct:{rate_pct:.1}%;",
                            r#type: "range",
                            min: "0.5",
                            max: "1.5",
                            step: "0.05",
                            value: "{playback_rate:.2}",
                            oninput: move |e| {
                                if let Ok(v) = e.value().parse::<f32>() {
                                    state.set_playback_rate(v);
                                }
                            }
                        }
                        span { class: "dsp-speed-val", "{playback_rate:.2}x" }
                    }
                    div { class: "dsp-toggle-row",
                        span { "Сохранять тон (Pitch)" }
                        button {
                            class: if preserves_pitch { "toggle-switch on" } else { "toggle-switch" },
                            title: "Сохранять высоту тона при изменении скорости",
                            onclick: move |_| state.set_preserves_pitch(!preserves_pitch),
                        }
                    }

                    // 3.5. Реальный Reverb (ConvolverNode) + «Slowed + Reverb» + 8D Audio
                    div { class: "dsp-fx-grid",
                        div { class: "dsp-fx-row",
                            span { style: "font-size:11px;color:var(--text-subdued);white-space:nowrap;", "Reverb" }
                            input {
                                class: "sp-range",
                                style: "flex:1;--pct:{reverb_pct}%;",
                                r#type: "range",
                                min: "0",
                                max: "100",
                                value: "{reverb_pct}",
                                oninput: move |e| {
                                    if let Ok(v) = e.value().parse::<u32>() {
                                        state.set_reverb_pct(v);
                                    }
                                }
                            }
                            span { class: "dsp-speed-val", "{reverb_pct}%" }
                        }
                        div { class: "dsp-preset-pills",
                            button {
                                class: if slowed_reverb_on { "dsp-preset-pill active" } else { "dsp-preset-pill" },
                                title: "Пресет в 1 клик: скорость 0.85x, без сохранения тона, Reverb 45%",
                                onclick: move |_| state.toggle_slowed_reverb_preset(),
                                "Slowed + Reverb"
                            }
                            button {
                                class: if audio_8d { "dsp-preset-pill on" } else { "dsp-preset-pill" },
                                title: "Плавное 8D-вращение звука по стереопанораме + лёгкий реверб",
                                onclick: move |_| state.set_audio_8d_enabled(!audio_8d),
                                Audio8dIcon { size: 13 }
                                span { "8D Audio" }
                            }
                        }
                    }
                }

                // 4. Таймер сна
                div { class: "dsp-section",
                    div { class: "dsp-sec-label",
                        span {
                            style: "display:inline-flex;align-items:center;gap:6px;",
                            SleepTimerIcon { size: 13 }
                            "Таймер сна"
                        }
                        if let SleepTimerMode::UntilUnix(_) = sleep_timer {
                            span { class: "sleep-countdown", "{format_mm_ss(sleep_rem)}" }
                        } else if sleep_timer == SleepTimerMode::EndOfTrack {
                            span { class: "sleep-countdown", "В конце трека" }
                        }
                    }
                    div { class: "sleep-pills",
                        for mins in [15u64, 30, 60] {
                            button {
                                key: "sleep-{mins}",
                                class: "dsp-chip",
                                onclick: move |_| state.set_sleep_timer_minutes(mins),
                                "{mins} мин"
                            }
                        }
                        button {
                            class: if sleep_timer == SleepTimerMode::EndOfTrack { "dsp-chip active" } else { "dsp-chip" },
                            onclick: move |_| state.set_sleep_timer_end_of_track(),
                            "До конца трека"
                        }
                        button {
                            class: if sleep_timer == SleepTimerMode::Off { "dsp-chip active" } else { "dsp-chip" },
                            style: if sleep_timer != SleepTimerMode::Off { "color:var(--text-negative);" } else { "" },
                            onclick: move |_| state.cancel_sleep_timer(),
                            "Выкл"
                        }
                    }
                }
            }
        }

        div { class: "player-bar",
            // СЛЕВА (30%): обложка 56x56 + название + исполнитель + лайк + выбор источника (Фича 5)
            div { class: "pb-left",
                {
                    if let Some(tr) = cur_track {
                        let liked = state.is_liked(&tr.id);
                        let tr_like = tr.clone();
                        let tr_alb = tr.clone();
                        let art_click = tr.artist.clone();
                        let art_id = Some(tr.artist_id.clone());
                        rsx! {
                            img {
                                class: "cover",
                                style: "width:56px;height:56px;border-radius:4px;cursor:pointer;",
                                src: "{tr.cover_url}",
                                title: "Открыть панель «Сейчас играет»",
                                onclick: move |_| {
                                    right_open.set(true);
                                    right_view.set(RightView::NowPlaying);
                                }
                            }
                            div { class: "meta",
                                div {
                                    class: "title artist-link",
                                    style: "color:#fff;",
                                    title: "{tr.title}",
                                    onclick: move |_| state.open_album_for_track(tr_alb.clone()),
                                    "{tr.title}"
                                }
                                div {
                                    class: "sub artist-link",
                                    title: "{tr.artist}",
                                    onclick: move |_| state.open_artist(art_click.clone(), art_id.clone()),
                                    "{tr.artist}"
                                }
                            }
                            button {
                                class: if liked { "icon-btn on" } else { "icon-btn" },
                                title: if liked { "Удалить из любимых треков" } else { "Добавить в любимые треки" },
                                onclick: move |_| state.toggle_like(tr_like.clone()),
                                HeartIcon { size: 17, filled: liked }
                            }
                            button {
                                class: if is_offline_badge { "pb-source-badge offline" } else { "pb-source-badge" },
                                title: "Выбрать другой источник аудио ({badge_text})",
                                onclick: move |_| state.open_source_picker(),
                                SourceSwitchIcon { size: 11 }
                                span { "{badge_text}" }
                            }
                        }
                    } else {
                        rsx! {}
                    }
                }
            }

            // ЦЕНТР (40%): честный Shuffle, Prev, Play/Pause, Next, Repeat + ползунок с A-B скобкой
            div { class: "pb-center",
                div { class: "pb-btns",
                    button {
                        class: if shuffle_on { "ctrl-btn on" } else { "ctrl-btn" },
                        title: if shuffle_on { "Выключить перемешивание" } else { "Перемешать очередь (Fisher-Yates)" },
                        onclick: move |_| state.toggle_shuffle(),
                        ShuffleIcon { size: 16 }
                    }
                    button {
                        class: "ctrl-btn",
                        title: "Предыдущий трек",
                        "data-sp-play-track": "1",
                        onclick: move |_| state.play_prev_track(),
                        PrevIcon { size: 17 }
                    }
                    button {
                        class: "pb-play",
                        title: "{play_title}",
                        onclick: move |_| state.toggle_play(),
                        if is_loading_track {
                            span { class: "sp-btn-spinner dark" }
                        } else if is_playing {
                            PauseIcon { size: 16, color: "#000000" }
                        } else {
                            PlayIcon { size: 16, color: "#000000" }
                        }
                    }
                    button {
                        class: "ctrl-btn",
                        title: "Следующий трек",
                        "data-sp-play-track": "1",
                        onclick: move |_| state.play_next_track(),
                        NextIcon { size: 17 }
                    }
                    button {
                        class: if repeat_mode != RepeatMode::Off { "ctrl-btn on" } else { "ctrl-btn" },
                        title: "{repeat_title}",
                        onclick: move |_| state.cycle_repeat_mode(),
                        if repeat_mode == RepeatMode::One {
                            RepeatOneIcon { size: 16 }
                        } else {
                            RepeatIcon { size: 16 }
                        }
                    }
                }

                div { class: "pb-scrub-row",
                    span { id: "pb-cur", "0:00" }
                    div { class: "pb-scrub-wrap",
                        div {
                            id: "pb-ab-track",
                            class: "pb-ab-track",
                            style: "{ab_style}",
                        }
                        input {
                            id: "pb-scrub",
                            class: "sp-range scrub",
                            r#type: "range",
                            min: "0",
                            max: "100",
                            value: "0",
                            oninput: move |e| {
                                let val = e.value();
                                let _ = document::eval(&format!(
                                    "const el=document.getElementById('pb-scrub');if(el)el.style.setProperty('--pct', '{val}%');"
                                ));
                                if let Ok(pct) = val.parse::<f64>() {
                                    state.seek_pct(pct);
                                }
                            }
                        }
                    }
                    span { id: "pb-dur", "{dur_text}" }
                }
            }

            // СПРАВА (30%): Сейчас играет + Текст + Очередь + DSP комбайн + Таймер сна + Громкость % + Fullscreen
            div { class: "pb-right",
                button {
                    class: if rp_open && rp_view == RightView::NowPlaying { "ctrl-btn on" } else { "ctrl-btn" },
                    title: "Сейчас играет",
                    onclick: move |_| {
                        if rp_open && rp_view == RightView::NowPlaying {
                            right_open.set(false);
                        } else {
                            right_view.set(RightView::NowPlaying);
                            right_open.set(true);
                        }
                    },
                    NowPlayingPanelIcon { size: 16, filled: rp_open && rp_view == RightView::NowPlaying }
                }

                button {
                    class: if cur_page == Page::Lyrics { "ctrl-btn on" } else { "ctrl-btn" },
                    title: "Текст",
                    onclick: move |_| {
                        if cur_page == Page::Lyrics {
                            state.go_back();
                        } else {
                            state.navigate(Page::Lyrics);
                        }
                    },
                    LyricsIcon { size: 17 }
                }

                button {
                    class: if rp_open && rp_view == RightView::UpNext { "ctrl-btn on" } else { "ctrl-btn" },
                    title: "Очередь",
                    onclick: move |_| {
                        if rp_open && rp_view == RightView::UpNext {
                            right_open.set(false);
                        } else {
                            right_view.set(RightView::UpNext);
                            right_open.set(true);
                        }
                    },
                    QueueIcon { size: 17 }
                }

                button {
                    class: if dsp_active || dsp_open { "ctrl-btn on" } else { "ctrl-btn" },
                    title: "Звуковой комбайн (EQ, A–B, скорость, таймер сна)",
                    onclick: move |_| {
                        let cur = *show_dsp.read();
                        show_dsp.set(!cur);
                    },
                    EqualizerSlidersIcon { size: 16, active: dsp_active }
                }

                if sleep_timer != SleepTimerMode::Off {
                    {
                        let sleep_label = match sleep_timer {
                            SleepTimerMode::UntilUnix(_) => format_mm_ss(sleep_rem),
                            SleepTimerMode::EndOfTrack => "Конец".to_string(),
                            SleepTimerMode::Off => String::new(),
                        };
                        rsx! {
                            button {
                                class: "pb-sleep-badge",
                                style: "border:none;cursor:pointer;",
                                title: "Таймер сна — открыть настройки звука",
                                onclick: move |_| show_dsp.set(true),
                                SleepTimerIcon { size: 12 }
                                span { "{sleep_label}" }
                            }
                        }
                    }
                }

                div { class: "pb-vol-wrap",
                    button {
                        class: "ctrl-btn",
                        title: if muted || display_vol == 0 { "Включить звук" } else { "Выключить звук" },
                        onclick: move |_| state.toggle_mute(),
                        VolumeIcon { size: 18, level: vol, muted }
                    }
                    input {
                        class: "sp-range vol",
                        r#type: "range",
                        min: "0",
                        max: "100",
                        value: "{display_vol}",
                        style: "--pct:{display_vol}%;",
                        oninput: move |e| {
                            if let Ok(v) = e.value().parse::<u32>() {
                                state.set_volume(v);
                            }
                        }
                    }
                    span { class: "pb-vol-pct", "{display_vol}%" }
                }

                button {
                    class: "ctrl-btn",
                    title: "Полноэкранный режим",
                    onclick: move |_| {
                        let _ = document::eval("if (document.fullscreenElement) { document.exitFullscreen(); } else { document.documentElement.requestFullscreen?.(); }");
                    },
                    FullscreenIcon { size: 16 }
                }
            }
        }
    }
}
