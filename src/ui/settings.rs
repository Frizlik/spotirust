use crate::auth;
use crate::ui::AppState;
use crate::updater;
use crate::webapi;
use dioxus::prelude::*;

#[component]
pub fn SettingsView() -> Element {
    let state = use_context::<AppState>();
    let mut autoplay_wave = state.autoplay_wave;
    let mut show_login_modal = state.show_login_modal;
    let mut update_repo_input = state.update_repo_input;
    let mut auto_check_updates = state.auto_check_updates;
    let mut token = state.token;
    let mut user_name = state.user_name;

    let cf = *state.crossfade_secs.read();
    let cf_pct = (cf * 100) / 12;
    let viz_pct = *state.viz_intensity.read();
    let gapless = *state.gapless_enabled.read();
    let wave = *autoplay_wave.read();
    let logged_in = token.read().is_some();
    let account_label = user_name
        .read()
        .clone()
        .unwrap_or_else(|| "Не подключён".to_string());

    rsx! {
        div { class: "center-scroll",
            div { class: "settings-wrap",
                div { style: "font-size:30px;font-weight:900;letter-spacing:-0.8px;", "Настройки" }

                // Воспроизведение (Crossfade + Gapless + Волна)
                div { class: "settings-card",
                    div { style: "font-size:16px;font-weight:800;margin-bottom:4px;", "Воспроизведение" }

                    div { class: "settings-row",
                        div {
                            div { class: "settings-label", "Плавный переход между треками: {cf} с" }
                            div { class: "settings-desc", "Плавное наложение конца текущего трека на начало следующего (0–12 сек)." }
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
                            div { class: "settings-label", "Без пауз" }
                            div { class: "settings-desc", "Фоновая предзагрузка следующего трека на вторую деку для мгновенного перехода." }
                        }
                        button {
                            class: if gapless { "toggle-switch on" } else { "toggle-switch" },
                            onclick: move |_| state.set_gapless(!gapless),
                        }
                    }

                    div { class: "settings-row",
                        div {
                            div { class: "settings-label", "Автопродолжение (Моя волна)" }
                            div { class: "settings-desc", "Автоматически добавлять похожие треки, когда очередь заканчивается." }
                        }
                        button {
                            class: if wave { "toggle-switch on" } else { "toggle-switch" },
                            onclick: move |_| autoplay_wave.set(!wave),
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

                // Аккаунт Spotify
                div { class: "settings-card",
                    div { style: "font-size:16px;font-weight:800;", "Аккаунт Spotify" }
                    div { class: "settings-row",
                        div {
                            div { class: "settings-label",
                                if logged_in { "Подключён: {account_label}" } else { "Аккаунт не подключён" }
                            }
                            div { class: "settings-desc", "Медиатека, любимые треки, плейлисты и поиск загружаются из твоего аккаунта Spotify." }
                        }
                        div { style: "display:flex;gap:10px;flex-wrap:wrap;",
                            button {
                                class: "green-pill-btn",
                                onclick: move |_| show_login_modal.set(true),
                                if logged_in { "Сменить / переподключить" } else { "Войти в Spotify" }
                            }
                            if logged_in {
                                button {
                                    class: "pill",
                                    onclick: move |_| {
                                        auth::clear_session();
                                        webapi::clear_web_session();
                                        token.set(None);
                                        user_name.set(None);
                                    },
                                    "Выйти"
                                }
                            }
                        }
                    }
                }

                // Автообновление лаунчера
                div { class: "settings-card",
                    div { style: "font-size:16px;font-weight:800;", "Обновления приложения (v{updater::CURRENT_VERSION})" }
                    div { class: "settings-desc", "GitHub-репозиторий для автоматической загрузки новых версий Windows (.exe) и Android (.apk)." }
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
                        if let Some(upd) = state.available_update.read().clone() {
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
                    }
                }
            }
        }
    }
}
