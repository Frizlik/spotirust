use dioxus::prelude::*;

#[component]
pub fn SpotifyLogo(#[props(default = 32)] size: u32) -> Element {
    rsx! {
        svg { width: "{size}", height: "{size}", view_box: "0 0 24 24",
            circle { cx: "12", cy: "12", r: "12", fill: "#1DB954" }
            path {
                d: "M17.5 10.6c-3.2-1.9-8.5-2.1-11.5-1.1-.5.1-1-.1-1.1-.6-.1-.5.1-1 .6-1.1 3.5-1.1 9.3-.9 13 1.3.4.3.6.8.3 1.3-.3.4-.9.5-1.3.2zm-.1 2.9c-.2.4-.7.5-1.1.3-2.7-1.6-6.8-2.1-10-1.1-.4.1-.9-.1-1-.5-.1-.4.1-.9.5-1 3.6-1.1 8.1-.6 11.2 1.3.4.2.5.7.4 1zm-1.2 2.8c-.2.3-.6.4-.9.2-2.3-1.4-5.2-1.7-8.6-.9-.3.1-.7-.1-.8-.5-.1-.3.1-.7.5-.8 3.7-.8 6.9-.5 9.5 1.1.3.2.4.6.3.9z",
                fill: "#121212"
            }
        }
    }
}

#[component]
pub fn ChevronLeft(#[props(default = 16)] size: u32) -> Element {
    rsx! {
        svg { width: "{size}", height: "{size}", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "2.4", stroke_linecap: "round", stroke_linejoin: "round",
            path { d: "M15 18l-6-6 6-6" }
        }
    }
}

#[component]
pub fn ChevronRight(#[props(default = 16)] size: u32) -> Element {
    rsx! {
        svg { width: "{size}", height: "{size}", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "2.4", stroke_linecap: "round", stroke_linejoin: "round",
            path { d: "M9 18l6-6-6-6" }
        }
    }
}

#[component]
pub fn ChevronDown(#[props(default = 20)] size: u32) -> Element {
    rsx! {
        svg { width: "{size}", height: "{size}", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "2.4", stroke_linecap: "round", stroke_linejoin: "round",
            path { d: "M6 9l6 6 6-6" }
        }
    }
}

#[component]
pub fn HomeIcon(#[props(default = 22)] size: u32, #[props(default = false)] filled: bool) -> Element {
    if filled {
        rsx! {
            svg { width: "{size}", height: "{size}", view_box: "0 0 24 24", fill: "currentColor",
                path { d: "M13.5 1.515a3 3 0 0 0-3 0L3 5.845a2 2 0 0 0-1 1.732V21a1 1 0 0 0 1 1h6a1 1 0 0 0 1-1v-6h4v6a1 1 0 0 0 1 1h6a1 1 0 0 0 1-1V7.577a2 2 0 0 0-1-1.732l-7.5-4.33z" }
            }
        }
    } else {
        rsx! {
            svg { width: "{size}", height: "{size}", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "2", stroke_linecap: "round", stroke_linejoin: "round",
                path { d: "M3 9.5L12 3l9 6.5V20a1 1 0 0 1-1 1h-5v-6h-6v6H4a1 1 0 0 1-1-1V9.5z" }
            }
        }
    }
}

#[component]
pub fn SearchIcon(#[props(default = 20)] size: u32) -> Element {
    rsx! {
        svg { width: "{size}", height: "{size}", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "2.1", stroke_linecap: "round", stroke_linejoin: "round",
            circle { cx: "11", cy: "11", r: "7" }
            path { d: "M21 21l-4.35-4.35" }
        }
    }
}

#[component]
pub fn BrowseIcon(#[props(default = 20)] size: u32) -> Element {
    rsx! {
        svg { width: "{size}", height: "{size}", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "1.9", stroke_linecap: "round", stroke_linejoin: "round",
            rect { x: "3", y: "4", width: "18", height: "16", rx: "2" }
            path { d: "M3 10h18" }
            circle { cx: "12", cy: "15", r: "2" }
        }
    }
}

#[component]
pub fn BellIcon(#[props(default = 18)] size: u32) -> Element {
    rsx! {
        svg { width: "{size}", height: "{size}", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "2", stroke_linecap: "round", stroke_linejoin: "round",
            path { d: "M18 8a6 6 0 0 0-12 0c0 7-3 9-3 9h18s-3-2-3-9" }
            path { d: "M13.73 21a2 2 0 0 1-3.46 0" }
        }
    }
}

