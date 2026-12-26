use dioxus::prelude::*;

#[component]
pub fn SpotifyLogo(#[props(default = 32)] size: u32) -> Element {
    rsx! {
        svg { width: "{size}", height: "{size}", view_box: "0 0 24 24", fill: "#1ED760",
            path {
                d: "M12.438 1.009C6.368.769 1.251 5.494 1.008 11.565c-.24 6.07 4.485 11.186 10.556 11.426 6.07.242 11.185-4.484 11.427-10.554S18.507 1.251 12.438 1.009m4.644 16.114a.657.657 0 0 1-.897.246 13.2 13.2 0 0 0-4.71-1.602 13.2 13.2 0 0 0-4.968.242.658.658 0 0 1-.31-1.278 14.5 14.5 0 0 1 5.46-.265c1.837.257 3.579.851 5.177 1.76.315.178.425.58.246.896zm1.445-2.887a.853.853 0 0 1-1.158.344 16.2 16.2 0 0 0-5.475-1.797 16.2 16.2 0 0 0-5.758.219.855.855 0 0 1-1.018-.65.85.85 0 0 1 .65-1.018 17.9 17.9 0 0 1 6.362-.241 17.9 17.9 0 0 1 6.049 1.985c.415.224.57.743.344 1.158zm1.602-3.255a1.05 1.05 0 0 1-1.418.448 19.7 19.7 0 0 0-6.341-2.025 19.6 19.6 0 0 0-6.655.199 1.05 1.05 0 1 1-.417-2.06 21.7 21.7 0 0 1 7.364-.22 21.7 21.7 0 0 1 7.019 2.24c.515.268.715.903.448 1.418"
            }
        }
    }
}

#[component]
pub fn ChevronLeft(#[props(default = 16)] size: u32) -> Element {
    rsx! {
        svg { width: "{size}", height: "{size}", view_box: "0 0 16 16", fill: "currentColor",
            path { d: "M11.03.47a.75.75 0 0 1 0 1.06L4.56 8l6.47 6.47a.75.75 0 1 1-1.06 1.06L2.44 8 9.97.47a.75.75 0 0 1 1.06 0" }
        }
    }
}

#[component]
pub fn ChevronRight(#[props(default = 16)] size: u32) -> Element {
    rsx! {
        svg { width: "{size}", height: "{size}", view_box: "0 0 16 16", fill: "currentColor",
            path { d: "M4.97.47a.75.75 0 0 0 0 1.06L11.44 8l-6.47 6.47a.75.75 0 1 0 1.06 1.06L13.56 8 6.03.47a.75.75 0 0 0-1.06 0" }
        }
    }
}

#[component]
pub fn ChevronDown(#[props(default = 20)] size: u32) -> Element {
    rsx! {
        svg { width: "{size}", height: "{size}", view_box: "0 0 16 16", fill: "currentColor",
            path { d: "M15.53 3.97a.75.75 0 0 0-1.06 0L8 10.44 1.53 3.97a.75.75 0 0 0-1.06 1.06L8 12.56l7.53-7.53a.75.75 0 0 0 0-1.06" }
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
            svg { width: "{size}", height: "{size}", view_box: "0 0 24 24", fill: "currentColor",
                path { d: "M12.5 3.247a1 1 0 0 0-1 0L4 7.577V20h4.5v-6a1 1 0 0 1 1-1h5a1 1 0 0 1 1 1v6H20V7.577l-7.5-4.33zm-2-1.732a3 3 0 0 1 3 0l7.5 4.33a2 2 0 0 1 1 1.732V21a1 1 0 0 1-1 1h-6.5a1 1 0 0 1-1-1v-6h-3v6a1 1 0 0 1-1 1H3a1 1 0 0 1-1-1V7.577a2 2 0 0 1 1-1.732l7.5-4.33z" }
            }
        }
    }
}

