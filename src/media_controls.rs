//! OS media controls & hardware media keys integration.
//! Uses Windows SMTC via `souvlaki` on Windows and clean no-op stubs on other platforms.

/// Inbound hardware/OS media key events polled by the UI/player loop.
#[derive(Clone, Debug, PartialEq)]
pub enum MediaKeyEvent {
    Play,
    Pause,
    Toggle,
    Next,
    Previous,
    Stop,
    SeekTo(f64),
}

/// Starts the dedicated OS media controls thread (idempotent).
pub fn init() {
    imp::init();
}

/// Drains all queued media key events without blocking.
pub fn poll_events() -> Vec<MediaKeyEvent> {
    imp::poll_events()
}

/// Updates the OS media overlay metadata (title, artist, album, cover art, duration).
pub fn set_metadata(
    title: &str,
    artist: &str,
    album: &str,
    cover_url: &str,
    duration_sec: u64,
) {
    imp::set_metadata(title, artist, album, cover_url, duration_sec);
}

/// Updates the OS media playback state and timeline position (in seconds).
pub fn set_playback(is_playing: bool, position_sec: f64) {
    imp::set_playback(is_playing, position_sec);
}

/// Marks media playback as stopped in the OS media overlay.
pub fn set_stopped() {
    imp::set_stopped();
}

#[cfg(target_os = "windows")]
mod imp {
    use std::collections::VecDeque;
    use std::ffi::c_void;
    use std::sync::{Mutex, OnceLock};
    use std::time::Duration;