#[component]
pub fn LibraryIcon(#[props(default = 22)] size: u32, #[props(default = false)] filled: bool) -> Element {
    if filled {
        rsx! {
            svg { width: "{size}", height: "{size}", view_box: "0 0 24 24", fill: "currentColor",
                path { d: "M3 22a1 1 0 0 1-1-1V3a1 1 0 0 1 2 0v18a1 1 0 0 1-1 1zM15.5 2.134A1 1 0 0 0 14 3v18a1 1 0 0 0 1 1h6a1 1 0 0 0 1-1V6.464a1 1 0 0 0-.5-.866l-6-3.464zM9 2a1 1 0 0 0-1 1v18a1 1 0 1 0 2 0V3a1 1 0 0 0-1-1z" }
            }
        }
    } else {
        rsx! {
            svg { width: "{size}", height: "{size}", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "2", stroke_linecap: "round", stroke_linejoin: "round",
                path { d: "M4 4v16M9 4v16M14 5l6 3v12h-6V5z" }
            }
        }
    }
}

#[component]
pub fn PlusIcon(#[props(default = 18)] size: u32) -> Element {
    rsx! {
        svg { width: "{size}", height: "{size}", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "2.2", stroke_linecap: "round",
            path { d: "M12 5v14M5 12h14" }
        }
    }
}

#[component]
pub fn CloseIcon(#[props(default = 16)] size: u32) -> Element {
    rsx! {
        svg { width: "{size}", height: "{size}", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "2.2", stroke_linecap: "round",
            path { d: "M18 6L6 18M6 6l12 12" }
        }
    }
}

#[component]
pub fn CollapseIcon(#[props(default = 18)] size: u32, #[props(default = false)] collapsed: bool) -> Element {
    if collapsed {
        rsx! {
            svg { width: "{size}", height: "{size}", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "2", stroke_linecap: "round", stroke_linejoin: "round",
                path { d: "M9 18l6-6-6-6" }
                path { d: "M4 5v14" }
            }
        }
    } else {
        rsx! {
            svg { width: "{size}", height: "{size}", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "2", stroke_linecap: "round", stroke_linejoin: "round",
                path { d: "M15 18l-6-6 6-6" }
                path { d: "M20 5v14" }
            }
        }
    }
}

#[component]
pub fn PinIcon(#[props(default = 12)] size: u32) -> Element {
    rsx! {
        svg { width: "{size}", height: "{size}", view_box: "0 0 24 24", fill: "#1DB954",
            path { d: "M16 3l5 5-4 4 1 6-5-3-5 5-1-1 5-5-3-5 6 1 1-7z" }
        }
    }
}

#[component]
pub fn HeartIcon(#[props(default = 18)] size: u32, #[props(default = false)] filled: bool) -> Element {
    if filled {
        rsx! {
            svg { width: "{size}", height: "{size}", view_box: "0 0 24 24", fill: "#1DB954",
                path { d: "M12 21.35l-1.45-1.32C5.4 15.36 2 12.28 2 8.5 2 5.42 4.42 3 7.5 3c1.74 0 3.41.81 4.5 2.09C13.09 3.81 14.76 3 16.5 3 19.58 3 22 5.42 22 8.5c0 3.78-3.4 6.86-8.55 11.54L12 21.35z" }
            }
        }
    } else {
        rsx! {
            svg { width: "{size}", height: "{size}", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "2", stroke_linecap: "round", stroke_linejoin: "round",
                path { d: "M20.84 4.61a5.5 5.5 0 0 0-7.78 0L12 5.67l-1.06-1.06a5.5 5.5 0 0 0-7.78 7.78l1.06 1.06L12 21.23l7.78-7.78 1.06-1.06a5.5 5.5 0 0 0 0-7.78z" }
            }
        }
    }
}

#[component]
pub fn WhiteHeartIcon(#[props(default = 20)] size: u32) -> Element {
    rsx! {
        svg { width: "{size}", height: "{size}", view_box: "0 0 24 24", fill: "#FFFFFF",
            path { d: "M12 21.35l-1.45-1.32C5.4 15.36 2 12.28 2 8.5 2 5.42 4.42 3 7.5 3c1.74 0 3.41.81 4.5 2.09C13.09 3.81 14.76 3 16.5 3 19.58 3 22 5.42 22 8.5c0 3.78-3.4 6.86-8.55 11.54L12 21.35z" }
        }
    }
}

