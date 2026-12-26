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
    let mut show_search_dropdown = state.show_search_dropdown;
    let mut show_login_modal = state.show_login_modal;
    let mut show_update_modal = state.show_update_modal;
    let mut token = state.token;
    let mut user_name = state.user_name;

    let cur_page = state.current_page();
    let can_back = state.can_go_back();
    let can_fwd = state.can_go_forward();
    let q_now = search_query.read().trim().to_string();
    let has_query = !q_now.is_empty();
    let dd_open = *show_search_dropdown.read() && has_query;
    let dd_loading = *state.search_loading.read();
    let dd_artists: Vec<_> = state.search_catalog.read().artists.iter().take(4).cloned().collect();
    let dd_tracks: Vec<_> = state.search_tracks.read().iter().take(4).cloned().collect();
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
                div { class: "top-search-box",
                    div { class: "top-search-wrap",
                        SearchIcon { size: 19 }
                        input {
                            class: "top-search-input",
                            placeholder: "Что хочешь включить?",
                            value: "{search_query}",
                            onfocus: move |_| {
                                if !search_query.read().trim().is_empty() {
                                    show_search_dropdown.set(true);
                                }
                            },
                            oninput: move |e| {
                                let v = e.value();
                                search_query.set(v.clone());
                                if v.trim().chars().count() >= 2 {
                                    show_search_dropdown.set(true);
                                    state.run_search_background(v);
                                } else {
                                    show_search_dropdown.set(false);
                                }
                            },
                            onkeydown: move |e| {
                                if e.key() == Key::Enter {
                                    show_search_dropdown.set(false);
                                    let q = search_query.read().clone();
                                    state.run_search(q);
                                } else if e.key() == Key::Escape {
                                    show_search_dropdown.set(false);
                                }
                            }
                        }
                        if has_query {
                            button {
                                class: "icon-btn",
                                title: "Очистить поиск",
                                onclick: move |_| {
                                    show_search_dropdown.set(false);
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
                            onclick: move |_| {
                                show_search_dropdown.set(false);
                                state.navigate(Page::Search);
                            },
                            BrowseIcon { size: 20 }
                        }
                    }

                    if dd_open {
                        div { class: "search-dropdown",
                            if dd_loading && dd_artists.is_empty() && dd_tracks.is_empty() {
                                div { style: "padding:12px 10px;font-size:13px;color:#b3b3b3;", "Ищу «{q_now}»..." }
                            } else {
                                if !dd_artists.is_empty() {
                                    div { class: "search-dd-head", "Исполнители" }
                                    for (ar, ar_name, ar_sp_id) in dd_artists.iter().map(|a| (a.clone(), a.name.clone(), a.spotify_id.clone())) {
                                        button {
                                            key: "dd-ar-{ar.name}",
                                            class: "search-dd-row",
                                            onclick: move |_| {
                                                show_search_dropdown.set(false);
                                                state.open_artist(ar_name.clone(), ar_sp_id.clone());
                                            },
                                            img { class: "search-dd-img round", src: "{ar.image_url}" }
                                            div { class: "search-dd-meta",
                                                div { class: "search-dd-title", "{ar.name}" }
                                                div { class: "search-dd-sub", "Исполнитель" }
                                            }
                                        }
                                    }
                                }
                                if !dd_tracks.is_empty() {
                                    div { class: "search-dd-head", "Треки" }
                                    for (idx, tr, all_dd) in dd_tracks.iter().enumerate().map(|(i, t)| (i, t.clone(), dd_tracks.clone())) {
                                        {
                                            let q_dd = q_now.clone();
                                            rsx! {
                                                button {
                                                    key: "dd-tr-{tr.id}-{idx}",
                                                    class: "search-dd-row",
                                                    onclick: move |_| {
                                                        show_search_dropdown.set(false);
                                                        let mut q_sig = state.queue;
                                                        let mut qt = state.queue_title;
                                                        q_sig.set(all_dd.clone());
                                                        qt.set(format!("Поиск: {q_dd}"));
                                                        state.play_from_queue(idx);
                                                    },
                                                    img { class: "search-dd-img", src: "{tr.cover_url}" }
                                                    div { class: "search-dd-meta",
                                                        div { class: "search-dd-title", "{tr.title}" }
                                                        div { class: "search-dd-sub", "{tr.artist}" }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                                {
                                    let q_all = q_now.clone();
                                    rsx! {
                                        div { class: "menu-sep" }
                                        button {
                                            class: "search-dd-row",
                                            style: "justify-content:center;color:#1db954;font-weight:700;font-size:13px;",
                                            onclick: move |_| {
                                                show_search_dropdown.set(false);
                                                state.run_search(q_all.clone());
                                            },
                                            "Показать все результаты для «{q_now}»"
                                        }
                                    }
                                }
                            }
                        }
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