#[component]
pub fn SearchIcon(#[props(default = 20)] size: u32) -> Element {
    rsx! {
        svg { width: "{size}", height: "{size}", view_box: "0 0 16 16", fill: "currentColor",
            path { d: "M7 1.75a5.25 5.25 0 1 0 0 10.5 5.25 5.25 0 0 0 0-10.5M.25 7a6.75 6.75 0 1 1 12.096 4.12l3.184 3.185a.75.75 0 1 1-1.06 1.06L11.304 12.2A6.75 6.75 0 0 1 .25 7" }
        }
    }
}

#[component]
pub fn BrowseIcon(#[props(default = 20)] size: u32) -> Element {
    rsx! {
        svg { width: "{size}", height: "{size}", view_box: "0 0 24 24", fill: "currentColor",
            path { d: "M15 15.5c0 1.105-1.343 2-3 2s-3-.895-3-2 1.343-2 3-2 3 .895 3 2z" }
            path { d: "M1.513 9.37A1 1 0 0 1 2.291 9h19.418a1 1 0 0 1 .979 1.208l-2.339 11a1 1 0 0 1-.978.792H4.63a1 1 0 0 1-.978-.792l-2.339-11a1 1 0 0 1 .201-.837zM3.525 11l1.913 9h13.123l1.913-9H3.525zM4 2a1 1 0 0 1 1-1h14a1 1 0 0 1 1 1v4h-2V3H6v3H4V2z" }
        }
    }
}

#[component]
pub fn BellIcon(#[props(default = 18)] size: u32, #[props(default = false)] has_dot: bool) -> Element {
    rsx! {
        svg { width: "{size}", height: "{size}", view_box: "0 0 16 16", fill: "currentColor",
            path { d: "M13.5 5.71v2.857l2.193 3.809a.75.75 0 0 1-.65 1.124H10.5a2.5 2.5 0 0 1-5 0H.957a.75.75 0 0 1-.65-1.124L2.5 8.569V5.5A5.5 5.5 0 0 1 8.521.024a4 4 0 0 0-.49 1.476H8a4 4 0 0 0-4 4v3.27a.75.75 0 0 1-.1.373L2.255 12h11.49L12.1 9.142a.75.75 0 0 1-.1-.374V6a4 4 0 0 0 1.5-.29M8 14.5a1 1 0 0 0 1-1H7a1 1 0 0 0 1 1" }
            if has_dot {
                path { d: "M14 2a2 2 0 1 1-4 0 2 2 0 0 1 4 0", fill: "#539df5" }
            }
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
            svg { width: "{size}", height: "{size}", view_box: "0 0 24 24", fill: "currentColor",
                path { d: "M14.5 2.134a1 1 0 0 1 1 0l6 3.464a1 1 0 0 1 .5.866V21a1 1 0 0 1-1 1h-6a1 1 0 0 1-1-1V3a1 1 0 0 1 .5-.866M16 4.732V20h4V7.041zM3 22a1 1 0 0 1-1-1V3a1 1 0 0 1 2 0v18a1 1 0 0 1-1 1m6 0a1 1 0 0 1-1-1V3a1 1 0 0 1 2 0v18a1 1 0 0 1-1 1" }
            }
        }
    }
}

#[component]
pub fn PlusIcon(#[props(default = 18)] size: u32) -> Element {
    rsx! {
        svg { width: "{size}", height: "{size}", view_box: "0 0 16 16", fill: "currentColor",
            path { d: "M15.25 8a.75.75 0 0 1-.75.75H8.75v5.75a.75.75 0 0 1-1.5 0V8.75H1.5a.75.75 0 0 1 0-1.5h5.75V1.5a.75.75 0 0 1 1.5 0v5.75h5.75a.75.75 0 0 1 .75.75" }
        }
    }
}

