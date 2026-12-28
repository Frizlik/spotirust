//! Кроссплатформенный мост состояния виджетов (`widget_state.json` + `widget_cover.jpg`).
//! - Общая логика сериализации и сохранения `widget_state.json` + обложек (`widget_cover.jpg`,
//!   `widget_recent_{0..3}.jpg`) выполняется в Rust в `app_data_dir()/widget/`, чтобы один и тот же
//!   формат использовался на iOS (WidgetKit) и Android (`AppWidgetProvider`).
//! - На iOS дополнительно передаёт состояние в App Group `group.com.spotirust.shared` через FFI
//!   (`spotirust_ios_update_widget`) и принимает команды Play/Pause/Next/Prev/Recent из виджетов.

use serde::Serialize;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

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

fn cover_cache() -> &'static Mutex<HashMap<String, String>> {
    static CACHE: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Общая директория состояния виджетов (используется Android `AppWidgetProvider` и резервно на всех ОС).
pub fn shared_widget_dir() -> PathBuf {
    crate::auth::app_data_dir().join("widget")
}

fn write_atomic(path: &PathBuf, bytes: &[u8]) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let tmp = path.with_extension("tmp");
    if std::fs::write(&tmp, bytes).is_ok() {
        let _ = std::fs::rename(&tmp, path);
    }
}

fn should_fetch_cover(filename: &str, url: &str) -> bool {
    if url.len() < 9 || (!url.starts_with("https://") && !url.starts_with("http://")) {
        return false;
    }
    let mut map = match cover_cache().lock() {
        Ok(g) => g,
        Err(p) => p.into_inner(),
    };
    if map.get(filename).map(String::as_str) == Some(url) {
        return false;
    }
    map.insert(filename.to_string(), url.to_string());
    true
}

fn persist_shared_widget_files(json: &str, payload: &WidgetStatePayload, cover_url: &str) {
    let dir = shared_widget_dir();
    let state_path = dir.join("widget_state.json");
    write_atomic(&state_path, json.as_bytes());

    let mut downloads: Vec<(PathBuf, String)> = Vec::new();
    if should_fetch_cover("widget_cover.jpg", cover_url) {
        downloads.push((dir.join("widget_cover.jpg"), cover_url.to_string()));
    }
    for item in &payload.recent {
        if let Some(ref fname) = item.cover_file {
            if should_fetch_cover(fname, &item.cover_url) {
                downloads.push((dir.join(fname), item.cover_url.clone()));
            }
        }
    }

    if downloads.is_empty() {
        return;
    }

    if let Ok(handle) = tokio::runtime::Handle::try_current() {
        handle.spawn(async move {
            let client = crate::http_client::fast_search_client();
            for (dest, url) in downloads {
                if let Ok(Ok(resp)) =
                    tokio::time::timeout(Duration::from_secs(6), client.get(&url).send()).await
                {
                    if resp.status().is_success() {
                        if let Ok(bytes) = resp.bytes().await {
                            if bytes.len() >= 256 {
                                write_atomic(&dest, &bytes);
                            }
                        }
                    }
                }
            }
        });
    }
}

#[cfg(target_os = "ios")]
mod imp {
    use std::ffi::{CStr, CString};
    use std::os::raw::c_char;

    extern "C" {
        fn spotirust_ios_update_widget(json_utf8: *const c_char, cover_url_utf8: *const c_char);
        fn spotirust_ios_pop_widget_command() -> *mut c_char;
        fn spotirust_ios_free_str(ptr: *mut c_char);
    }

    pub fn sync_widget_native(json: &str, cover_url: &str) {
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
    pub fn sync_widget_native(_json: &str, _cover_url: &str) {}
    pub fn poll_command() -> Option<String> {
        None
    }
}

pub fn sync_widget(payload: &WidgetStatePayload, cover_url: &str) {
    let Ok(json) = serde_json::to_string(payload) else {
        return;
    };
    persist_shared_widget_files(&json, payload, cover_url);
    imp::sync_widget_native(&json, cover_url);
}

pub fn poll_command() -> Option<String> {
    imp::poll_command()
}
