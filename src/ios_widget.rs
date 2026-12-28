//! iOS WidgetKit (App Group `group.com.spotirust.shared`) bridge.
//! On iOS: writes `widget_state.json` + cover images to App Group and receives
//! Play/Pause/Next/Prev/Recent commands from Home Screen widgets.
//! On Desktop/Android: zero-cost no-op.

use serde::Serialize;

#[derive(Clone, Debug, Serialize)]
pub struct WidgetRecentItem {
    pub id: String,
    pub title: String,
    pub subtitle: String,
    pub cover_url: String,
    pub cover_file: Option<String>,
    pub kind: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct WidgetStatePayload {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub is_playing: bool,
    pub accent_hex: String,
    pub cover_file: Option<String>,
    pub recent: Vec<WidgetRecentItem>,
}

#[cfg(target_os = "ios")]
mod imp {
    use super::WidgetStatePayload;
    use std::ffi::{CStr, CString};
    use std::os::raw::c_char;

    extern "C" {
        fn spotirust_ios_update_widget(json_utf8: *const c_char, cover_url_utf8: *const c_char);
        fn spotirust_ios_pop_widget_command() -> *mut c_char;
        fn spotirust_ios_free_str(ptr: *mut c_char);
    }

    pub fn sync_widget(payload: &WidgetStatePayload, cover_url: &str) {
        let Ok(json) = serde_json::to_string(payload) else {
            return;
        };
        let Ok(c_json) = CString::new(json) else {
            return;
        };
        let Ok(c_cover) = CString::new(cover_url) else {
            return;
        };
        unsafe {
            spotirust_ios_update_widget(c_json.as_ptr(), c_cover.as_ptr());
        }
    }

    pub fn poll_command() -> Option<String> {
        unsafe {
            let ptr = spotirust_ios_pop_widget_command();
            if ptr.is_null() {
                return None;
            }
            let cmd = CStr::from_ptr(ptr).to_string_lossy().trim().to_string();
            spotirust_ios_free_str(ptr);
            if cmd.is_empty() {
                None
            } else {
                Some(cmd)
            }
        }
    }
}

#[cfg(not(target_os = "ios"))]
mod imp {
    use super::WidgetStatePayload;

    pub fn sync_widget(_payload: &WidgetStatePayload, _cover_url: &str) {}
    pub fn poll_command() -> Option<String> {
        None
    }
}

pub fn sync_widget(payload: &WidgetStatePayload, cover_url: &str) {
    imp::sync_widget(payload, cover_url);
}

pub fn poll_command() -> Option<String> {
    imp::poll_command()
}