#[component]
pub fn CloseIcon(#[props(default = 16)] size: u32) -> Element {
    rsx! {
        svg { width: "{size}", height: "{size}", view_box: "0 0 16 16", fill: "currentColor",
            path { d: "M2.47 2.47a.75.75 0 0 1 1.06 0L8 6.94l4.47-4.47a.75.75 0 1 1 1.06 1.06L9.06 8l4.47 4.47a.75.75 0 1 1-1.06 1.06L8 9.06l-4.47 4.47a.75.75 0 0 1-1.06-1.06L6.94 8 2.47 3.53a.75.75 0 0 1 0-1.06" }
        }
    }
}

#[component]
pub fn CollapseIcon(#[props(default = 18)] size: u32, #[props(default = false)] collapsed: bool) -> Element {
    if collapsed {
        rsx! {
            svg { width: "{size}", height: "{size}", view_box: "0 0 16 16", fill: "currentColor",
                path { d: "M10.03 10.53a.75.75 0 1 1-1.06-1.06L10.44 8 8.97 6.53a.75.75 0 0 1 1.06-1.06l2 2a.75.75 0 0 1 0 1.06z" }
                path { d: "M15 16a1 1 0 0 0 1-1V1a1 1 0 0 0-1-1H1a1 1 0 0 0-1 1v14a1 1 0 0 0 1 1zm-8.5-1.5v-13h8v13zm-1.5 0H1.5v-13H5z" }
            }
        }
    } else {
        rsx! {
            svg { width: "{size}", height: "{size}", view_box: "0 0 16 16", fill: "currentColor",
                path { d: "M10.97 5.47a.75.75 0 1 1 1.06 1.06L10.56 8l1.47 1.47a.75.75 0 1 1-1.06 1.06l-2-2a.75.75 0 0 1 0-1.06z" }
                path { d: "M1 0a1 1 0 0 0-1 1v14a1 1 0 0 0 1 1h14a1 1 0 0 0 1-1V1a1 1 0 0 0-1-1zm.5 1.5H5v13H1.5zm13 13h-8v-13h8z" }
            }
        }
    }
}

#[component]
pub fn PinIcon(#[props(default = 12)] size: u32) -> Element {
    rsx! {
        svg { width: "{size}", height: "{size}", view_box: "0 0 16 16", fill: "#1ED760",
            path { d: "M8.822.797a2.72 2.72 0 0 1 3.847 0l2.534 2.533a2.72 2.72 0 0 1 0 3.848l-3.678 3.678-1.337 4.988-4.486-4.486L1.28 15.78a.75.75 0 0 1-1.06-1.06l4.422-4.422L.156 5.812l4.987-1.337z" }
        }
    }
}

#[component]
pub fn HeartIcon(#[props(default = 18)] size: u32, #[props(default = false)] filled: bool) -> Element {
    if filled {
        rsx! {
            svg { width: "{size}", height: "{size}", view_box: "0 0 16 16", fill: "#1ED760",
                path { d: "M0 8a8 8 0 1 1 16 0A8 8 0 0 1 0 8m11.748-1.97a.75.75 0 0 0-1.06-1.06l-4.47 4.47-1.405-1.406a.75.75 0 1 0-1.061 1.06l2.466 2.467 5.53-5.53z" }
            }
        }
    } else {
        rsx! {
            svg { width: "{size}", height: "{size}", view_box: "0 0 16 16", fill: "currentColor",
                path { d: "M8 1.5a6.5 6.5 0 1 0 0 13 6.5 6.5 0 0 0 0-13M0 8a8 8 0 1 1 16 0A8 8 0 0 1 0 8" }
                path { d: "M11.75 8a.75.75 0 0 1-.75.75H8.75V11a.75.75 0 0 1-1.5 0V8.75H5a.75.75 0 0 1 0-1.5h2.25V5a.75.75 0 0 1 1.5 0v2.25H11a.75.75 0 0 1 .75.75" }
            }
        }
    }
}

