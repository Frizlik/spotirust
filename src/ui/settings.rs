use crate::audio_source;
use crate::auth;
use crate::ui::icons::*;
use crate::ui::AppState;
use crate::updater;
use dioxus::prelude::*;

const CACHE_LIMIT_PRESETS: &[(&str, u64)] = &[
    ("512 МБ", 512),
    ("1 ГБ", 1024),
    ("2 ГБ", 2048),
    ("3 ГБ", 3072),
    ("5 ГБ", 5120),
    ("10 ГБ", 10240),
];

const UI_THEMES: &[(&str, &str, &str, &str, &str, &str)] = &[
    ("classic", "Spotify Classic", "Оригинал 1-в-1", "#121212", "#181818", "#1DB954"),
    ("amoled", "AMOLED Pitch Black", "Глубокий чёрный OLED", "#000000", "#0A0A0A", "#1DB954"),
    ("ocean", "Midnight Ocean", "Глубокий синий + неон", "#0B1220", "#111C30", "#38BDF8"),
    ("crimson", "Crimson Dark", "Графит + бордо", "#120D0F", "#1B1216", "#F43F5E"),
    ("amethyst", "Amethyst / Lo-Fi", "Фиолетовый + сирень", "#130F1D", "#1C162B", "#A855F7"),
    ("dynamic", "Dynamic Cover", "Под цвет обложки", "#151518", "#202026", "linear-gradient(135deg,#1DB954,#38BDF8,#A855F7)"),
];

#[cfg(all(not(any(target_os = "android", target_os = "ios")), target_os = "windows"))]
fn render_windows_smtc_row() -> Element {
    rsx! {
        div { class: "settings-row",
            div {
                div { class: "settings-label", "Медиа-клавиши Windows (SMTC)" }
                div { class: "settings-desc", "Play / Pause / Next / Prev с клавиатуры и системный оверлей с обложкой." }
            }
            span {
                style: "font-size:12px;font-weight:700;color:var(--bright-accent);background:rgba(29,185,84,0.14);border:1px solid rgba(29,185,84,0.35);padding:5px 12px;border-radius:9999px;white-space:nowrap;",
                "Активно"
            }
        }
    }
}

