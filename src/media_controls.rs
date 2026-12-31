//! OS media controls & hardware media keys integration.
//! Uses Windows SMTC via `souvlaki` on Windows and clean no-op stubs on other platforms.

/// Inbound hardware/OS media key events polled by the UI/player loop.
#[derive(Clone, Debug, PartialEq)]
pub enum MediaKeyEvent {
    Play,
    Pause,
    #[allow(dead_code)]
    OsInterruptPause,
    #[allow(dead_code)]
    OsInterruptResume,
    #[allow(dead_code)]
    AppDidBecomeActive,
    #[allow(dead_code)]
    DeckPlaying(u64),
    #[allow(dead_code)]
    DeckPaused(u64),
    #[allow(dead_code)]
    AvTime { gen: u64, cur_sec: f64, dur_sec: f64 },
    #[allow(dead_code)]
    AvPlaying(u64),
    #[allow(dead_code)]
    AvWaiting(u64),
    #[allow(dead_code)]
    AvPaused { gen: u64, user_paused: bool },
    #[allow(dead_code)]
    AvGaplessAdvanced { gen: u64, track_id: String },
    #[allow(dead_code)]
    AvTrackEnded { gen: u64, track_id: String },
    #[allow(dead_code)]
    AvError { gen: u64, message: String },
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
#[allow(dead_code)]
pub fn set_metadata(
    title: &str,
    artist: &str,
    album: &str,
    cover_url: &str,
    duration_sec: u64,
) {
    imp::set_track_metadata(0, "", title, artist, album, cover_url, duration_sec);
}

/// Generation-guarded metadata update so stale track metadata can never overwrite a newer track.
pub fn set_track_metadata(
    gen: u64,
    track_id: &str,
    title: &str,
    artist: &str,
    album: &str,
    cover_url: &str,
    duration_sec: u64,
) {
    imp::set_track_metadata(gen, track_id, title, artist, album, cover_url, duration_sec);
}

/// Pre-caches next (`is_next = true`) or previous (`is_next = false`) track metadata & cover art
/// in the native iOS layer so Lock Screen `nextTrackCommand` / `previousTrackCommand` updates
/// `MPNowPlayingInfoCenter` immediately at t=0ms without waiting for async resolve.
pub fn set_upcoming_metadata(
    is_next: bool,
    title: &str,
    artist: &str,
    album: &str,
    cover_url: &str,
    duration_sec: u64,
) {
    imp::set_upcoming_metadata(is_next, title, artist, album, cover_url, duration_sec);
}

/// Updates the OS media playback state and timeline position (in seconds).
#[allow(dead_code)]
pub fn set_playback(is_playing: bool, position_sec: f64) {
    imp::set_playback(is_playing, position_sec);
}

/// Updates playback state, position, optional duration, and (on iOS) optionally re-asserts
/// MPRemoteCommandCenter + MPNowPlayingInfoCenter priority over WKWebView after short delays.
#[allow(dead_code)]
pub fn set_playback_ex(is_playing: bool, position_sec: f64, duration_sec: f64, force_enforce: bool) {
    imp::set_track_playback(0, "", is_playing, position_sec, duration_sec, force_enforce);
}

/// Generation-guarded playback state update (strictly tied to active `gen` and `track_id`).
pub fn set_track_playback(
    gen: u64,
    track_id: &str,
    is_playing: bool,
    position_sec: f64,
    duration_sec: f64,
    force_enforce: bool,
) {
    imp::set_track_playback(
        gen,
        track_id,
        is_playing,
        position_sec,
        duration_sec,
        force_enforce,
    );
}

/// Marks media playback as stopped in the OS media overlay.
pub fn set_stopped() {
    imp::set_stopped();
}

/// Triggers native tactile haptic feedback on iOS (`0` = light, `1` = medium, `2` = selection).
pub fn trigger_haptic(style: u8) {
    imp::trigger_haptic(style);
}

/// Acquires/renews the iOS background resolve task (`SpotiRustBgResolve`) across track transitions.
pub fn begin_bg_resolve_task() {
    imp::begin_bg_resolve_task();
}

/// Releases the iOS background resolve task (`SpotiRustBgResolve`) when playback stops or fails.
pub fn end_bg_resolve_task() {
    imp::end_bg_resolve_task();
}

/// Notifies native iOS audio/PiP layer whether full-screen Cinema video playback is active
/// so `AVAudioSessionCategoryPlayback` stays active for PiP and background transitions never pause video.
pub fn set_cinema_active(active: bool) {
    #[cfg(target_os = "ios")]
    imp::set_cinema_active(active);
    #[cfg(not(target_os = "ios"))]
    {
        let _ = active;
    }
}

/// Native iOS `AVQueuePlayer` playback controls (no-ops on non-iOS platforms where `window.__spDeck` is used).
#[allow(dead_code)]
pub fn av_play(url: &str, play_gen: u64, track_id: &str) {
    #[cfg(target_os = "ios")]
    imp::av_play(url, play_gen, track_id);
    #[cfg(not(target_os = "ios"))]
    {
        let _ = (url, play_gen, track_id);
    }
}

#[allow(dead_code)]
pub fn av_preload_next(url: &str, track_id: &str) {
    #[cfg(target_os = "ios")]
    imp::av_preload_next(url, track_id);
    #[cfg(not(target_os = "ios"))]
    {
        let _ = (url, track_id);
    }
}

#[allow(dead_code)]
pub fn av_clear_preload() {
    #[cfg(target_os = "ios")]
    imp::av_preload_next("", "");
}

#[allow(dead_code)]
pub fn av_pause() {
    #[cfg(target_os = "ios")]
    imp::av_pause();
}

#[allow(dead_code)]
pub fn av_resume() {
    #[cfg(target_os = "ios")]
    imp::av_resume();
}

#[allow(dead_code)]
pub fn av_seek(seconds: f64) {
    #[cfg(target_os = "ios")]
    imp::av_seek(seconds);
    #[cfg(not(target_os = "ios"))]
    {
        let _ = seconds;
    }
}

#[allow(dead_code)]
pub fn av_stop() {
    #[cfg(target_os = "ios")]
    imp::av_stop();
}

#[allow(dead_code)]
pub fn av_set_rate(rate: f64) {
    #[cfg(target_os = "ios")]
    imp::av_set_rate(rate);
    #[cfg(not(target_os = "ios"))]
    {
        let _ = rate;
    }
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

    pub fn set_track_metadata(
        _gen: u64,
        _track_id: &str,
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

    pub fn set_upcoming_metadata(
        _is_next: bool,
        _title: &str,
        _artist: &str,
        _album: &str,
        _cover_url: &str,
        _duration_sec: u64,
    ) {
    }

    pub fn set_playback(is_playing: bool, position_sec: f64) {
        init();
        enqueue_cmd(SmtcCmd::SetPlayback {
            is_playing,
            position_sec,
        });
    }

    pub fn set_track_playback(
        _gen: u64,
        _track_id: &str,
        is_playing: bool,
        position_sec: f64,
        _duration_sec: f64,
        _force_enforce: bool,
    ) {
        set_playback(is_playing, position_sec);
    }

    pub fn set_stopped() {
        init();
        enqueue_cmd(SmtcCmd::SetStopped);
    }

    pub fn trigger_haptic(_style: u8) {}

    pub fn begin_bg_resolve_task() {}

    pub fn end_bg_resolve_task() {}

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

#[cfg(target_os = "ios")]
mod imp {
    use super::MediaKeyEvent;
    use std::ffi::{CStr, CString};
    use std::os::raw::{c_char, c_int};

    extern "C" {
        fn spotirust_ios_media_init();
        fn spotirust_ios_media_set_track_metadata(
            gen: u64,
            track_id_utf8: *const c_char,
            title_utf8: *const c_char,
            artist_utf8: *const c_char,
            album_utf8: *const c_char,
            cover_url_utf8: *const c_char,
            duration_sec: f64,
        );
        fn spotirust_ios_media_set_upcoming_metadata(
            is_next: c_int,
            title_utf8: *const c_char,
            artist_utf8: *const c_char,
            album_utf8: *const c_char,
            cover_url_utf8: *const c_char,
            duration_sec: f64,
        );
        fn spotirust_ios_media_set_playback(is_playing: c_int, position_sec: f64);
        fn spotirust_ios_media_set_track_playback_ex(
            gen: u64,
            track_id_utf8: *const c_char,
            is_playing: c_int,
            position_sec: f64,
            duration_sec: f64,
            force_enforce: c_int,
        );
        fn spotirust_ios_media_set_stopped();
        fn spotirust_ios_media_pop_event() -> *mut c_char;
        fn spotirust_ios_free_str(ptr: *mut c_char);
        fn spotirust_ios_haptic(style: c_int);
        fn spotirust_ios_begin_bg_resolve_task();
        fn spotirust_ios_end_bg_resolve_task();
        fn spotirust_av_play(url_utf8: *const c_char, play_gen: u64, track_id_utf8: *const c_char);
        fn spotirust_av_preload_next(url_utf8: *const c_char, track_id_utf8: *const c_char);
        fn spotirust_av_pause();
        fn spotirust_av_resume();
        fn spotirust_av_seek(seconds: f64);
        fn spotirust_av_stop();
        fn spotirust_av_set_rate(rate: f64);
        fn spotirust_ios_set_cinema_active(active: c_int);
    }

    pub fn set_cinema_active(active: bool) {
        unsafe {
            spotirust_ios_set_cinema_active(if active { 1 } else { 0 });
        }
    }

    pub fn init() {
        unsafe {
            spotirust_ios_media_init();
        }
    }

    pub fn poll_events() -> Vec<MediaKeyEvent> {
        let mut out = Vec::new();
        loop {
            let ev_str = unsafe {
                let ptr = spotirust_ios_media_pop_event();
                if ptr.is_null() {
                    break;
                }
                let s = CStr::from_ptr(ptr).to_string_lossy().into_owned();
                spotirust_ios_free_str(ptr);
                s
            };
            let mapped = match ev_str.trim() {
                "play" => Some(MediaKeyEvent::Play),
                "pause" => Some(MediaKeyEvent::Pause),
                "os_pause" => Some(MediaKeyEvent::OsInterruptPause),
                "os_resume" => Some(MediaKeyEvent::OsInterruptResume),
                "app_active" => Some(MediaKeyEvent::AppDidBecomeActive),
                "toggle" => Some(MediaKeyEvent::Toggle),
                "next" => Some(MediaKeyEvent::Next),
                "prev" => Some(MediaKeyEvent::Previous),
                "stop" => Some(MediaKeyEvent::Stop),
                other => {
                    if let Some(rest) = other.strip_prefix("av_time:") {
                        let mut parts = rest.split(':');
                        let g = parts.next().and_then(|v| v.parse::<u64>().ok()).unwrap_or(0);
                        let cur = parts.next().and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0);
                        let dur = parts.next().and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0);
                        if g > 0 && cur.is_finite() && dur.is_finite() {
                            Some(MediaKeyEvent::AvTime { gen: g, cur_sec: cur, dur_sec: dur })
                        } else {
                            None
                        }
                    } else if let Some(rest) = other.strip_prefix("av_status:") {
                        let mut parts = rest.split(':');
                        let g = parts.next().and_then(|v| v.parse::<u64>().ok()).unwrap_or(0);
                        let st = parts.next().unwrap_or("");
                        let up = parts.next().map(|v| v == "1").unwrap_or(false);
                        if g == 0 {
                            None
                        } else {
                            match st {
                                "playing" => Some(MediaKeyEvent::AvPlaying(g)),
                                "waiting" => Some(MediaKeyEvent::AvWaiting(g)),
                                "paused" => Some(MediaKeyEvent::AvPaused { gen: g, user_paused: up }),
                                _ => None,
                            }
                        }
                    } else if let Some(rest) = other.strip_prefix("av_gapless:") {
                        if let Some((g_s, tid_s)) = rest.split_once(':') {
                            g_s.parse::<u64>().ok().map(|g| MediaKeyEvent::AvGaplessAdvanced {
                                gen: g,
                                track_id: tid_s.to_string(),
                            })
                        } else {
                            None
                        }
                    } else if let Some(rest) = other.strip_prefix("av_ended:") {
                        if let Some((g_s, tid_s)) = rest.split_once(':') {
                            g_s.parse::<u64>().ok().map(|g| MediaKeyEvent::AvTrackEnded {
                                gen: g,
                                track_id: tid_s.to_string(),
                            })
                        } else {
                            None
                        }
                    } else if let Some(rest) = other.strip_prefix("av_error:") {
                        if let Some((g_s, msg_s)) = rest.split_once(':') {
                            g_s.parse::<u64>().ok().map(|g| MediaKeyEvent::AvError {
                                gen: g,
                                message: msg_s.to_string(),
                            })
                        } else {
                            None
                        }
                    } else if let Some(g) = other
                        .strip_prefix("deck_playing:")
                        .and_then(|v| v.parse::<u64>().ok())
                    {
                        Some(MediaKeyEvent::DeckPlaying(g))
                    } else if let Some(g) = other
                        .strip_prefix("deck_paused:")
                        .and_then(|v| v.parse::<u64>().ok())
                    {
                        Some(MediaKeyEvent::DeckPaused(g))
                    } else {
                        other
                            .strip_prefix("seek:")
                            .and_then(|v| v.parse::<f64>().ok())
                            .filter(|v| v.is_finite() && *v >= 0.0)
                            .map(MediaKeyEvent::SeekTo)
                    }
                }
            };
            if let Some(ev) = mapped {
                out.push(ev);
            }
        }
        out
    }

    pub fn set_track_metadata(
        gen: u64,
        track_id: &str,
        title: &str,
        artist: &str,
        album: &str,
        cover_url: &str,
        duration_sec: u64,
    ) {
        let Ok(c_tid) = CString::new(track_id) else {
            return;
        };
        let Ok(c_title) = CString::new(title) else {
            return;
        };
        let Ok(c_artist) = CString::new(artist) else {
            return;
        };
        let Ok(c_album) = CString::new(album) else {
            return;
        };
        let Ok(c_cover) = CString::new(cover_url) else {
            return;
        };
        unsafe {
            spotirust_ios_media_set_track_metadata(
                gen,
                c_tid.as_ptr(),
                c_title.as_ptr(),
                c_artist.as_ptr(),
                c_album.as_ptr(),
                c_cover.as_ptr(),
                duration_sec as f64,
            );
        }
    }

    pub fn set_upcoming_metadata(
        is_next: bool,
        title: &str,
        artist: &str,
        album: &str,
        cover_url: &str,
        duration_sec: u64,
    ) {
        let Ok(c_title) = CString::new(title) else {
            return;
        };
        let Ok(c_artist) = CString::new(artist) else {
            return;
        };
        let Ok(c_album) = CString::new(album) else {
            return;
        };
        let Ok(c_cover) = CString::new(cover_url) else {
            return;
        };
        unsafe {
            spotirust_ios_media_set_upcoming_metadata(
                if is_next { 1 } else { 0 },
                c_title.as_ptr(),
                c_artist.as_ptr(),
                c_album.as_ptr(),
                c_cover.as_ptr(),
                duration_sec as f64,
            );
        }
    }

    pub fn set_playback(is_playing: bool, position_sec: f64) {
        unsafe {
            spotirust_ios_media_set_playback(if is_playing { 1 } else { 0 }, position_sec);
        }
    }

    pub fn set_track_playback(
        gen: u64,
        track_id: &str,
        is_playing: bool,
        position_sec: f64,
        duration_sec: f64,
        force_enforce: bool,
    ) {
        let Ok(c_tid) = CString::new(track_id) else {
            return;
        };
        unsafe {
            spotirust_ios_media_set_track_playback_ex(
                gen,
                c_tid.as_ptr(),
                if is_playing { 1 } else { 0 },
                position_sec,
                duration_sec,
                if force_enforce { 1 } else { 0 },
            );
        }
    }

    pub fn set_stopped() {
        unsafe {
            spotirust_ios_media_set_stopped();
        }
    }

    pub fn trigger_haptic(style: u8) {
        unsafe {
            spotirust_ios_haptic(style as c_int);
        }
    }

    pub fn begin_bg_resolve_task() {
        unsafe {
            spotirust_ios_begin_bg_resolve_task();
        }
    }

    pub fn end_bg_resolve_task() {
        unsafe {
            spotirust_ios_end_bg_resolve_task();
        }
    }

    pub fn av_play(url: &str, play_gen: u64, track_id: &str) {
        let Ok(c_url) = CString::new(url) else {
            return;
        };
        let Ok(c_tid) = CString::new(track_id) else {
            return;
        };
        unsafe {
            spotirust_av_play(c_url.as_ptr(), play_gen, c_tid.as_ptr());
        }
    }

    pub fn av_preload_next(url: &str, track_id: &str) {
        let Ok(c_url) = CString::new(url) else {
            return;
        };
        let Ok(c_tid) = CString::new(track_id) else {
            return;
        };
        unsafe {
            spotirust_av_preload_next(c_url.as_ptr(), c_tid.as_ptr());
        }
    }

    pub fn av_pause() {
        unsafe {
            spotirust_av_pause();
        }
    }

    pub fn av_resume() {
        unsafe {
            spotirust_av_resume();
        }
    }

    pub fn av_seek(seconds: f64) {
        unsafe {
            spotirust_av_seek(seconds);
        }
    }

    pub fn av_stop() {
        unsafe {
            spotirust_av_stop();
        }
    }

    pub fn av_set_rate(rate: f64) {
        unsafe {
            spotirust_av_set_rate(rate);
        }
    }
}

#[cfg(target_os = "android")]
mod imp {
    use super::MediaKeyEvent;
    use serde::Serialize;
    use std::collections::VecDeque;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::{Mutex, OnceLock};