#[component]
pub fn SaveCircleIcon(
    #[props(default = 16)] size: u32,
    #[props(default = false)] saved: bool,
    #[props(default = false)] filled: bool,
) -> Element {
    rsx! {
        HeartIcon { size: size, filled: saved || filled }
    }
}

#[component]
pub fn WhiteHeartIcon(#[props(default = 20)] size: u32) -> Element {
    rsx! {
        svg { width: "{size}", height: "{size}", view_box: "0 0 16 16", fill: "#FFFFFF",
            path { d: "M15.724 4.22A4.313 4.313 0 0 0 12.192.814a4.269 4.269 0 0 0-3.622 1.13.837.837 0 0 1-1.14 0 4.272 4.272 0 0 0-6.21 5.855l5.916 7.05a1.128 1.128 0 0 0 1.727 0l5.916-7.05a4.228 4.228 0 0 0 .945-3.577z" }
        }
    }
}

#[component]
pub fn PlayIcon(#[props(default = 18)] size: u32, #[props(default = "currentColor")] color: &'static str) -> Element {
    rsx! {
        svg { width: "{size}", height: "{size}", view_box: "0 0 16 16", fill: "{color}",
            path { d: "M3 1.713a.7.7 0 0 1 1.05-.607l10.89 6.288a.7.7 0 0 1 0 1.212L4.05 14.894A.7.7 0 0 1 3 14.288z" }
        }
    }
}

#[component]
pub fn PauseIcon(#[props(default = 18)] size: u32, #[props(default = "currentColor")] color: &'static str) -> Element {
    rsx! {
        svg { width: "{size}", height: "{size}", view_box: "0 0 16 16", fill: "{color}",
            path { d: "M2.7 1a.7.7 0 0 0-.7.7v12.6a.7.7 0 0 0 .7.7h2.6a.7.7 0 0 0 .7-.7V1.7a.7.7 0 0 0-.7-.7zm8 0a.7.7 0 0 0-.7.7v12.6a.7.7 0 0 0 .7.7h2.6a.7.7 0 0 0 .7-.7V1.7a.7.7 0 0 0-.7-.7z" }
        }
    }
}

#[component]
pub fn PrevIcon(#[props(default = 18)] size: u32) -> Element {
    rsx! {
        svg { width: "{size}", height: "{size}", view_box: "0 0 16 16", fill: "currentColor",
            path { d: "M3.3 1a.7.7 0 0 1 .7.7v5.15l9.95-5.744a.7.7 0 0 1 1.05.606v12.575a.7.7 0 0 1-1.05.607L4 9.149V14.3a.7.7 0 0 1-.7.7H1.7a.7.7 0 0 1-.7-.7V1.7a.7.7 0 0 1 .7-.7h1.6z" }
        }
    }
}

#[component]
pub fn NextIcon(#[props(default = 18)] size: u32) -> Element {
    rsx! {
        svg { width: "{size}", height: "{size}", view_box: "0 0 16 16", fill: "currentColor",
            path { d: "M12.7 1a.7.7 0 0 0-.7.7v5.15L2.05 1.107A.7.7 0 0 0 1 1.712v12.575a.7.7 0 0 0 1.05.607L12 9.149V14.3a.7.7 0 0 0 .7.7h1.6a.7.7 0 0 0 .7-.7V1.7a.7.7 0 0 0-.7-.7h-1.6z" }
        }
    }
}