#[cfg(all(not(any(target_os = "android", target_os = "ios")), not(target_os = "windows")))]
fn render_windows_smtc_row() -> Element {
    rsx! {}
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn render_desktop_integrations(state: AppState) -> Element {
    let discord_rpc = *state.discord_rpc_enabled.read();
    let tray_on = *state.minimize_to_tray.read();
    let hk_on = *state.global_hotkeys_enabled.read();
    let hk_pp = state.hotkey_play_pause.read().clone();
    let hk_next = state.hotkey_next.read().clone();
    let hk_prev = state.hotkey_prev.read().clone();
    let hk_like = state.hotkey_like.read().clone();
    let hk_vu = state.hotkey_vol_up.read().clone();
    let hk_vd = state.hotkey_vol_down.read().clone();
    let hk_rows: [(&str, &str, String); 6] = [
        ("play_pause", "Пауза / Играть", hk_pp),
        ("next", "Следующий трек", hk_next),
        ("prev", "Предыдущий трек", hk_prev),
        ("like", "Лайк текущего трека", hk_like),
        ("vol_up", "Громкость +5%", hk_vu),
        ("vol_down", "Громкость -5%", hk_vd),
    ];
    rsx! {
        div { class: "settings-card",
            div { style: "font-size:16px;font-weight:800;margin-bottom:4px;", "Интеграции, трей и глобальные хоткеи (ПК)" }

            div { class: "settings-row",
                div {
                    div { class: "settings-label", "Discord Rich Presence" }
                    div { class: "settings-desc", "Показывает текущий трек, исполнителя и обложку в статусе Discord." }
                }
                button {
                    class: if discord_rpc { "toggle-switch on" } else { "toggle-switch" },
                    onclick: move |_| state.set_discord_rpc_enabled(!discord_rpc),
                }
            }

            {render_windows_smtc_row()}

            div { class: "menu-sep", style: "margin:4px 0;" }

            div { class: "settings-row",
                div {
                    div { class: "settings-label", "Сворачивать в трей при закрытии" }
                    div { class: "settings-desc", "Крестик окна прячет SpotiRust в системный трей Windows с меню управления." }
                }
                button {
                    class: if tray_on { "toggle-switch on" } else { "toggle-switch" },
                    onclick: move |_| state.set_minimize_to_tray(!tray_on),
                }
            }

            div { class: "settings-row",
                div {
                    div { class: "settings-label", "Глобальные хоткеи (поверх игр и всех окон)" }
                    div { class: "settings-desc", "Введи комбинацию вроде Ctrl+Alt+P или Ctrl+Shift+Right и нажми Enter (пусто — отключить)." }
                }
                button {
                    class: if hk_on { "toggle-switch on" } else { "toggle-switch" },
                    onclick: move |_| state.set_global_hotkeys_enabled(!hk_on),
                }
            }

            if hk_on {
                div { class: "hotkey-grid",
                    for (slot_key, label, cur_val) in hk_rows {
                        div { key: "hk-{slot_key}", class: "hotkey-row",
                            span { style: "font-size:13px;color:var(--text-base);", "{label}" }
                            input {
                                class: "hotkey-input",
                                value: "{cur_val}",
                                placeholder: "Ctrl+Alt+P",
                                onchange: move |e| state.update_hotkey_slot(slot_key, e.value()),
                            }
                        }
                    }
                }
            }
        }
    }
}

#[cfg(any(target_os = "android", target_os = "ios"))]
fn render_desktop_integrations(_state: AppState) -> Element {
    rsx! {}
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn render_local_files_card(state: AppState) -> Element {
    let loc_on = *state.local_files_enabled.read();
    let loc_dirs = state.local_files_dirs.read().clone();
    let loc_cnt = state.local_tracks.read().len();
    let loc_busy = *state.local_scanning.read();
    rsx! {
        div { class: "settings-card",
            div { style: "font-size:16px;font-weight:800;margin-bottom:4px;", "Локальные файлы (MP3 / FLAC / WAV)" }
            div { class: "settings-row",
                div {
                    div { class: "settings-label", "Показывать «Локальные файлы» в медиатеке" }
                    div { class: "settings-desc",
                        if loc_busy {
                            "Сканирую выбранные папки..."
                        } else {
                            "Найдено треков: {loc_cnt}. Поддерживаются MP3, FLAC, WAV, M4A, OGG с чтением тегов и обложек."
                        }
                    }
                }
                button {
                    class: if loc_on { "toggle-switch on" } else { "toggle-switch" },
                    onclick: move |_| state.set_local_files_enabled(!loc_on),
                }
            }
            if loc_on {
                div { style: "display:flex;gap:8px;flex-wrap:wrap;",
                    button {
                        class: "green-pill-btn",
                        onclick: move |_| state.add_local_folder(),
                        FolderMusicIcon { size: 15 }
                        span { "Добавить папку" }
                    }
                    button {
                        class: "pill",
                        disabled: loc_busy,
                        onclick: move |_| state.rescan_local_files(),
                        if loc_busy { "Сканирую..." } else { "Пересканировать" }
                    }
                    if loc_cnt > 0 {
                        button {
                            class: "pill",
                            onclick: move |_| state.open_local_files(false),
                            "Открыть плейлист ({loc_cnt})"
                        }
                    }
                }
                if !loc_dirs.is_empty() {
                    div { class: "local-dir-list",
                        for (di, dpath) in loc_dirs.into_iter().enumerate() {
                            div { key: "locdir-{di}", class: "local-dir-item",
                                span { class: "local-dir-path", title: "{dpath}", "{dpath}" }
                                button {
                                    class: "local-dir-remove",
                                    title: "Удалить папку",
                                    onclick: move |_| state.remove_local_folder(di),
                                    CloseIcon { size: 13 }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

#[cfg(any(target_os = "android", target_os = "ios"))]
fn render_local_files_card(_state: AppState) -> Element {
    rsx! {}
}

#[component]
pub fn SettingsView() -> Element {
    let state = use_context::<AppState>();
    let mut autoplay_wave = state.autoplay_wave;
    let mut show_login_modal = state.show_login_modal;
    let mut update_repo_input = state.update_repo_input;
    let mut auto_check_updates = state.auto_check_updates;
    let token = state.token;
    let user_name = state.user_name;
    let mut cache_tick = use_signal(|| 0u64);

    let cf = *state.crossfade_secs.read();
    let cf_pct = (cf * 100) / 12;
    let automix_on = *state.automix_enabled.read();
    let viz_pct = *state.viz_intensity.read();
    let gapless = *state.gapless_enabled.read();
    let norm_on = *state.audio_normalization_enabled.read();
    let wave = *autoplay_wave.read();
    let mut tmdb_key_input = use_signal(move || state.tmdb_api_key.read().clone());
    let mut cinema_prov_input = use_signal(move || state.cinema_provider_url.read().clone());
    let mut cinema_list_url_input =
        use_signal(move || state.cinema_providers_url.read().clone());
    let cinema_reg = state.cinema_region.read().clone();

    let music_only = *state.music_only_mode.read();
    let cur_theme = state.ui_theme.read().clone();
    let bg_clip_ui = *state.bg_clip_ui_enabled.read();
    let ui_trans = *state.ui_transparency_pct.read();
    let ui_trans_slider_pct = (ui_trans.min(85) * 100) / 85;

    let limit_mb = *state.audio_cache_limit_mb.read();
    let auto_cache = *state.auto_cache_audio.read();
    let _cached_sub = state.cached_track_ids.read().len();
    let _tick = *cache_tick.read();
    let cache_stats = audio_source::get_cache_stats(limit_mb);
    let pinned_cnt = audio_source::pinned_track_count();
    let cache_mb = cache_stats.total_bytes as f64 / (1024.0 * 1024.0);
    let cache_fill_pct = if cache_stats.limit_bytes > 0 {
        ((cache_stats.total_bytes.saturating_mul(100)) / cache_stats.limit_bytes).min(100)
    } else {
        0
    };

    let logged_in = token.read().is_some();
    let account_label = user_name
        .read()
        .clone()
        .unwrap_or_else(|| "Не подключён".to_string());

    rsx! {
        div { class: "center-scroll",
            div { class: "settings-wrap",
                div { style: "font-size:30px;font-weight:900;letter-spacing:-0.8px;", "Настройки" }

                // 1. Воспроизведение (Crossfade + Gapless + Волна + Пульсация визуализатора)
                div { class: "settings-card",
                    div { style: "font-size:16px;font-weight:800;margin-bottom:4px;", "Воспроизведение" }

                    div { class: "settings-row",
                        div {
                            div { class: "settings-label", "Плавный переход (Crossfade): {cf} с" }
                            div { class: "settings-desc",
                                if cfg!(target_os = "ios") {
                                    "Нативный двухдековый AVAudioEngine: equal-power кроссфейд и мягкий bass-swap (< 150 Гц) между деками A и B (0–12 сек)."
                                } else {
                                    "Плавное затухание и наложение треков между деками d0 и d1 (0–12 сек)."
                                }
                            }
                        }
                        div { style: "display:flex;align-items:center;gap:10px;",
                            span { style: "font-size:12px;color:#b3b3b3;", "0с" }
                            input {
                                class: "sp-range",
                                style: "width:160px;--pct:{cf_pct}%;",
                                r#type: "range",
                                min: "0",
                                max: "12",
                                value: "{cf}",
                                oninput: move |e| {
                                    if let Ok(v) = e.value().parse::<u32>() {
                                        state.set_crossfade(v);
                                    }
                                }
                            }
                            span { style: "font-size:12px;color:#b3b3b3;", "12с" }
                        }
                    }

                    div { class: "settings-row",
                        div {
                            div { class: "settings-label", "AutoMix (сведение в бит)" }
                            div { class: "settings-desc",
                                "Анализирует BPM, фазу сильной доли и тихое интро/аутро: подгоняет темп (AVAudioUnitTimePitch, ±10%) и сводит треки ровно в бит с bass-swap."
                            }
                        }
                        button {
                            class: if automix_on { "toggle-switch on" } else { "toggle-switch" },
                            onclick: move |_| state.set_automix_enabled(!automix_on),
                        }
                    }

                    div { class: "settings-row",
                        div {
                            div { class: "settings-label", "Нормализация громкости" }
                            div { class: "settings-desc", "Мягкий компрессор (DynamicsCompressorNode) выравнивает громкость между YouTube, SoundCloud и JioSaavn." }
                        }
                        button {
                            class: if norm_on { "toggle-switch on" } else { "toggle-switch" },
                            onclick: move |_| state.set_audio_normalization_enabled(!norm_on),
                        }
                    }

                    div { class: "settings-row",
                        div {
                            div { class: "settings-label", "Без пауз" }
                            div { class: "settings-desc", "Фоновая предзагрузка следующего трека для мгновенного перехода." }
                        }
                        button {
                            class: if gapless { "toggle-switch on" } else { "toggle-switch" },
                            onclick: move |_| state.set_gapless(!gapless),
                        }
                    }

                    div { class: "settings-row",
                        div {
                            div { class: "settings-label", "Радио по треку (Autoplay)" }
                            div { class: "settings-desc", "Когда очередь подходит к концу, автоматически добавляет похожие треки (Spotify / Яндекс или Deezer)." }
                        }
                        button {
                            class: if wave { "toggle-switch on" } else { "toggle-switch" },
                            onclick: move |_| {
                                let _ = &mut autoplay_wave;
                                state.set_autoplay_wave(!wave);
                            },
                        }
                    }

                    div { class: "settings-row",
                        div {
                            div { class: "settings-label", "Пульсация визуализатора: {viz_pct}%" }
                            div { class: "settings-desc", "Яркость орбитальных волн на экране текста (0% — полностью выключено; при клипе на фоне автоматически приглушается)." }
                        }
                        div { style: "display:flex;align-items:center;gap:10px;",
                            span { style: "font-size:12px;color:#b3b3b3;", "0%" }
                            input {
                                class: "sp-range",
                                style: "width:160px;--pct:{viz_pct}%;",
                                r#type: "range",
                                min: "0",
                                max: "100",
                                value: "{viz_pct}",
                                oninput: move |e| {
                                    if let Ok(v) = e.value().parse::<u32>() {
                                        state.set_viz_intensity(v);
                                    }
                                },
                                onchange: move |_| state.save_viz_intensity(),
                            }
                            span { style: "font-size:12px;color:#b3b3b3;", "100%" }
                        }
                    }
                }

                // 2. Оформление, темы и прозрачный фон с клипом
                div { class: "settings-card",
                    div { style: "font-size:16px;font-weight:800;margin-bottom:4px;", "Оформление и темы" }

                    div {
                        div { class: "settings-label", "Тема интерфейса" }
                        div { class: "settings-desc", "Мгновенное переключение без перезапуска приложения." }
                    }
                    div { class: "theme-grid",
                        for (tid, tname, tdesc, bg_hex, card_hex, acc_css) in UI_THEMES.iter().copied() {
                            {
                                let is_active = cur_theme == tid;
                                rsx! {
                                    button {
                                        key: "theme-{tid}",
                                        class: if is_active { "theme-card active" } else { "theme-card" },
                                        onclick: move |_| state.set_ui_theme(tid),
                                        div {
                                            class: "theme-swatch",
                                            style: "background:{bg_hex};",
                                            div {
                                                class: "theme-swatch-card",
                                                style: "background:{card_hex};",
                                            }
                                            div {
                                                class: "theme-swatch-dot",
                                                style: "background:{acc_css};",
                                            }
                                        }
                                        div { class: "theme-card-meta",
                                            div { class: "theme-card-name", "{tname}" }
                                            div { class: "theme-card-desc", "{tdesc}" }
                                        }
                                        if is_active {
                                            span { class: "theme-card-check", CheckIcon { size: 14 } }
                                        }
                                    }
                                }
                            }
                        }
                    }

                    div { class: "menu-sep", style: "margin:4px 0;" }

                    div { class: "settings-row",
                        div {
                            div { class: "settings-label", "Клип на фоне интерфейса" }
                            div { class: "settings-desc", "Воспроизводит клип текущего трека (или анимированную обложку) на заднем плане всего приложения." }
                        }
                        button {
                            class: if bg_clip_ui { "toggle-switch on" } else { "toggle-switch" },
                            onclick: move |_| state.set_bg_clip_ui_enabled(!bg_clip_ui),
                        }
                    }

                    div { class: "settings-row",
                        div {
                            div { class: "settings-label", "Прозрачность интерфейса: {ui_trans}%" }
                            div { class: "settings-desc", "0% — стандартный непрозрачный UI; до 85% — полупрозрачное стекло с размытием поверх клипа." }
                        }
                        div { style: "display:flex;align-items:center;gap:10px;",
                            span { style: "font-size:12px;color:var(--text-subdued);", "0%" }
                            input {
                                class: "sp-range",
                                style: "width:160px;--pct:{ui_trans_slider_pct}%;",
                                r#type: "range",
                                min: "0",
                                max: "85",
                                value: "{ui_trans}",
                                oninput: move |e| {
                                    if let Ok(v) = e.value().parse::<u32>() {
                                        state.set_ui_transparency(v);
                                    }
                                }
                            }
                            span { style: "font-size:12px;color:var(--text-subdued);", "85%" }
                        }
                    }

                    div { class: "menu-sep", style: "margin:4px 0;" }

                    div { class: "settings-row",
                        div {
                            div { class: "settings-label", "Аудио-визуализатор в реальном времени" }
                            div { class: "settings-desc", "FFT-визуализатор по верхнему краю плеера и на экране текста. Автоматически засыпает на паузе и в трее." }
                        }
                        {
                            let cur_vmode = state.visualizer_mode.read().clone();
                            rsx! {
                                div { style: "display:flex;gap:6px;flex-wrap:wrap;",
                                    for (vid, vlabel) in [
                                        ("off", "Выкл"),
                                        ("bars", "Столбики"),
                                        ("wave", "Волна"),
                                        ("pulse", "Пульсация обложки"),
                                    ] {
                                        button {
                                            key: "vmode-{vid}",
                                            class: if cur_vmode == vid { "pill active" } else { "pill" },
                                            onclick: move |_| state.set_visualizer_mode(vid),
                                            "{vlabel}"
                                        }
                                    }
                                }
                            }
                        }
                    }

                    div { class: "menu-sep", style: "margin:4px 0;" }

                    div { class: "settings-row",
                        div {
                            div { class: "settings-label", "Режим «Только музыка»" }
                            div { class: "settings-desc", "Скрывает Подкасты и Аудиокниги на Главной и в Поиске." }
                        }
                        button {
                            class: if music_only { "toggle-switch on" } else { "toggle-switch" },
                            onclick: move |_| state.set_music_only_mode(!music_only),
                        }
                    }
                }

                // 3. Офлайн-кэш и скачивание
                div { class: "settings-card",
                    div { style: "font-size:16px;font-weight:800;margin-bottom:4px;", "Офлайн-кэш и скачивание" }

                    div { style: "display:flex;flex-direction:column;gap:8px;",
                        div { class: "settings-row",
                            div {
                                div { class: "settings-label", "{cache_stats.file_count} треков • {cache_mb:.1} МБ / {limit_mb} МБ (скачано вручную: {pinned_cnt})" }
                                div { class: "settings-desc", "Локально сохранённые треки отдаются сразу с диска без интернета. Скачанные вручную защищены от LRU-очистки." }
                            }
                            button {
                                class: "action-pill-btn",
                                onclick: move |_| {
                                    state.clear_audio_cache();
                                    let next = cache_tick.read().wrapping_add(1);
                                    cache_tick.set(next);
                                },
                                TrashIcon { size: 14 }
                                span { "Очистить аудиокэш" }
                            }
                        }
                        div { class: "stats-bar-wrap",
                            div {
                                class: "stats-bar-fill",
                                style: "width:{cache_fill_pct}%;",
                            }
                        }
                    }

                    div { class: "settings-row",
                        div {
                            div { class: "settings-label", "Автокэширование при прослушивании" }
                            div { class: "settings-desc", "Сохранять прослушанные треки на диск в фоне с автоматической LRU-очисткой." }
                        }
                        button {
                            class: if auto_cache { "toggle-switch on" } else { "toggle-switch" },
                            onclick: move |_| state.set_auto_cache_audio(!auto_cache),
                        }
                    }

                    div { class: "settings-row",
                        div {
                            div { class: "settings-label", "Лимит аудиокэша" }
                            div { class: "settings-desc", "При превышении лимита старые файлы автоматически удаляются." }
                        }
                        div { style: "display:flex;gap:8px;flex-wrap:wrap;",
                            for (label, mb) in CACHE_LIMIT_PRESETS.iter().copied() {
                                button {
                                    key: "cache-lim-{mb}",
                                    class: if limit_mb == mb { "pill active" } else { "pill" },
                                    onclick: move |_| {
                                        state.set_audio_cache_limit_mb(mb);
                                        let next = cache_tick.read().wrapping_add(1);
                                        cache_tick.set(next);
                                    },
                                    "{label}"
                                }
                            }
                        }
                    }
                }

                // 3.5. Локальные файлы (MP3 / FLAC / WAV / M4A / OGG) — скрыто на iOS и Android
                {render_local_files_card(state)}

                // 3.8. Настройки вкладки «Кино» (TMDB API + свой провайдер потоков)
                div { class: "settings-card",
                    div { style: "font-size:16px;font-weight:800;margin-bottom:4px;", "Вкладка «Кино» (TMDB и видеопотоки)" }
                    div { class: "settings-desc", "Укажи URL своих JSON-провайдеров или iframe-шаблонов (плейсхолдеры: {{imdb_id}}, {{tmdb_id}}, {{kp_id}}, {{season}}, {{episode}}, {{type}}, {{title}}, {{year}}) через «;» или перенос строки — они опрашиваются параллельно. Опционально можно указать TMDB API Key (themoviedb.org/settings/api) для фильтрации по региону RU/US." }
                    div { style: "display:flex;flex-direction:column;gap:8px;margin-top:6px;",
                        input {
                            class: "modal-input",
                            placeholder: "TMDB API Key (v3 auth, опционально)",
                            value: "{tmdb_key_input}",
                            oninput: move |e| tmdb_key_input.set(e.value()),
                        }
                        textarea {
                            class: "modal-input",
                            rows: "2",
                            placeholder: "URL провайдеров потоков или iframe-шаблонов через «;» или новую строку",
                            value: "{cinema_prov_input}",
                            oninput: move |e| cinema_prov_input.set(e.value()),
                        }
                        input {
                            class: "modal-input",
                            placeholder: "URL удалённого списка провайдеров (опционально — текстовый файл, по URL на строку; пусто = встроенный/CI-список)",
                            value: "{cinema_list_url_input}",
                            oninput: move |e| cinema_list_url_input.set(e.value()),
                        }
                        {
                            let _ = *cache_tick.read();
                            let rem_list = crate::cinema::resolver::cached_remote_providers();
                            let api_cnt = rem_list.iter().filter(|l| {
                                let low = l.trim().to_ascii_lowercase();
                                low.starts_with("api:") || low.starts_with("json:")
                            }).count();
                            let preview_txt = rem_list.join("\n");
                            rsx! {
                                div { style: "font-size:11.5px;color:var(--text-subdued);background:rgba(255,255,255,0.04);border:1px solid rgba(255,255,255,0.08);border-radius:8px;padding:8px 10px;",
                                    div { style: "font-weight:700;color:#d6d6de;margin-bottom:4px;",
                                        "Загруженный удалённый список: {rem_list.len()} шт. (RU api: {api_cnt})"
                                    }
                                    if !rem_list.is_empty() {
                                        pre { style: "margin:0;white-space:pre-wrap;word-break:break-all;font-family:monospace;font-size:11px;max-height:92px;overflow-y:auto;color:#a8b3c2;",
                                            "{preview_txt}"
                                        }
                                    }
                                }
                            }
                        }
                        div { style: "display:flex;gap:8px;align-items:center;flex-wrap:wrap;",
                            button {
                                class: "pill",
                                style: "padding:8px 14px;display:inline-flex;align-items:center;gap:6px;",
                                onclick: move |_| {
                                    let u = cinema_list_url_input.read().clone();
                                    spawn(async move {
                                        match crate::cinema::resolver::refresh_remote_providers(&u).await {
                                            Ok(n) => {
                                                let rem = crate::cinema::resolver::cached_remote_providers();
                                                let api_n = rem.iter().filter(|l| {
                                                    let low = l.trim().to_ascii_lowercase();
                                                    low.starts_with("api:") || low.starts_with("json:")
                                                }).count();
                                                let next = cache_tick.read().wrapping_add(1);
                                                cache_tick.set(next);
                                                state.show_toast(format!("Список обновлён: {n} шт. (api: {api_n})"), false);
                                            }
                                            Err(e) => state.show_toast(e, true),
                                        }
                                    });
                                },
                                UpdateArrowIcon { size: 14 }
                                span { "Обновить список сейчас" }
                            }
                            button {
                                class: "pill",
                                style: "padding:8px 14px;display:inline-flex;align-items:center;gap:6px;",
                                onclick: move |_| {
                                    let cur_custom = cinema_prov_input.read().clone();
                                    let cur_list = cinema_list_url_input.read().clone();
                                    state.show_toast("Проверяю провайдеры (3.5с таймаут)...", false);
                                    spawn(async move {
                                        match crate::cinema::resolver::prune_dead_providers(&cur_custom, &cur_list).await {
                                            Ok(rep) => {
                                                if rep.alive_count == 0 {
                                                    state.show_toast("Ни один провайдер не ответил — список оставлен без изменений", true);
                                                } else {
                                                    if rep.used_custom_list {
                                                        let cleaned = rep.kept_lines.join("\n");
                                                        cinema_prov_input.set(cleaned.clone());
                                                        state.set_cinema_config(
                                                            tmdb_key_input.read().clone(),
                                                            cleaned,
                                                            state.cinema_region.read().clone(),
                                                        );
                                                    }
                                                    let next = cache_tick.read().wrapping_add(1);
                                                    cache_tick.set(next);
                                                    state.show_toast(
                                                        format!("Готово: рабочих {}, удалено мёртвых: {}", rep.alive_count, rep.removed_count),
                                                        false,
                                                    );
                                                }
                                            }
                                            Err(e) => state.show_toast(e, true),
                                        }
                                    });
                                },
                                span { "Проверить и убрать мёртвые" }
                            }
                        }
                        div { class: "settings-row",
                            div {
                                div { class: "settings-label", "Только русская озвучка" }
                                div { class: "settings-desc", "Скрывать англоязычные резервные балансеры (movie:/tv:), оставляя только RU-источники." }
                            }
                            button {
                                class: if *state.cinema_ru_only.read() { "pill active" } else { "pill" },
                                onclick: move |_| {
                                    let next = !*state.cinema_ru_only.read();
                                    state.set_cinema_ru_only(next);
                                    state.show_toast(
                                        if next {
                                            "«Кино»: только русская озвучка (RU)"
                                        } else {
                                            "«Кино»: все озвучки (приоритет RU)"
                                        },
                                        false,
                                    );
                                },
                                if *state.cinema_ru_only.read() { "Вкл" } else { "Выкл" }
                            }
                        }
                        div { class: "settings-row",
                            div { style: "display:flex;gap:8px;align-items:center;",
                                span { class: "settings-label", "Регион каталога:" }
                                button {
                                    class: if cinema_reg == "RU" { "pill active" } else { "pill" },
                                    onclick: move |_| {
                                        state.set_cinema_config(
                                            tmdb_key_input.read().clone(),
                                            cinema_prov_input.read().clone(),
                                            "RU".to_string(),
                                        );
                                        state.show_toast("Регион «Кино»: RU", false);
                                    },
                                    "RU"
                                }
                                button {
                                    class: if cinema_reg == "US" { "pill active" } else { "pill" },
                                    onclick: move |_| {
                                        state.set_cinema_config(
                                            tmdb_key_input.read().clone(),
                                            cinema_prov_input.read().clone(),
                                            "US".to_string(),
                                        );
                                        state.show_toast("Регион «Кино»: US", false);
                                    },
                                    "US"
                                }
                            }
                            button {
                                class: "green-pill-btn",
                                onclick: move |_| {
                                    state.set_cinema_config(
                                        tmdb_key_input.read().clone(),
                                        cinema_prov_input.read().clone(),
                                        state.cinema_region.read().clone(),
                                    );
                                    state.set_cinema_providers_url(cinema_list_url_input.read().clone());
                                    state.show_toast("Настройки «Кино» сохранены", false);
                                },
                                "Сохранить"
                            }
                        }
                    }
                }

                // 4. Интеграции (ПК) — скрыто на iOS и Android
                {render_desktop_integrations(state)}

                // 5. Платформа и Аккаунт (строгая изоляция Spotify / Яндекс Музыка)
                {
                    let cur_prov = *state.active_provider.read();
                    let other_prov = cur_prov.other();
                    let prov_title = cur_prov.display_name();
                    let switch_btn_label = format!("Сменить платформу (Spotify ↔ Яндекс)");
                    rsx! {
                        div { class: "settings-card",
                            div { style: "font-size:16px;font-weight:800;", "Платформа и аккаунт ({prov_title})" }
                            div { class: "settings-row",
                                div {
                                    div { class: "settings-label", "Активная платформа" }
                                    div { class: "settings-desc",
                                        "Spotify и Яндекс Музыка полностью изолированы (отдельные папки %APPDATA%\\spotirust\\spotify\\ и \\yandex\\). При смене платформы очередь и медиатека полностью сбрасываются."
                                    }
                                }
                                div { style: "display:flex;gap:8px;flex-wrap:wrap;",
                                    button {
                                        class: if cur_prov == auth::ActiveProvider::Spotify { "pill active" } else { "pill" },
                                        onclick: move |_| {
                                            if cur_prov != auth::ActiveProvider::Spotify {
                                                state.switch_provider(auth::ActiveProvider::Spotify);
                                            }
                                        },
                                        "Spotify"
                                    }
                                    button {
                                        class: if cur_prov == auth::ActiveProvider::Yandex { "pill active" } else { "pill" },
                                        onclick: move |_| {
                                            if cur_prov != auth::ActiveProvider::Yandex {
                                                state.switch_provider(auth::ActiveProvider::Yandex);
                                            }
                                        },
                                        "Яндекс Музыка"
                                    }
                                    button {
                                        class: "pill",
                                        onclick: move |_| state.switch_provider(other_prov),
                                        "{switch_btn_label}"
                                    }
                                }
                            }
                            div { class: "settings-row",
                                div {
                                    div { class: "settings-label",
                                        if logged_in { "Подключён ({prov_title}): {account_label}" } else { "Аккаунт {prov_title} не подключён" }
                                    }
                                    div { class: "settings-desc", "Медиатека, любимые треки, плейлисты и поиск загружаются строго из выбранной платформы." }
                                }
                                div { style: "display:flex;gap:10px;flex-wrap:wrap;",
                                    button {
                                        class: "green-pill-btn",
                                        onclick: move |_| show_login_modal.set(true),
                                        if logged_in { "Сменить / переподключить" } else { "Войти в {prov_title}" }
                                    }
                                    if logged_in {
                                        button {
                                            class: "pill",
                                            onclick: move |_| state.logout_active_provider(),
                                            "Выйти"
                                        }
                                    }
                                }
                            }
                            if cur_prov == auth::ActiveProvider::Spotify && logged_in {
                                div { class: "settings-row",
                                    div {
                                        div { class: "settings-label", "Одноразовый перенос из Яндекс Музыки" }
                                        div { class: "settings-desc", "Только по нажатию: найдёт сохранённые треки из Яндекс Музыки и добавит их в локальные лайки Spotify. Автоматически ничего не смешивается." }
                                    }
                                    button {
                                        class: "pill",
                                        onclick: move |_| state.manual_transfer_yandex_to_spotify(),
                                        "Перенести треки из Яндекса"
                                    }
                                }
                            }
                        }
                    }
                }

                // 6. Автообновление лаунчера
                div { class: "settings-card",
                    div { style: "font-size:16px;font-weight:800;", "Обновления приложения (v{updater::CURRENT_VERSION})" }
                    div { class: "settings-desc", "GitHub-репозиторий для автоматической загрузки новых версий Windows (.exe), Android (.apk) и iOS (.ipa)." }
                    input {
                        class: "modal-input",
                        placeholder: "Frizlik/spotirust",
                        value: "{update_repo_input}",
                        oninput: move |e| update_repo_input.set(e.value()),
                    }
                    div { class: "settings-row",
                        div {
                            div { class: "settings-label", "Проверять обновления при запуске" }
                        }
                        button {
                            class: if *auto_check_updates.read() { "toggle-switch on" } else { "toggle-switch" },
                            onclick: move |_| {
                                let next = !*auto_check_updates.read();
                                auto_check_updates.set(next);
                                let mut cfg = auth::load_config();
                                cfg.auto_check_updates = next;
                                cfg.update_repo = update_repo_input.read().trim().to_string();
                                auth::save_config(&cfg);
                            }
                        }
                    }
                    if !state.update_status.read().is_empty() {
                        div { class: "status-bar", style: "margin:0;", "{state.update_status}" }
                    }
                    div { style: "display:flex;gap:10px;flex-wrap:wrap;",
                        button {
                            class: "pill",
                            onclick: move |_| state.check_updates_now(),
                            "Проверить обновления"
                        }
                        {
                            let avail_upd = { state.available_update.read().clone() };
                            if let Some(upd) = avail_upd {
                                rsx! {
                                    button {
                                        class: "green-pill-btn",
                                        disabled: *state.is_downloading_update.read(),
                                        onclick: move |_| state.install_update_now(),
                                        if *state.is_downloading_update.read() {
                                            "Скачивание..."
                                        } else {
                                            "Скачать и установить v{upd.version}"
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
    }
}