    use souvlaki::{
        MediaControlEvent, MediaControls, MediaMetadata, MediaPlayback, MediaPosition,
        PlatformConfig,
    };
    use windows::core::w;
    use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, WPARAM};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, DispatchMessageW, GetMessageW, PostMessageW,
        TranslateMessage, MSG, WINDOW_EX_STYLE, WINDOW_STYLE, WM_USER,
    };

    use super::MediaKeyEvent;

    const WM_SMTC_CMD: u32 = WM_USER + 1;
    const MAX_QUEUED_EVENTS: usize = 64;
    const MAX_QUEUED_CMDS: usize = 64;

    enum SmtcCmd {
        SetMetadata {
            title: String,
            artist: String,
            album: String,
            cover_url: String,
            duration_sec: u64,
        },
        SetPlayback {
            is_playing: bool,
            position_sec: f64,
        },
        SetStopped,
    }

    struct OutboundState {
        /// Raw `HWND` pointer cast to `usize` (0 until created or after teardown).
        hwnd_raw: usize,
        /// Permanently true if SMTC/window initialization failed so we drop future commands.
        failed: bool,
        cmds: VecDeque<SmtcCmd>,
    }

    static STARTED: OnceLock<()> = OnceLock::new();
    static INBOUND_EVENTS: OnceLock<Mutex<VecDeque<MediaKeyEvent>>> = OnceLock::new();
    static OUTBOUND: OnceLock<Mutex<OutboundState>> = OnceLock::new();

    fn inbound_queue() -> &'static Mutex<VecDeque<MediaKeyEvent>> {
        INBOUND_EVENTS.get_or_init(|| Mutex::new(VecDeque::new()))
    }

    fn outbound_state() -> &'static Mutex<OutboundState> {
        OUTBOUND.get_or_init(|| {
            Mutex::new(OutboundState {
                hwnd_raw: 0,
                failed: false,
                cmds: VecDeque::new(),
            })
        })
    }

    pub fn init() {
        STARTED.get_or_init(|| {
            let _ = std::thread::Builder::new()
                .name("spotirust-smtc".to_string())
                .spawn(smtc_thread_main);
        });
    }

    pub fn poll_events() -> Vec<MediaKeyEvent> {
        match inbound_queue().lock() {
            Ok(mut q) => q.drain(..).collect(),
            Err(poisoned) => poisoned.into_inner().drain(..).collect(),
        }
    }

    pub fn set_metadata(
        title: &str,
        artist: &str,
        album: &str,
        cover_url: &str,
        duration_sec: u64,
    ) {
        init();
        enqueue_cmd(SmtcCmd::SetMetadata {
            title: title.to_string(),
            artist: artist.to_string(),
            album: album.to_string(),
            cover_url: cover_url.to_string(),
            duration_sec,
        });
    }

    pub fn set_playback(is_playing: bool, position_sec: f64) {
        init();
        enqueue_cmd(SmtcCmd::SetPlayback {
            is_playing,
            position_sec,
        });
    }

    pub fn set_stopped() {
        init();
        enqueue_cmd(SmtcCmd::SetStopped);
    }

    fn enqueue_cmd(cmd: SmtcCmd) {
        let hwnd_raw = {
            let mut state = match outbound_state().lock() {
                Ok(s) => s,
                Err(poisoned) => poisoned.into_inner(),
            };
            if state.failed {
                return;
            }
            if state.cmds.len() >= MAX_QUEUED_CMDS {
                state.cmds.pop_front();
            }
            state.cmds.push_back(cmd);
            state.hwnd_raw
        };

        if hwnd_raw != 0 {
            // SAFETY: `hwnd_raw` is a live HWND owned by the SMTC thread; `PostMessageW`
            // is thread-safe and returns an error harmlessly if the window has closed.
            unsafe {
                let _ = PostMessageW(
                    HWND(hwnd_raw as *mut c_void),
                    WM_SMTC_CMD,
                    WPARAM(0),
                    LPARAM(0),
                );
            }
        }
    }

    fn drain_outbound_cmds() -> Vec<SmtcCmd> {
        let mut state = match outbound_state().lock() {
            Ok(s) => s,
            Err(poisoned) => poisoned.into_inner(),
        };
        state.cmds.drain(..).collect()
    }

    fn mark_failed() {
        let mut state = match outbound_state().lock() {
            Ok(s) => s,
            Err(poisoned) => poisoned.into_inner(),
        };
        state.hwnd_raw = 0;
        state.failed = true;
        state.cmds.clear();
    }

    fn create_hidden_smtc_window() -> Option<HWND> {
        // SAFETY: Creating a hidden top-level window using the predefined User32 `"STATIC"`
        // class (without `WS_VISIBLE` and never calling `ShowWindow`) requires no custom
        // `WNDCLASSW` registration and satisfies `ISystemMediaTransportControlsInterop::GetForWindow`,
        // which requires a top-level HWND owned by the calling process (not `HWND_MESSAGE`).
        unsafe {
            let hmodule = GetModuleHandleW(None).ok()?;
            let hwnd = CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                w!("STATIC"),
                w!("SpotiRust"),
                WINDOW_STYLE::default(),
                0,
                0,
                0,
                0,
                None,
                None,
                HINSTANCE::from(hmodule),
                None,
            )
            .ok()?;

            if hwnd.is_invalid() {
                None
            } else {
                Some(hwnd)
            }
        }
    }

    fn apply_cmd(controls: &mut MediaControls, cmd: SmtcCmd) {
        match cmd {
            SmtcCmd::SetMetadata {
                title,
                artist,
                album,
                cover_url,
                duration_sec,
            } => {
                let valid_cover = if cover_url.starts_with("http://")
                    || cover_url.starts_with("https://")
                {
                    Some(cover_url.as_str())
                } else {
                    None
                };
                let duration = (duration_sec > 0).then(|| Duration::from_secs(duration_sec));
                let metadata = MediaMetadata {
                    title: Some(title.as_str()),
                    artist: Some(artist.as_str()),
                    album: Some(album.as_str()),
                    cover_url: valid_cover,
                    duration,
                };
                if controls.set_metadata(metadata).is_err() && valid_cover.is_some() {
                    // Retry without thumbnail URI if WinRT rejected the remote URL.
                    let _ = controls.set_metadata(MediaMetadata {
                        title: Some(title.as_str()),
                        artist: Some(artist.as_str()),
                        album: Some(album.as_str()),
                        cover_url: None,
                        duration,
                    });
                }
            }
            SmtcCmd::SetPlayback {
                is_playing,
                position_sec,
            } => {
                let safe_pos = if position_sec.is_finite() && position_sec >= 0.0 {
                    position_sec
                } else {
                    0.0
                };
                let progress = Some(MediaPosition(Duration::from_secs_f64(safe_pos)));
                let playback = if is_playing {
                    MediaPlayback::Playing { progress }
                } else {
                    MediaPlayback::Paused { progress }
                };
                let _ = controls.set_playback(playback);
            }
            SmtcCmd::SetStopped => {
                let _ = controls.set_playback(MediaPlayback::Stopped);
            }
        }
    }

    fn smtc_thread_main() {
        let Some(hwnd) = create_hidden_smtc_window() else {
            mark_failed();
            return;
        };

        let config = PlatformConfig {
            dbus_name: "spotirust",
            display_name: "SpotiRust",
            hwnd: Some(hwnd.0 as *mut c_void),
        };

        let Ok(mut controls) = MediaControls::new(config) else {
            // SAFETY: `hwnd` was created on this thread and has not yet been destroyed.
            unsafe {
                let _ = DestroyWindow(hwnd);
            }
            mark_failed();
            return;
        };

        let attach_res = controls.attach(move |event: MediaControlEvent| {
            let mapped = match event {
                MediaControlEvent::Play => Some(MediaKeyEvent::Play),
                MediaControlEvent::Pause => Some(MediaKeyEvent::Pause),
                MediaControlEvent::Toggle => Some(MediaKeyEvent::Toggle),
                MediaControlEvent::Next => Some(MediaKeyEvent::Next),
                MediaControlEvent::Previous => Some(MediaKeyEvent::Previous),
                MediaControlEvent::Stop => Some(MediaKeyEvent::Stop),
                MediaControlEvent::SetPosition(MediaPosition(dur)) => {
                    Some(MediaKeyEvent::SeekTo(dur.as_secs_f64()))
                }
                _ => None,
            };

            if let Some(ev) = mapped {
                let mut q = match inbound_queue().lock() {
                    Ok(q) => q,
                    Err(poisoned) => poisoned.into_inner(),
                };
                if q.len() >= MAX_QUEUED_EVENTS {
                    q.pop_front();
                }
                q.push_back(ev);
            }
        });

        if attach_res.is_err() {
            drop(controls);
            // SAFETY: `hwnd` was created on this thread and `controls` has been dropped.
            unsafe {
                let _ = DestroyWindow(hwnd);
            }
            mark_failed();
            return;
        }

        // Publish `hwnd_raw` and drain any commands queued before initialization finished
        // under the same mutex so no wakeup can ever be missed.
        let initial_cmds: Vec<SmtcCmd> = {
            let mut state = match outbound_state().lock() {
                Ok(s) => s,
                Err(poisoned) => poisoned.into_inner(),
            };
            state.hwnd_raw = hwnd.0 as usize;
            state.cmds.drain(..).collect()
        };

        for cmd in initial_cmds {
            apply_cmd(&mut controls, cmd);
        }

        // Pump Win32 messages on the SMTC HWND thread so Windows delivers SMTC events
        // and custom `WM_SMTC_CMD` notifications immediately without busy-polling.
        let mut msg = MSG::default();
        // SAFETY: Standard Win32 message loop for the current thread's message queue.
        unsafe {
            while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
                if msg.message == WM_SMTC_CMD {
                    for cmd in drain_outbound_cmds() {
                        apply_cmd(&mut controls, cmd);
                    }
                } else {
                    let _ = TranslateMessage(&msg);
                    let _ = DispatchMessageW(&msg);
                }
            }
        }

        // Clear handle before tearing down `controls` and destroying `hwnd`.
        {
            let mut state = match outbound_state().lock() {
                Ok(s) => s,
                Err(poisoned) => poisoned.into_inner(),
            };
            state.hwnd_raw = 0;
        }

        drop(controls);

        // SAFETY: `hwnd` was created on this thread and `controls` has been detached/dropped.
        unsafe {
            let _ = DestroyWindow(hwnd);
        }
    }
}

#[cfg(not(target_os = "windows"))]
mod imp {
    use super::MediaKeyEvent;

    pub fn init() {}

    pub fn poll_events() -> Vec<MediaKeyEvent> {
        Vec::new()
    }

    pub fn set_metadata(
        _title: &str,
        _artist: &str,
        _album: &str,
        _cover_url: &str,
        _duration_sec: u64,
    ) {
    }

    pub fn set_playback(_is_playing: bool, _position_sec: f64) {}

    pub fn set_stopped() {}
}