#[component]
pub fn ShuffleIcon(#[props(default = 17)] size: u32) -> Element {
    rsx! {
        svg { width: "{size}", height: "{size}", view_box: "0 0 16 16", fill: "currentColor",
            path { d: "M13.151.922a.75.75 0 1 0-1.06 1.06L13.109 3H11.16a3.75 3.75 0 0 0-2.873 1.34l-6.173 7.356A2.25 2.25 0 0 1 .39 12.5H0V14h.391a3.75 3.75 0 0 0 2.873-1.34l6.173-7.356a2.25 2.25 0 0 1 1.724-.804h1.947l-1.017 1.018a.75.75 0 0 0 1.06 1.06L15.98 3.75zM.391 3.5H0V2h.391c1.109 0 2.16.49 2.873 1.34L4.89 5.277l-.979 1.167-1.796-2.14A2.25 2.25 0 0 0 .39 3.5z" }
            path { d: "m7.5 10.723.98-1.167.957 1.14a2.25 2.25 0 0 0 1.724.804h1.947l-1.017-1.018a.75.75 0 1 1 1.06-1.06l2.829 2.828-2.829 2.828a.75.75 0 1 1-1.06-1.06L13.109 13H11.16a3.75 3.75 0 0 1-2.873-1.34l-.787-.938z" }
        }
    }
}

#[component]
pub fn RepeatIcon(#[props(default = 16)] size: u32) -> Element {
    rsx! {
        svg { width: "{size}", height: "{size}", view_box: "0 0 16 16", fill: "currentColor",
            path { d: "M0 4.75A3.75 3.75 0 0 1 3.75 1h8.5A3.75 3.75 0 0 1 16 4.75v5a3.75 3.75 0 0 1-3.75 3.75H9.81l1.018 1.018a.75.75 0 1 1-1.06 1.06L6.939 12.75l2.829-2.828a.75.75 0 1 1 1.06 1.06L9.811 12h2.439a2.25 2.25 0 0 0 2.25-2.25v-5a2.25 2.25 0 0 0-2.25-2.25h-8.5A2.25 2.25 0 0 0 1.5 4.75v5A2.25 2.25 0 0 0 3.75 12H5v1.5H3.75A3.75 3.75 0 0 1 0 9.75z" }
        }
    }
}

#[component]
pub fn WaveIcon(#[props(default = 18)] size: u32) -> Element {
    rsx! {
        svg { width: "{size}", height: "{size}", view_box: "0 0 16 16", fill: "none", stroke: "currentColor", stroke_width: "1.5", stroke_linecap: "round", stroke_linejoin: "round",
            path { d: "M11.75 5C15.25 5 15.25 11 11.75 11 9.5 11 8.5 8.8 8 8 7.5 7.2 6.5 5 4.25 5 .75 5 .75 11 4.25 11 6.5 11 7.5 8.8 8 8 8.5 7.2 9.5 5 11.75 5z" }
        }
    }
}

#[component]
pub fn LyricsIcon(#[props(default = 17)] size: u32) -> Element {
    rsx! {
        svg { width: "{size}", height: "{size}", view_box: "0 0 16 16", fill: "currentColor",
            path { d: "M13.426 2.574a2.831 2.831 0 0 0-4.797 1.55l3.247 3.247a2.831 2.831 0 0 0 1.55-4.797zM10.5 8.118l-2.619-2.62L4.74 9.075 2.065 12.12a1.287 1.287 0 0 0 1.816 1.816l3.06-2.688 3.56-3.129zM7.12 4.094a4.331 4.331 0 1 1 4.786 4.786l-3.968 3.49-3.06 2.689a2.787 2.787 0 0 1-3.933-3.933l2.676-3.045 3.5-3.987z" }
        }
    }
}

