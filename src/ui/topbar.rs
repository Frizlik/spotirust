use crate::auth;
use crate::ui::icons::*;
use crate::ui::{AppState, Page};
use crate::updater;
use crate::webapi;
use dioxus::prelude::*;

#[component]
pub fn Topbar() -> Element {
    let state = use_context::<AppState>();
    let mut search_query = state.search_query;
    let mut show_profile_menu = state.show_profile_menu;
    let mut show_login_modal = state.show_login_modal;
    let mut show_update_modal = state.show_update_modal;
    let mut token = state.token;
    let mut user_name = state.user_name;

    let cur_page = state.current_page();
    let can_back = state.can_go_back();
    let can_fwd = state.can_go_forward();
    let has_query = !search_query.read().is_empty();
    let is_logged_in = token.read().is_some();
    let has_new_releases = !state.new_releases.read().is_empty();
    let avatar_letter = user_name
        .read()
        .as_ref()
        .and_then(|n| n.chars().next())
        .map(|c| c.to_uppercase().to_string())
        .unwrap_or_else(|| "S".to_string());
    let display_name = user_name
        .read()
        .clone()
        .unwrap_or_else(|| "Гость".to_string());

    rsx! {
        div { class: "topbar",
            div { class: "topbar-left",
                div {
                    style: "cursor:pointer;display:flex;align-items:center;",
                    title: "Spotify — Главная",
                    onclick: move |_| state.navigate(Page::Home),
                    SpotifyLogo { size: 32 }
                }
                button {
                    class: "nav-arrow",
                    title: "Назад",
                    disabled: !can_back,
                    onclick: move |_| state.go_back(),
                    ChevronLeft { size: 17 }
                }
                button {
                    class: "nav-arrow",
                    title: "Вперёд",
                    disabled: !can_fwd,
                    onclick: move |_| state.go_forward(),
                    ChevronRight { size: 17 }
                }
            }

            div { class: "topbar-center",
                button {
                    class: if cur_page == Page::Home { "home-circle active" } else { "home-circle" },
                    title: "Главная",
                    onclick: move |_| state.navigate(Page::Home),
                    HomeIcon { size: 22, filled: cur_page == Page::Home }
                }
                div { class: "top-search-wrap",
                    SearchIcon { size: 19 }
                    input {
                        class: "top-search-input",
                        placeholder: "Что хочешь включить?",
                        value: "{search_query}",
                        oninput: move |e| search_query.set(e.value()),
                        onkeydown: move |e| {
                            if e.key() == Key::Enter {
                                let q = search_query.read().clone();
                                state.run_search(q);
                            }
                        }
                    }
                    if has_query {
                        button {
                            class: "icon-btn",
                            title: "Очистить поиск",
                            onclick: move |_| {
                                search_query.set(String::new());
                                state.run_search(String::new());
                            },
                            CloseIcon { size: 16 }
                        }
                    }
                    div { class: "search-divider" }
                    button {
                        class: if cur_page == Page::Search { "icon-btn on" } else { "icon-btn" },
                        title: "Обзор жанров и категорий",
                        onclick: move |_| state.navigate(Page::Search),
                        BrowseIcon { size: 20 }
                    }
                }
            }

            div { class: "topbar-right",
                if let Some(upd) = state.available_update.read().clone() {
                    button {
                        class: "update-pill",
                        title: "Доступно обновление SpotiRust",
                        onclick: move |_| show_update_modal.set(true),
                        UpdateArrowIcon { size: 14 }
                        span { "v{upd.version}" }
                    }
                } else {
                    button {
                        class: "pill",
                        style: "font-size:12px;padding:6px 12px;",
                        title: "Проверка обновлений лаунчера",
                        onclick: move |_| show_update_modal.set(true),
                        "v{updater::CURRENT_VERSION}"
                    }
                }

                button {
                    class: "icon-btn",
                    title: "Что нового",
                    onclick: move |_| state.run_search("Новые релизы".into()),
                    BellIcon { size: 17, has_dot: has_new_releases }
                }

                if !is_logged_in {
                    button {
                        class: "white-pill-btn",
                        onclick: move |_| show_login_modal.set(true),
                        "Войти"
                    }
                } else {
                    button {
                        class: "avatar-circle",
                        title: "{display_name}",
                        onclick: move |_| {
                            let cur = *show_profile_menu.read();
                            show_profile_menu.set(!cur);
                        },
                        "{avatar_letter}"
                    }
                }

                if *show_profile_menu.read() {
                    div { class: "profile-menu",
                        div {
                            style: "padding:8px 12px;font-size:12px;color:#a7a7a7;font-weight:700;",
                            "{display_name}"
                        }
                        div { class: "menu-sep" }
                        button {
                            class: "menu-item",
                            onclick: move |_| {
                                show_profile_menu.set(false);
                                state.open_liked(false);
                            },
                            span { "Профиль" }
                        }
                        button {
                            class: "menu-item",
                            onclick: move |_| {
                                show_profile_menu.set(false);
                                state.navigate(Page::Settings);
                            },
                            span { "Настройки" }
                            SettingsIcon { size: 15 }
                        }
                        button {
                            class: "menu-item",
                            onclick: move |_| {
                                show_profile_menu.set(false);
                                show_login_modal.set(true);
                            },
                            span { "Подключить аккаунт" }
                        }
                        button {
                            class: "menu-item",
                            onclick: move |_| {
                                show_profile_menu.set(false);
                                show_update_modal.set(true);
                            },
                            span { "Обновления" }
                        }
                        div { class: "menu-sep" }
                        button {
                            class: "menu-item",
                            style: "color:#ff7b7b;",
                            onclick: move |_| {
                                auth::clear_session();
                                webapi::clear_web_session();
                                token.set(None);
                                user_name.set(None);
                                show_profile_menu.set(false);
                            },
                            span { "Выйти" }
                        }
                    }
                }
            }
        }
    }
}
