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
pub fn RepeatOneIcon(#[props(default = 16)] size: u32) -> Element {
    rsx! {
        svg { width: "{size}", height: "{size}", view_box: "0 0 16 16", fill: "currentColor",
            path { d: "M0 4.75A3.75 3.75 0 0 1 3.75 1h.75v1.5h-.75A2.25 2.25 0 0 0 1.5 4.75v5A2.25 2.25 0 0 0 3.75 12H5v1.5H3.75A3.75 3.75 0 0 1 0 9.75zM12.25 2.5a2.25 2.25 0 0 1 2.25 2.25v5A2.25 2.25 0 0 1 12.25 12H9.81l1.018-1.018a.75.75 0 0 0-1.06-1.06L6.939 12.75l2.829 2.828a.75.75 0 1 0 1.06-1.06L9.811 13.5h2.439A3.75 3.75 0 0 0 16 9.75v-5A3.75 3.75 0 0 0 12.25 1h-.75v1.5z" }
            path { d: "m8 1.85.77.694H6.095V1.488q1.046-.077 1.507-.385.474-.308.583-.913h1.32V8H8z" }
            path { d: "M8.77 2.544 8 1.85v.693z" }
        }
    }
}

#[component]
pub fn WaveIcon(#[props(default = 18)] size: u32) -> Element {
    rsx! {
        svg { width: "{size}", height: "{size}", view_box: "0 0 16 16", fill: "currentColor",
            path { d: "M11.777.972c-.364 1.054-1.195 2.322-2.798 2.83-.115.036-.115.36 0 .396 1.603.508 2.434 1.775 2.798 2.83.04.114.406.114.446 0 .364-1.055 1.195-2.322 2.798-2.83.115-.036.115-.36 0-.396-1.603-.508-2.434-1.776-2.798-2.83-.04-.114-.406-.114-.446 0M5.295 4.5a.75.75 0 0 1 .747.682c.06.65.334 1.68.954 2.572.606.87 1.527 1.596 2.927 1.75a.75.75 0 0 1 0 1.491c-1.4.154-2.321.88-2.927 1.751a5.7 5.7 0 0 0-.954 2.572.75.75 0 0 1-1.493 0 5.7 5.7 0 0 0-.954-2.572c-.606-.87-1.527-1.597-2.927-1.75a.75.75 0 0 1 0-1.492c1.4-.154 2.321-.88 2.927-1.75.62-.892.894-1.922.954-2.572a.75.75 0 0 1 .746-.682" }
        }
    }
}