#[component]
pub fn NowPlayingPanelIcon(#[props(default = 17)] size: u32, #[props(default = false)] filled: bool) -> Element {
    if filled {
        rsx! {
            svg { width: "{size}", height: "{size}", view_box: "0 0 16 16", fill: "currentColor",
                path { d: "M1.75 1h12.5c.967 0 1.75.784 1.75 1.75v10.5A1.75 1.75 0 0 1 14.25 15H1.75A1.75 1.75 0 0 1 0 13.25V2.75C0 1.784.784 1 1.75 1m9.446 7L6 5v6z" }
            }
        }
    } else {
        rsx! {
            svg { width: "{size}", height: "{size}", view_box: "0 0 16 16", fill: "currentColor",
                path { d: "M1.75 2.5a.25.25 0 0 0-.25.25v10.5c0 .138.112.25.25.25h12.5a.25.25 0 0 0 .25-.25V2.75a.25.25 0 0 0-.25-.25zM0 2.75C0 1.784.784 1 1.75 1h12.5c.967 0 1.75.784 1.75 1.75v10.5A1.75 1.75 0 0 1 14.25 15H1.75A1.75 1.75 0 0 1 0 13.25z" }
                path { d: "m6 5 5.196 3L6 11z" }
            }
        }
    }
}

#[component]
pub fn QueueIcon(#[props(default = 17)] size: u32) -> Element {
    rsx! {
        svg { width: "{size}", height: "{size}", view_box: "0 0 16 16", fill: "currentColor",
            path { d: "M15 15H1v-1.5h14V15zm0-4.5H1V9h14v1.5zm-14-7A2.5 2.5 0 0 1 3.5 1h9a2.5 2.5 0 0 1 0 5h-9A2.5 2.5 0 0 1 1 3.5zm2.5-1a1 1 0 0 0 0 2h9a1 1 0 1 0 0-2h-9z" }
        }
    }
}

#[component]
pub fn VolumeIcon(#[props(default = 18)] size: u32, #[props(default = 85)] level: u32, #[props(default = false)] muted: bool) -> Element {
    if muted || level == 0 {
        rsx! {
            svg { width: "{size}", height: "{size}", view_box: "0 0 16 16", fill: "currentColor",
                path { d: "M13.86 5.47a.75.75 0 0 0-1.061 0l-1.47 1.47-1.47-1.47A.75.75 0 0 0 8.8 6.53L10.269 8l-1.47 1.47a.75.75 0 1 0 1.06 1.06l1.47-1.47 1.47 1.47a.75.75 0 0 0 1.06-1.06L12.39 8l1.47-1.47a.75.75 0 0 0 0-1.06" }
                path { d: "M10.116 1.5A.75.75 0 0 0 8.991.85l-6.925 4a3.64 3.64 0 0 0-1.33 4.967 3.64 3.64 0 0 0 1.33 1.332l6.925 4a.75.75 0 0 0 1.125-.649v-1.906a4.7 4.7 0 0 1-1.5-.694v1.3L2.817 9.852a2.14 2.14 0 0 1-.781-2.92c.187-.324.456-.594.78-.782l5.8-3.35v1.3c.45-.313.956-.55 1.5-.694z" }
            }
        }
    } else if level < 35 {
        rsx! {
            svg { width: "{size}", height: "{size}", view_box: "0 0 16 16", fill: "currentColor",
                path { d: "M9.741.85a.75.75 0 0 1 .375.65v13a.75.75 0 0 1-1.125.65l-6.925-4a3.64 3.64 0 0 1-1.33-4.967 3.64 3.64 0 0 1 1.33-1.332l6.925-4a.75.75 0 0 1 .75 0zm-6.924 5.3a2.14 2.14 0 0 0 0 3.7l5.8 3.35V2.8z" }
            }
        }
    } else if level < 70 {
        rsx! {
            svg { width: "{size}", height: "{size}", view_box: "0 0 16 16", fill: "currentColor",
                path { d: "M9.741.85a.75.75 0 0 1 .375.65v13a.75.75 0 0 1-1.125.65l-6.925-4a3.64 3.64 0 0 1-1.33-4.967 3.64 3.64 0 0 1 1.33-1.332l6.925-4a.75.75 0 0 1 .75 0zm-6.924 5.3a2.14 2.14 0 0 0 0 3.7l5.8 3.35V2.8zm8.683 4.29V5.56a2.75 2.75 0 0 1 0 4.88" }
            }
        }
    } else {
        rsx! {
            svg { width: "{size}", height: "{size}", view_box: "0 0 16 16", fill: "currentColor",
                path { d: "M9.741.85a.75.75 0 0 1 .375.65v13a.75.75 0 0 1-1.125.65l-6.925-4a3.64 3.64 0 0 1-1.33-4.967 3.64 3.64 0 0 1 1.33-1.332l6.925-4a.75.75 0 0 1 .75 0zm-6.924 5.3a2.14 2.14 0 0 0 0 3.7l5.8 3.35V2.8zm8.683 4.29V5.56a2.75 2.75 0 0 1 0 4.88" }
                path { d: "M11.5 13.614a5.752 5.752 0 0 0 0-11.228v1.55a4.252 4.252 0 0 1 0 8.127z" }
            }
        }
    }
}