#[component]
pub fn PlayIcon(#[props(default = 18)] size: u32, #[props(default = "currentColor")] color: &'static str) -> Element {
    rsx! {
        svg { width: "{size}", height: "{size}", view_box: "0 0 24 24", fill: "{color}",
            path { d: "M7 4.5v15l12.5-7.5L7 4.5z" }
        }
    }
}

#[component]
pub fn PauseIcon(#[props(default = 18)] size: u32, #[props(default = "currentColor")] color: &'static str) -> Element {
    rsx! {
        svg { width: "{size}", height: "{size}", view_box: "0 0 24 24", fill: "{color}",
            rect { x: "6", y: "4", width: "4.5", height: "16", rx: "1" }
            rect { x: "13.5", y: "4", width: "4.5", height: "16", rx: "1" }
        }
    }
}

#[component]
pub fn PrevIcon(#[props(default = 18)] size: u32) -> Element {
    rsx! {
        svg { width: "{size}", height: "{size}", view_box: "0 0 24 24", fill: "currentColor",
            path { d: "M5 5h2.5v14H5V5zm4.5 7l10 7V5l-10 7z" }
        }
    }
}

#[component]
pub fn NextIcon(#[props(default = 18)] size: u32) -> Element {
    rsx! {
        svg { width: "{size}", height: "{size}", view_box: "0 0 24 24", fill: "currentColor",
            path { d: "M4.5 19l10-7-10-7v14zM16.5 5v14H19V5h-2.5z" }
        }
    }
}

#[component]
pub fn ShuffleIcon(#[props(default = 17)] size: u32) -> Element {
    rsx! {
        svg { width: "{size}", height: "{size}", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "2", stroke_linecap: "round", stroke_linejoin: "round",
            path { d: "M16 3h5v5" }
            path { d: "M4 20L21 3" }
            path { d: "M21 16v5h-5" }
            path { d: "M15 15l6 6" }
            path { d: "M4 4l5 5" }
        }
    }
}

#[component]
pub fn WaveIcon(#[props(default = 18)] size: u32) -> Element {
    rsx! {
        svg { width: "{size}", height: "{size}", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "2", stroke_linecap: "round", stroke_linejoin: "round",
            path { d: "M18.178 8c5.096 0 5.096 8 0 8-5.095 0-7.133-8-12.739-8-4.585 0-4.585 8 0 8 5.606 0 7.644-8 12.74-8z" }
        }
    }
}

#[component]
pub fn LyricsIcon(#[props(default = 17)] size: u32) -> Element {
    rsx! {
        svg { width: "{size}", height: "{size}", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "2", stroke_linecap: "round", stroke_linejoin: "round",
            path { d: "M12 2a3 3 0 0 0-3 3v7a3 3 0 0 0 6 0V5a3 3 0 0 0-3-3z" }
            path { d: "M19 10v2a7 7 0 0 1-14 0v-2" }
            path { d: "M12 19v3M8 22h8" }
        }
    }
}

#[component]
pub fn NowPlayingPanelIcon(#[props(default = 17)] size: u32) -> Element {
    rsx! {
        svg { width: "{size}", height: "{size}", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "2", stroke_linecap: "round", stroke_linejoin: "round",
            rect { x: "3", y: "3", width: "18", height: "18", rx: "2" }
            path { d: "M15 3v18" }
            path { d: "M8 9l3 3-3 3V9z", fill: "currentColor", stroke: "none" }
        }
    }
}

#[component]
pub fn QueueIcon(#[props(default = 17)] size: u32) -> Element {
    rsx! {
        svg { width: "{size}", height: "{size}", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "2", stroke_linecap: "round",
            path { d: "M4 6h16M4 12h16M4 18h10" }
        }
    }
}