#[component]
pub fn SparklesIcon(#[props(default = 16)] size: u32) -> Element {
    rsx! {
        svg { width: "{size}", height: "{size}", view_box: "0 0 16 16", fill: "currentColor",
            path { d: "M11.777.972c-.364 1.054-1.195 2.322-2.798 2.83-.115.036-.115.36 0 .396 1.603.508 2.434 1.775 2.798 2.83.04.114.406.114.446 0 .364-1.055 1.195-2.322 2.798-2.83.115-.036.115-.36 0-.396-1.603-.508-2.434-1.776-2.798-2.83-.04-.114-.406-.114-.446 0M5.295 4.5a.75.75 0 0 1 .747.682c.06.65.334 1.68.954 2.572.606.87 1.527 1.596 2.927 1.75a.75.75 0 0 1 0 1.491c-1.4.154-2.321.88-2.927 1.751a5.7 5.7 0 0 0-.954 2.572.75.75 0 0 1-1.493 0 5.7 5.7 0 0 0-.954-2.572c-.606-.87-1.527-1.597-2.927-1.75a.75.75 0 0 1 0-1.492c1.4-.154 2.321-.88 2.927-1.75.62-.892.894-1.922.954-2.572a.75.75 0 0 1 .746-.682" }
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
pub fn AddToQueueIcon(#[props(default = 16)] size: u32) -> Element {
    rsx! {
        svg { width: "{size}", height: "{size}", view_box: "0 0 16 16", fill: "currentColor",
            path { d: "M16 15H2v-1.5h14zm0-4.5H2V9h14zm-8.034-6A5.5 5.5 0 0 1 7.187 6H13.5a2.5 2.5 0 0 0 0-5H7.966c.159.474.255.978.278 1.5H13.5a1 1 0 1 1 0 2zM2 2V0h1.5v2h2v1.5h-2v2H2v-2H0V2z" }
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
pub fn ExitFullscreenIcon(#[props(default = 16)] size: u32) -> Element {
    rsx! {
        svg { width: "{size}", height: "{size}", view_box: "0 0 16 16", fill: "currentColor",
            path { d: "M1.47 14.53a.75.75 0 0 1 0-1.06l2.72-2.72H3.172a.75.75 0 0 1 0-1.5h3.578v3.579a.75.75 0 0 1-1.5 0V11.81l-2.72 2.72a.75.75 0 0 1-1.06 0zm13.06-13.06a.75.75 0 0 1 0 1.06l-2.72 2.72h1.018a.75.75 0 0 1 0 1.5H9.25V3.172a.75.75 0 0 1 1.5 0V4.19l2.72-2.72a.75.75 0 0 1 1.06 0z" }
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
        svg { width: "{size}", height: "{size}", view_box: "0 0 16 16", fill: "currentColor",
            path { d: "M10.75 13.25a1.5 1.5 0 1 0 .001-2.998 1.5 1.5 0 0 0-.001 2.998m4.5-.75h-1.595a3.001 3.001 0 0 1-5.81 0H.75a.75.75 0 0 1 0-1.5h7.095a3.001 3.001 0 0 1 5.81 0h1.595a.75.75 0 0 1 0 1.5M5.353 5.747a1.5 1.5 0 1 0-.206-2.993 1.5 1.5 0 0 0 .206 2.993M15.25 5H8.155a3.001 3.001 0 0 1-5.81 0H.75a.75.75 0 0 1 0-1.5h1.595a3.001 3.001 0 0 1 5.81 0h7.095a.75.75 0 0 1 0 1.5" }
        }
    }
}

#[component]
pub fn UpdateArrowIcon(#[props(default = 15)] size: u32) -> Element {
    rsx! {
        svg { width: "{size}", height: "{size}", view_box: "0 0 16 16", fill: "currentColor",
            path { d: "M4.995 7.255a.75.75 0 0 0 1.06 0L7.25 6.061V12a.75.75 0 0 0 1.5 0V6.06l1.195 1.195a.75.75 0 1 0 1.06-1.06L8 3.189l-.528.528-.005.005-2.472 2.473a.75.75 0 0 0 0 1.06" }
            path { d: "M0 8a8 8 0 1 0 16 0A8 8 0 0 0 0 8m8 6.5a6.5 6.5 0 1 1 0-13 6.5 6.5 0 0 1 0 13" }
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
            path { d: "M1.75 1h12.5c.967 0 1.75.784 1.75 1.75v10.5A1.75 1.75 0 0 1 14.25 15H1.75A1.75 1.75 0 0 1 0 13.25V2.75C0 1.784.784 1 1.75 1m9.446 7L6 5v6z" }
        }
    }
}

#[component]
pub fn DownloadCircleIcon(
    #[props(default = 16)] size: u32,
    #[props(default = false)] downloaded: bool,
) -> Element {
    if downloaded {
        rsx! {
            svg { width: "{size}", height: "{size}", view_box: "0 0 16 16", fill: "#1DB954",
                path { d: "M0 8a8 8 0 1 1 16 0A8 8 0 0 1 0 8m8-4.75a.75.75 0 0 0-.75.75v5.94L6.055 8.744a.75.75 0 1 0-1.06 1.06L8 12.811l3.005-3.006a.75.75 0 1 0-1.06-1.06L8.75 9.939V4A.75.75 0 0 0 8 3.25" }
            }
        }
    } else {
        rsx! {
            svg { width: "{size}", height: "{size}", view_box: "0 0 16 16", fill: "currentColor",
                path { d: "M4.995 8.745a.75.75 0 0 1 1.06 0L7.25 9.939V4a.75.75 0 0 1 1.5 0v5.94l1.195-1.195a.75.75 0 1 1 1.06 1.06L8 12.811l-.528-.528-.005-.005-2.472-2.473a.75.75 0 0 1 0-1.06" }
                path { d: "M0 8a8 8 0 1 1 16 0A8 8 0 0 1 0 8m8-6.5a6.5 6.5 0 1 0 0 13 6.5 6.5 0 0 0 0-13" }
            }
        }
    }
}

#[component]
pub fn EqualizerSlidersIcon(
    #[props(default = 16)] size: u32,
    #[props(default = false)] active: bool,
) -> Element {
    if active {
        rsx! {
            svg { width: "{size}", height: "{size}", view_box: "0 0 16 16", fill: "currentColor",
                path { d: "M2.345 3.5H.75a.75.75 0 0 0 0 1.5h1.595a3.001 3.001 0 0 0 5.81 0h7.095a.75.75 0 0 0 0-1.5H8.155a3.001 3.001 0 0 0-5.81 0m5.5 7.5H.75a.75.75 0 0 0 0 1.5h7.095a3.001 3.001 0 0 0 5.81 0h1.595a.75.75 0 0 0 0-1.5h-1.595a3.001 3.001 0 0 0-5.81 0" }
            }
        }
    } else {
        rsx! {
            svg { width: "{size}", height: "{size}", view_box: "0 0 16 16", fill: "currentColor",
                path { d: "M10.75 13.25a1.5 1.5 0 1 0 .001-2.998 1.5 1.5 0 0 0-.001 2.998m4.5-.75h-1.595a3.001 3.001 0 0 1-5.81 0H.75a.75.75 0 0 1 0-1.5h7.095a3.001 3.001 0 0 1 5.81 0h1.595a.75.75 0 0 1 0 1.5M5.353 5.747a1.5 1.5 0 1 0-.206-2.993 1.5 1.5 0 0 0 .206 2.993M15.25 5H8.155a3.001 3.001 0 0 1-5.81 0H.75a.75.75 0 0 1 0-1.5h1.595a3.001 3.001 0 0 1 5.81 0h7.095a.75.75 0 0 1 0 1.5" }
            }
        }
    }
}

#[component]
pub fn StatsChartIcon(#[props(default = 16)] size: u32) -> Element {
    rsx! {
        svg { width: "{size}", height: "{size}", view_box: "0 0 16 16", fill: "currentColor",
            path { d: "M6.5.003a.75.75 0 0 0-.75.75V12.25c0 .414.336.75.75.75h3a.75.75 0 0 0 .75-.75V.753a.75.75 0 0 0-.75-.75zM7.25 11.5V1.503h1.5V11.5zM0 16h16v-1.5H0zm0-8.25A.75.75 0 0 1 .75 7h3a.75.75 0 0 1 .75.75v4.5a.75.75 0 0 1-.75.75h-3a.75.75 0 0 1-.75-.75zm1.5.75v3H3v-3zm10.75-4.504a.75.75 0 0 0-.75.75v7.5c0 .414.336.75.75.75h3a.75.75 0 0 0 .75-.75v-7.5a.75.75 0 0 0-.75-.75zm.75 7.5v-6h1.5v6z" }
        }
    }
}

#[component]
pub fn SleepTimerIcon(#[props(default = 16)] size: u32) -> Element {
    rsx! {
        svg { width: "{size}", height: "{size}", view_box: "0 0 16 16", fill: "currentColor",
            path { d: "M14.515 7.997a6.503 6.503 0 0 0-6.502-6.502.75.75 0 1 1 0-1.498 8 8 0 1 1-8 8 .75.75 0 0 1 1.5 0 6.501 6.501 0 0 0 13.002 0M4.808 2.502a.906.906 0 1 1-.906-1.57.906.906 0 0 1 .906 1.57" }
            path { d: "M7.288 3.646a.75.75 0 0 1 1.5 0v3.601h2.125a.75.75 0 1 1 0 1.5H7.288v-5.1zm-6.04 1.51a.906.906 0 1 0 .906-1.57.906.906 0 0 0-.906 1.57" }
        }
    }
}

#[component]
pub fn TrashIcon(#[props(default = 16)] size: u32) -> Element {
    rsx! {
        svg { width: "{size}", height: "{size}", view_box: "0 0 16 16", fill: "currentColor",
            path { d: "M5.25 3v-.917C5.25.933 6.183 0 7.333 0h1.334c1.15 0 2.083.933 2.083 2.083V3h4.75v1.5h-.972l-1.257 9.544A2.25 2.25 0 0 1 11.041 16H4.96a2.25 2.25 0 0 1-2.23-1.956L1.472 4.5H.5V3zm1.5-.917V3h2.5v-.917a.583.583 0 0 0-.583-.583H7.333a.583.583 0 0 0-.583.583M2.986 4.5l1.23 9.348a.75.75 0 0 0 .744.652h6.08a.75.75 0 0 0 .744-.652L13.015 4.5H2.985z" }
        }
    }
}

#[component]
pub fn SourceSwitchIcon(#[props(default = 16)] size: u32) -> Element {
    rsx! {
        svg { width: "{size}", height: "{size}", view_box: "0 0 16 16", fill: "currentColor",
            path { d: "M6 2.75C6 1.784 6.784 1 7.75 1h6.5c.966 0 1.75.784 1.75 1.75v10.5A1.75 1.75 0 0 1 14.25 15h-6.5A1.75 1.75 0 0 1 6 13.25zm1.75-.25a.25.25 0 0 0-.25.25v10.5c0 .138.112.25.25.25h6.5a.25.25 0 0 0 .25-.25V2.75a.25.25 0 0 0-.25-.25zm-6 0a.25.25 0 0 0-.25.25v6.5c0 .138.112.25.25.25H4V11H1.75A1.75 1.75 0 0 1 0 9.25v-6.5C0 1.784.784 1 1.75 1H4v1.5zM4 15H2v-1.5h2z" }
            path { d: "M13 10a2 2 0 1 1-4 0 2 2 0 0 1 4 0m-1-5a1 1 0 1 1-2 0 1 1 0 0 1 2 0" }
        }
    }
}

#[component]
pub fn CheckIcon(#[props(default = 16)] size: u32) -> Element {
    rsx! {
        svg { width: "{size}", height: "{size}", view_box: "0 0 16 16", fill: "currentColor",
            path { d: "M15.53 2.47a.75.75 0 0 1 0 1.06L4.907 14.153.47 9.716a.75.75 0 0 1 1.06-1.06l3.377 3.376L14.47 2.47a.75.75 0 0 1 1.06 0" }
        }
    }
}

#[component]
pub fn ShuffleSmartIcon(#[props(default = 16)] size: u32) -> Element {
    rsx! {
        svg { width: "{size}", height: "{size}", view_box: "0 0 16 16", fill: "currentColor",
            path { d: "M4.502 0a.637.637 0 0 1 .634.58 4.84 4.84 0 0 0 .81 2.184c.515.739 1.297 1.356 2.487 1.486a.637.637 0 0 1 0 1.267c-1.19.13-1.972.747-2.487 1.487a4.8 4.8 0 0 0-.81 2.185.637.637 0 0 1-1.268 0 4.8 4.8 0 0 0-.81-2.185C2.543 6.265 1.76 5.648.57 5.518a.637.637 0 0 1 0-1.268c1.19-.13 1.972-.747 2.487-1.486a4.84 4.84 0 0 0 .81-2.185A.637.637 0 0 1 4.502 0m4.765 11.878c.056.065.126.15.198.236l.33.397.013.015A3 3 0 0 0 12.1 13.59h1.009l-.444.443a.75.75 0 0 0 1.061 1.06l2.254-2.253-2.254-2.254a.75.75 0 0 0-1.06 1.06l.443.444H12.1a1.5 1.5 0 0 1-1.146-.533l-.004-.005-.333-.4-.288-.343-.031-.035-.02-.021-.037-.037-.974 1.16Z" }
            path { d: "M12.69 4.196a.75.75 0 0 1 1.06 0l2.254 2.254-2.254 2.254a.75.75 0 0 1-1.06-1.06l.443-.444h-1.008a1.5 1.5 0 0 0-1.15.536l-4.63 5.517c-.344.411-.982 1.021-1.822 1.021v-1.5c.122 0 .371-.124.674-.485l4.63-5.517A3 3 0 0 1 12.125 5.7h1.008l-.443-.443a.75.75 0 0 1 0-1.061" }
        }
    }
}

#[component]
pub fn UserProfileIcon(#[props(default = 16)] size: u32) -> Element {
    rsx! {
        svg { width: "{size}", height: "{size}", view_box: "0 0 16 16", fill: "currentColor",
            path { d: "M6.233.371a4.39 4.39 0 0 1 5.002 1.052c.421.459.713.992.904 1.554.143.421.263 1.173.22 1.894-.078 1.322-.638 2.408-1.399 3.316l-.127.152a.75.75 0 0 0 .201 1.13l2.209 1.275a4.75 4.75 0 0 1 2.375 4.114V16H.382v-1.143a4.75 4.75 0 0 1 2.375-4.113l2.209-1.275a.75.75 0 0 0 .201-1.13l-.126-.152c-.761-.908-1.322-1.994-1.4-3.316-.043-.721.077-1.473.22-1.894a4.35 4.35 0 0 1 .904-1.554c.411-.448.91-.807 1.468-1.052M8 1.5a2.9 2.9 0 0 0-2.13.937 2.85 2.85 0 0 0-.588 1.022c-.077.226-.175.783-.143 1.323.054.921.44 1.712 1.051 2.442l.002.001.127.153a2.25 2.25 0 0 1-.603 3.39l-2.209 1.275A3.25 3.25 0 0 0 1.902 14.5h12.196a3.25 3.25 0 0 0-1.605-2.457l-2.209-1.275a2.25 2.25 0 0 1-.603-3.39l.127-.153.002-.001c.612-.73.997-1.52 1.052-2.442.032-.54-.067-1.097-.144-1.323a2.85 2.85 0 0 0-.588-1.022A2.9 2.9 0 0 0 8 1.5" }
        }
    }
}

#[component]
pub fn LoopABIcon(#[props(default = 16)] size: u32) -> Element {
    rsx! {
        svg { width: "{size}", height: "{size}", view_box: "0 0 16 16", fill: "currentColor",
            path { d: "M1.25 2.5a.75.75 0 0 1 .75.75v9.5a.75.75 0 0 1-1.5 0v-9.5a.75.75 0 0 1 .75-.75m13.5 0a.75.75 0 0 1 .75.75v9.5a.75.75 0 0 1-1.5 0v-9.5a.75.75 0 0 1 .75-.75" }
            path { d: "M8.92 3.48a.75.75 0 0 1 1.06-1.06l2.83 2.83-2.83 2.83a.75.75 0 1 1-1.06-1.06L9.94 6H4.25a.75.75 0 0 1 0-1.5h5.69z" }
            path { d: "M7.08 12.52a.75.75 0 0 1-1.06 1.06l-2.83-2.83 2.83-2.83a.75.75 0 1 1 1.06 1.06L6.06 10h5.69a.75.75 0 0 1 0 1.5H6.06z" }
        }
    }
}

#[component]
pub fn SpeedIcon(#[props(default = 16)] size: u32) -> Element {
    rsx! {
        svg { width: "{size}", height: "{size}", view_box: "0 0 16 16", fill: "currentColor",
            path { d: "M1.505 13A7.5 7.5 0 1 1 14.495 13a.75.75 0 0 1-1.299-.75 6 6 0 1 0-10.392 0A.75.75 0 0 1 1.505 13" }
            path { d: "M7.47 9.47l3.5-3.5a.75.75 0 1 1 1.06 1.06l-3.5 3.5a.75.75 0 0 1-1.06-1.06" }
            path { d: "M8 8.4a1.6 1.6 0 1 1 0 3.2 1.6 1.6 0 0 1 0-3.2" }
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

#[component]
pub fn MusicNoteIcon(#[props(default = 20)] size: u32) -> Element {
    rsx! {
        svg { width: "{size}", height: "{size}", view_box: "0 0 24 24", fill: "currentColor",
            path { d: "M12 3v10.55A4 4 0 1 0 14 17V7h4V3h-6z" }
        }
    }
}

#[component]
pub fn TranslateIcon(#[props(default = 16)] size: u32) -> Element {
    rsx! {
        svg { width: "{size}", height: "{size}", view_box: "0 0 24 24", fill: "currentColor",
            path { d: "M12.87 15.07l-2.54-2.51.03-.03A17.52 17.52 0 0 0 14.07 6H17V4h-7V2H8v2H1v1.99h11.17C11.5 7.92 10.44 9.75 9 11.35 8.07 10.32 7.3 9.19 6.69 8h-2c.73 1.63 1.73 3.17 2.98 4.56l-5.09 5.02L4 19l5-5 3.11 3.11zM18.5 10h-2L12 22h2l1.12-3h4.75L21 22h2zm-2.62 7l1.62-4.33L19.12 17z" }
        }
    }
}

#[component]
pub fn ShareCardIcon(#[props(default = 16)] size: u32) -> Element {
    rsx! {
        svg { width: "{size}", height: "{size}", view_box: "0 0 16 16", fill: "currentColor",
            path { d: "M8.53.47a.75.75 0 0 0-1.06 0L4.22 3.72a.75.75 0 1 0 1.06 1.06l1.97-1.97v7.44a.75.75 0 0 0 1.5 0V2.81l1.97 1.97a.75.75 0 1 0 1.06-1.06z" }
            path { d: "M1.75 7.5a.75.75 0 0 1 .75.75v5c0 .138.112.25.25.25h10.5a.25.25 0 0 0 .25-.25v-5a.75.75 0 0 1 1.5 0v5A1.75 1.75 0 0 1 13.25 15H2.75A1.75 1.75 0 0 1 1 13.25v-5a.75.75 0 0 1 .75-.75" }
        }
    }
}

#[component]
pub fn FolderMusicIcon(#[props(default = 16)] size: u32) -> Element {
    rsx! {
        svg { width: "{size}", height: "{size}", view_box: "0 0 24 24", fill: "currentColor",
            path { d: "M3.75 4A1.75 1.75 0 0 0 2 5.75v12.5C2 19.216 2.784 20 3.75 20h16.5A1.75 1.75 0 0 0 22 18.25V8.75A1.75 1.75 0 0 0 20.25 7h-7.88l-1.5-2a2 2 0 0 0-1.6-.8zm0 1.75h5.52a.25.25 0 0 1 .2.1l1.5 2a1.75 1.75 0 0 0 1.4.7h7.88v9.7H3.75z" }
            path { d: "M13.15 15.5a1.9 1.9 0 1 1-3.8 0 1.9 1.9 0 0 1 3.8 0" }
            path { d: "M11.75 15.5v-5.15a.75.75 0 0 1 .96-.72l2.75.8a.75.75 0 0 1 .54.72v1.2a.75.75 0 0 1-.96.72l-1.89-.55v2.98z" }
        }
    }
}

#[component]
pub fn CinemaIcon(#[props(default = 18)] size: u32) -> Element {
    rsx! {
        svg { width: "{size}", height: "{size}", view_box: "0 0 24 24", fill: "currentColor",
            path { d: "M4 4a2 2 0 0 0-2 2v12a2 2 0 0 0 2 2h16a2 2 0 0 0 2-2V6a2 2 0 0 0-2-2H4zm0 2h2v2H4V6zm14 0h2v2h-2V6zM4 11h2v2H4v-2zm14 0h2v2h-2v-2zM4 16h2v2H4v-2zm14 0h2v2h-2v-2zM9.5 8.6l6.2 3.4-6.2 3.4V8.6z" }
        }
    }
}

#[component]
pub fn PipIcon(#[props(default = 16)] size: u32) -> Element {
    rsx! {
        svg { width: "{size}", height: "{size}", view_box: "0 0 24 24", fill: "currentColor",
            path { d: "M3 5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5zm2 0v14h14V5H5zm6 7a1 1 0 0 1 1-1h5a1 1 0 0 1 1 1v4a1 1 0 0 1-1 1h-5a1 1 0 0 1-1-1v-4z" }
        }
    }
}

#[component]
pub fn Audio8dIcon(#[props(default = 16)] size: u32) -> Element {
    rsx! {
        svg { width: "{size}", height: "{size}", view_box: "0 0 24 24", fill: "currentColor",
            path { d: "M12 3.5a6.5 6.5 0 0 0-6.5 6.5v3.5a2 2 0 0 0 2 2h1a1 1 0 0 0 1-1v-3a1 1 0 0 0-1-1H7.2V10a4.8 4.8 0 0 1 9.6 0v.5h-1.3a1 1 0 0 0-1 1v3a1 1 0 0 0 1 1h1a2 2 0 0 0 2-2V10A6.5 6.5 0 0 0 12 3.5" }
            path { d: "M4.1 13.9c-1.5.75-2.35 1.7-2.35 2.75 0 2.45 4.55 4.35 10.25 4.35s10.25-1.9 10.25-4.35c0-1.05-.85-2-2.35-2.75a.75.75 0 1 0-.68 1.34c1.05.53 1.53 1.07 1.53 1.41 0 1.33-3.67 2.85-8.75 2.85s-8.75-1.52-8.75-2.85c0-.34.48-.88 1.53-1.41a.75.75 0 0 0-.68-1.34" }
            path { d: "M13.6 20.25a1.6 1.6 0 1 1-3.2 0 1.6 1.6 0 0 1 3.2 0" }
        }
    }
}