#[component]
pub fn FullscreenIcon(#[props(default = 16)] size: u32) -> Element {
    rsx! {
        svg { width: "{size}", height: "{size}", view_box: "0 0 16 16", fill: "currentColor",
            path { d: "M6.53 9.47a.75.75 0 0 1 0 1.06l-2.72 2.72h1.018a.75.75 0 0 1 0 1.5H1.25v-3.579a.75.75 0 0 1 1.5 0v1.018l2.72-2.72a.75.75 0 0 1 1.06 0zm2.94-2.94a.75.75 0 0 1 0-1.06l2.72-2.72h-1.018a.75.75 0 1 1 0-1.5h3.578v3.579a.75.75 0 0 1-1.5 0V3.81l-2.72 2.72a.75.75 0 0 1-1.06 0z" }
        }
    }
}

#[component]
pub fn ClockIcon(#[props(default = 15)] size: u32) -> Element {
    rsx! {
        svg { width: "{size}", height: "{size}", view_box: "0 0 16 16", fill: "currentColor",
            path { d: "M8 1.5a6.5 6.5 0 1 0 0 13 6.5 6.5 0 0 0 0-13M0 8a8 8 0 1 1 16 0A8 8 0 0 1 0 8" }
            path { d: "M8 3.25a.75.75 0 0 1 .75.75v3.25H11a.75.75 0 0 1 0 1.5H7.25V4A.75.75 0 0 1 8 3.25" }
        }
    }
}

#[component]
pub fn MoreDotsIcon(#[props(default = 18)] size: u32) -> Element {
    rsx! {
        svg { width: "{size}", height: "{size}", view_box: "0 0 16 16", fill: "currentColor",
            path { d: "M3 8a1.5 1.5 0 1 1-3 0 1.5 1.5 0 0 1 3 0zm6.5 0a1.5 1.5 0 1 1-3 0 1.5 1.5 0 0 1 3 0zM16 8a1.5 1.5 0 1 1-3 0 1.5 1.5 0 0 1 3 0z" }
        }
    }
}

#[component]
pub fn VerifiedIcon(#[props(default = 22)] size: u32) -> Element {
    rsx! {
        svg { width: "{size}", height: "{size}", view_box: "0 0 24 24",
            path {
                d: "M10.814.5a1.658 1.658 0 0 1 2.372 0l2.512 2.572 3.595-.043a1.658 1.658 0 0 1 1.678 1.678l-.043 3.595 2.572 2.512c.667.65.667 1.722 0 2.372l-2.572 2.512.043 3.595a1.658 1.658 0 0 1-1.678 1.678l-3.595-.043-2.512 2.572a1.658 1.658 0 0 1-2.372 0l-2.512-2.572-3.595.043a1.658 1.658 0 0 1-1.678-1.678l.043-3.595L.5 13.186a1.658 1.658 0 0 1 0-2.372l2.572-2.512-.043-3.595a1.658 1.658 0 0 1 1.678-1.678l3.595.043L10.814.5z",
                fill: "#3D91F4"
            }
            path {
                d: "M17.398 9.62a1 1 0 0 0-1.414-1.413l-6.011 6.01-1.894-1.893a1 1 0 0 0-1.414 1.414l3.308 3.308 7.425-7.425z",
                fill: "#FFFFFF"
            }
        }
    }
}