    const BRIDGE_ADDR: &str = "127.0.0.1:41937";
    const MAX_QUEUED_EVENTS: usize = 64;

    #[derive(Clone, Default, Serialize)]
    struct AndroidMediaState {
        title: String,
        artist: String,
        album: String,
        cover_url: String,
        duration_sec: u64,
        is_playing: bool,
        position_sec: f64,
        active: bool,
        seq: u64,
    }

    static STARTED: OnceLock<()> = OnceLock::new();
    static STATE: OnceLock<Mutex<AndroidMediaState>> = OnceLock::new();
    static INBOUND_EVENTS: OnceLock<Mutex<VecDeque<MediaKeyEvent>>> = OnceLock::new();

    fn state_lock() -> &'static Mutex<AndroidMediaState> {
        STATE.get_or_init(|| Mutex::new(AndroidMediaState::default()))
    }

    fn inbound_queue() -> &'static Mutex<VecDeque<MediaKeyEvent>> {
        INBOUND_EVENTS.get_or_init(|| Mutex::new(VecDeque::new()))
    }

    fn push_event(ev: MediaKeyEvent) {
        let mut q = match inbound_queue().lock() {
            Ok(g) => g,
            Err(p) => p.into_inner(),
        };
        if q.len() >= MAX_QUEUED_EVENTS {
            q.pop_front();
        }
        q.push_back(ev);
    }

    pub fn init() {
        STARTED.get_or_init(|| {
            let _ = std::thread::Builder::new()
                .name("spotirust-android-media".to_string())
                .spawn(move || {
                    let Ok(listener) = TcpListener::bind(BRIDGE_ADDR) else {
                        return;
                    };
                    for stream in listener.incoming().flatten() {
                        let _ = handle_conn(stream);
                    }
                });
        });
    }

    fn handle_conn(mut stream: std::net::TcpStream) -> std::io::Result<()> {
        let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(2)));
        let mut buf = [0u8; 2048];
        let n = stream.read(&mut buf)?;
        if n == 0 {
            return Ok(());
        }
        let req = String::from_utf8_lossy(&buf[..n]);
        let path = req
            .lines()
            .next()
            .and_then(|l| l.split_whitespace().nth(1))
            .unwrap_or("/");

        if path.starts_with("/media/state") {
            let snap = match state_lock().lock() {
                Ok(g) => g.clone(),
                Err(p) => p.into_inner().clone(),
            };
            let body = serde_json::to_string(&snap).unwrap_or_else(|_| "{}".to_string());
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            stream.write_all(resp.as_bytes())?;
            return Ok(());
        }

        if let Some(q) = path.strip_prefix("/media/cmd?") {
            let mut action = "";
            let mut pos_val: Option<f64> = None;
            for kv in q.split('&') {
                if let Some(v) = kv.strip_prefix("action=") {
                    action = v;
                } else if let Some(v) = kv.strip_prefix("pos=") {
                    pos_val = v.parse::<f64>().ok();
                }
            }
            let ev = match action {
                "play" => Some(MediaKeyEvent::Play),
                "pause" => Some(MediaKeyEvent::Pause),
                "toggle" => Some(MediaKeyEvent::Toggle),
                "next" => Some(MediaKeyEvent::Next),
                "prev" => Some(MediaKeyEvent::Previous),
                "stop" => Some(MediaKeyEvent::Stop),
                "seek" => pos_val
                    .filter(|v| v.is_finite() && *v >= 0.0)
                    .map(MediaKeyEvent::SeekTo),
                _ => None,
            };
            if let Some(e) = ev {
                push_event(e);
            }
            stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nOK")?;
            return Ok(());
        }

        stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
    }

    pub fn poll_events() -> Vec<MediaKeyEvent> {
        match inbound_queue().lock() {
            Ok(mut q) => q.drain(..).collect(),
            Err(p) => p.into_inner().drain(..).collect(),
        }
    }

    pub fn set_track_metadata(
        _gen: u64,
        _track_id: &str,
        title: &str,
        artist: &str,
        album: &str,
        cover_url: &str,
        duration_sec: u64,
    ) {
        init();
        let mut s = match state_lock().lock() {
            Ok(g) => g,
            Err(p) => p.into_inner(),
        };
        s.title = title.to_string();
        s.artist = artist.to_string();
        s.album = album.to_string();
        s.cover_url = cover_url.to_string();
        s.duration_sec = duration_sec;
        s.active = !title.is_empty();
        s.seq = s.seq.wrapping_add(1);
    }

    pub fn set_upcoming_metadata(
        _is_next: bool,
        _title: &str,
        _artist: &str,
        _album: &str,
        _cover_url: &str,
        _duration_sec: u64,
    ) {
    }

    pub fn set_playback(is_playing: bool, position_sec: f64) {
        init();
        let mut s = match state_lock().lock() {
            Ok(g) => g,
            Err(p) => p.into_inner(),
        };
        s.is_playing = is_playing;
        s.position_sec = if position_sec.is_finite() && position_sec >= 0.0 {
            position_sec
        } else {
            0.0
        };
        s.active = true;
        s.seq = s.seq.wrapping_add(1);
    }

    pub fn set_track_playback(
        _gen: u64,
        _track_id: &str,
        is_playing: bool,
        position_sec: f64,
        duration_sec: f64,
        _force_enforce: bool,
    ) {
        if duration_sec.is_finite() && duration_sec > 0.0 {
            let mut s = match state_lock().lock() {
                Ok(g) => g,
                Err(p) => p.into_inner(),
            };
            s.duration_sec = duration_sec as u64;
        }
        set_playback(is_playing, position_sec);
    }

    pub fn set_stopped() {
        let mut s = match state_lock().lock() {
            Ok(g) => g,
            Err(p) => p.into_inner(),
        };
        s.is_playing = false;
        s.active = false;
        s.seq = s.seq.wrapping_add(1);
    }

    pub fn trigger_haptic(_style: u8) {}

    pub fn begin_bg_resolve_task() {}

    pub fn end_bg_resolve_task() {}
}

#[cfg(not(any(target_os = "windows", target_os = "ios", target_os = "android")))]
mod imp {
    use super::MediaKeyEvent;

    pub fn init() {}

    pub fn poll_events() -> Vec<MediaKeyEvent> {
        Vec::new()
    }

    pub fn set_track_metadata(
        _gen: u64,
        _track_id: &str,
        _title: &str,
        _artist: &str,
        _album: &str,
        _cover_url: &str,
        _duration_sec: u64,
    ) {
    }

    pub fn set_upcoming_metadata(
        _is_next: bool,
        _title: &str,
        _artist: &str,
        _album: &str,
        _cover_url: &str,
        _duration_sec: u64,
    ) {
    }

    pub fn set_playback(_is_playing: bool, _position_sec: f64) {}

    pub fn set_track_playback(
        _gen: u64,
        _track_id: &str,
        _is_playing: bool,
        _position_sec: f64,
        _duration_sec: f64,
        _force_enforce: bool,
    ) {
    }

    pub fn set_stopped() {}

    pub fn trigger_haptic(_style: u8) {}

    pub fn begin_bg_resolve_task() {}

    pub fn end_bg_resolve_task() {}
}