#[component]
pub fn VolumeIcon(#[props(default = 18)] size: u32, #[props(default = 85)] level: u32, #[props(default = false)] muted: bool) -> Element {
    if muted || level == 0 {
        rsx! {
            svg { width: "{size}", height: "{size}", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "2", stroke_linecap: "round", stroke_linejoin: "round",
                path { d: "M11 5L6 9H2v6h4l5 4V5z" }
                path { d: "M22 9l-6 6M16 9l6 6" }
            }
        }
    } else if level < 50 {
        rsx! {
            svg { width: "{size}", height: "{size}", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "2", stroke_linecap: "round", stroke_linejoin: "round",
                path { d: "M11 5L6 9H2v6h4l5 4V5z" }
                path { d: "M15.54 8.46a5 5 0 0 1 0 7.07" }
            }
        }
    } else {
        rsx! {
            svg { width: "{size}", height: "{size}", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "2", stroke_linecap: "round", stroke_linejoin: "round",
                path { d: "M11 5L6 9H2v6h4l5 4V5z" }
                path { d: "M15.54 8.46a5 5 0 0 1 0 7.07" }
                path { d: "M19.07 4.93a10 10 0 0 1 0 14.14" }
            }
        }
    }
}

#[component]
pub fn FullscreenIcon(#[props(default = 16)] size: u32) -> Element {
    rsx! {
        svg { width: "{size}", height: "{size}", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "2", stroke_linecap: "round", stroke_linejoin: "round",
            path { d: "M8 3H5a2 2 0 0 0-2 2v3m18 0V5a2 2 0 0 0-2-2h-3m0 18h3a2 2 0 0 0 2-2v-3M3 16v3a2 2 0 0 0 2 2h3" }
        }
    }
}

#[component]
pub fn ClockIcon(#[props(default = 15)] size: u32) -> Element {
    rsx! {
        svg { width: "{size}", height: "{size}", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "2", stroke_linecap: "round", stroke_linejoin: "round",
            circle { cx: "12", cy: "12", r: "9" }
            path { d: "M12 7v5l3 2" }
        }
    }
}

#[component]
pub fn MoreDotsIcon(#[props(default = 18)] size: u32) -> Element {
    rsx! {
        svg { width: "{size}", height: "{size}", view_box: "0 0 24 24", fill: "currentColor",
            circle { cx: "5", cy: "12", r: "1.8" }
            circle { cx: "12", cy: "12", r: "1.8" }
            circle { cx: "19", cy: "12", r: "1.8" }
        }
    }
}

#[component]
pub fn VerifiedIcon(#[props(default = 22)] size: u32) -> Element {
    rsx! {
        svg { width: "{size}", height: "{size}", view_box: "0 0 24 24",
            circle { cx: "12", cy: "12", r: "11", fill: "#3D91F4" }
            path { d: "M9.5 16.2L5.8 12.5l1.4-1.4 2.3 2.3 7.3-7.3 1.4 1.4z", fill: "#FFFFFF" }
        }
    }
}

#[component]
pub fn SettingsIcon(#[props(default = 17)] size: u32) -> Element {
    rsx! {
        svg { width: "{size}", height: "{size}", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "2", stroke_linecap: "round", stroke_linejoin: "round",
            circle { cx: "12", cy: "12", r: "3" }
            path { d: "M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 1 1-4 0v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 1 1 0-4h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06a1.65 1.65 0 0 0 1.82.33H9a1.65 1.65 0 0 0 1-1.51V3a2 2 0 1 1 4 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82V9c.26.604.852.997 1.51 1H21a2 2 0 1 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1z" }
        }
    }
}

#[component]
pub fn UpdateArrowIcon(#[props(default = 15)] size: u32) -> Element {
    rsx! {
        svg { width: "{size}", height: "{size}", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "2.4", stroke_linecap: "round", stroke_linejoin: "round",
            path { d: "M12 19V5M5 12l7-7 7 7" }
        }
    }
}

#[component]
pub fn RadioIcon(#[props(default = 16)] size: u32) -> Element {
    rsx! {
        svg { width: "{size}", height: "{size}", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "2", stroke_linecap: "round", stroke_linejoin: "round",
            circle { cx: "12", cy: "12", r: "2" }
            path { d: "M16.24 7.76a6 6 0 0 1 0 8.49m-8.48-.01a6 6 0 0 1 0-8.49m11.31-2.82a10 10 0 0 1 0 14.14m-14.14 0a10 10 0 0 1 0-14.14" }
        }
    }
}

#[component]
pub fn EqualizerIcon(#[props(default = true)] playing: bool) -> Element {
    rsx! {
        div { class: if playing { "eq-bars playing" } else { "eq-bars" },
            span {}
            span {}
            span {}
        }
    }
}