#[component]
pub fn SettingsIcon(#[props(default = 17)] size: u32) -> Element {
    rsx! {
        svg { width: "{size}", height: "{size}", view_box: "0 0 16 16", fill: "none", stroke: "currentColor", stroke_width: "1.5", stroke_linecap: "round", stroke_linejoin: "round",
            circle { cx: "8", cy: "8", r: "2.25" }
            path { d: "M6.78 1.11h2.44l.59 1.91a5.3 5.3 0 0 1 1.6.92l1.95-.44 1.22 2.11-1.36 1.47a5.3 5.3 0 0 1 0 1.84l1.36 1.47-1.22 2.11-1.95-.44a5.3 5.3 0 0 1-1.6.92l-.59 1.91H6.78l-.59-1.91a5.3 5.3 0 0 1-1.6-.92l-1.95.44-1.22-2.11 1.36-1.47a5.3 5.3 0 0 1 0-1.84L1.42 5.61 2.64 3.5l1.95.44a5.3 5.3 0 0 1 1.6-.92z" }
        }
    }
}

#[component]
pub fn UpdateArrowIcon(#[props(default = 15)] size: u32) -> Element {
    rsx! {
        svg { width: "{size}", height: "{size}", view_box: "0 0 16 16", fill: "currentColor",
            path { d: "M8 .94l5.53 5.53a.75.75 0 0 1-1.06 1.06L8.75 3.81V14.25a.75.75 0 0 1-1.5 0V3.81L3.53 7.53a.75.75 0 0 1-1.06-1.06z" }
        }
    }
}

#[component]
pub fn RadioIcon(#[props(default = 16)] size: u32) -> Element {
    rsx! {
        svg { width: "{size}", height: "{size}", view_box: "0 0 16 16", fill: "currentColor",
            path { d: "M8 6.5a1.5 1.5 0 1 0 0 3 1.5 1.5 0 0 0 0-3" }
            path { d: "M10.121 5.879a.75.75 0 0 1 1.061-1.061 4.5 4.5 0 0 1 0 6.364.75.75 0 0 1-1.061-1.061 3 3 0 0 0 0-4.242z" }
            path { d: "M5.879 10.121a.75.75 0 0 1-1.061 1.061 4.5 4.5 0 0 1 0-6.364.75.75 0 0 1 1.061 1.061 3 3 0 0 0 0 4.242z" }
            path { d: "M12.066 3.934a.75.75 0 0 1 1.061-1.061 7.25 7.25 0 0 1 0 10.254.75.75 0 0 1-1.061-1.061 5.75 5.75 0 0 0 0-8.132z" }
            path { d: "M3.934 12.066a.75.75 0 0 1-1.061 1.061 7.25 7.25 0 0 1 0-10.254.75.75 0 0 1 1.061 1.061 5.75 5.75 0 0 0 0 8.132z" }
        }
    }
}

#[component]
pub fn VideoClipIcon(#[props(default = 18)] size: u32) -> Element {
    rsx! {
        svg { width: "{size}", height: "{size}", view_box: "0 0 16 16", fill: "currentColor",
            path { d: "M1.75 2.5A1.75 1.75 0 0 0 0 4.25v7.5C0 12.716.784 13.5 1.75 13.5h12.5A1.75 1.75 0 0 0 16 11.75v-7.5A1.75 1.75 0 0 0 14.25 2.5zm0 1.5h12.5a.25.25 0 0 1 .25.25v7.5a.25.25 0 0 1-.25.25H1.75a.25.25 0 0 1-.25-.25v-7.5a.25.25 0 0 1 .25-.25" }
            path { d: "M6.5 5.65v4.7L10.7 8z" }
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
