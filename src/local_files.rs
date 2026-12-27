use base64::Engine as _;
use lofty::prelude::{Accessor, AudioFile, TaggedFileExt};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{OnceLock, RwLock};

use crate::spotify::Track;

const LOCAL_ID_PREFIX: &str = "local:";
const MAX_SCAN_DEPTH: usize = 8;
const MAX_TRACKS: usize = 5000;
const MAX_EMBEDDED_COVER_BYTES: usize = 2 * 1024 * 1024;
const DEFAULT_ARTIST: &str = "Неизвестный исполнитель";
const DEFAULT_ALBUM: &str = "Локальные файлы";
const DEFAULT_TITLE: &str = "Без названия";

type LocalFileRegistry = RwLock<HashMap<String, (PathBuf, &'static str)>>;

fn local_file_registry() -> &'static LocalFileRegistry {
    static REGISTRY: OnceLock<LocalFileRegistry> = OnceLock::new();
    REGISTRY.get_or_init(|| RwLock::new(HashMap::new()))
}

/// Opens a native folder picker dialog on desktop platforms and returns the chosen path.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn pick_local_folder() -> Option<String> {
    rfd::FileDialog::new()
        .set_title("Выберите папку с музыкой")
        .pick_folder()
        .map(|path| path.to_string_lossy().into_owned())
}

/// Mobile stub: native desktop folder picker is unavailable on Android and iOS.
#[cfg(any(target_os = "android", target_os = "ios"))]
pub fn pick_local_folder() -> Option<String> {
    None
}

/// Maps a supported audio file extension (case-insensitive) to its HTTP MIME type.
pub fn mime_for_audio_ext(ext: &str) -> Option<&'static str> {
    let normalized = ext.trim().trim_start_matches('.').to_ascii_lowercase();
    match normalized.as_str() {
        "mp3" => Some("audio/mpeg"),
        "flac" => Some("audio/flac"),
        "wav" => Some("audio/wav"),
        "m4a" => Some("audio/mp4"),
        "ogg" => Some("audio/ogg"),
        _ => None,
    }
}

/// Returns `true` if `track_id` refers to a locally scanned audio file.
pub fn is_local_track_id(track_id: &str) -> bool {
    track_id.starts_with(LOCAL_ID_PREFIX) && track_id.len() > LOCAL_ID_PREFIX.len()
}

/// Looks up the local filesystem path and MIME type for a previously scanned local track ID.
pub fn resolve_local_file_path(track_id: &str) -> Option<(PathBuf, &'static str)> {
    if !is_local_track_id(track_id) {
        return None;
    }
    let guard = local_file_registry().read().ok()?;
    guard.get(track_id).cloned()
}

/// Recursively scans the provided directories for supported audio files, parses metadata tags,
/// registers each discovered track in the global path registry, and returns tracks sorted by
/// `(artist, title)`.
pub fn scan_local_folders(dirs: &[String]) -> Vec<Track> {
    let mut tracks = Vec::new();
    let mut seen_ids = HashSet::new();
    let mut registry_updates: Vec<(String, (PathBuf, &'static str))> = Vec::new();

    for dir in dirs {
        if tracks.len() >= MAX_TRACKS {
            break;
        }
        let trimmed = dir.trim();
        if trimmed.is_empty() {
            continue;
        }
        let root = PathBuf::from(trimmed);
        if !root.is_dir() {
            continue;
        }
        walk_dir(&root, 0, &mut tracks, &mut seen_ids, &mut registry_updates);
    }

    if !registry_updates.is_empty() {
        if let Ok(mut guard) = local_file_registry().write() {
            for (id, entry) in registry_updates {
                guard.insert(id, entry);
            }
        }
    }

    tracks.sort_by_cached_key(|t| (t.artist.to_lowercase(), t.title.to_lowercase()));
    tracks
}

fn walk_dir(
    dir: &Path,
    depth: usize,
    tracks: &mut Vec<Track>,
    seen_ids: &mut HashSet<String>,
    registry_updates: &mut Vec<(String, (PathBuf, &'static str))>,
) {
    if depth > MAX_SCAN_DEPTH || tracks.len() >= MAX_TRACKS {
        return;
    }

    let entries = match std::fs::read_dir(dir) {
        Ok(rd) => rd,
        Err(_) => return,
    };

    for entry in entries.flatten() {
        if tracks.len() >= MAX_TRACKS {
            break;
        }

        let file_type = match entry.file_type() {
            Ok(ft) => ft,
            Err(_) => continue,
        };

        let path = entry.path();
        if file_type.is_dir() {
            if depth < MAX_SCAN_DEPTH {
                walk_dir(&path, depth + 1, tracks, seen_ids, registry_updates);
            }
            continue;
        }

        let is_audio_candidate = file_type.is_file()
            || (file_type.is_symlink()
                && std::fs::metadata(&path)
                    .map(|m| m.is_file())
                    .unwrap_or(false));
        if !is_audio_candidate {
            continue;
        }

        let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
            continue;
        };
        let Some(mime) = mime_for_audio_ext(ext) else {
            continue;
        };

        let canonical_path = std::fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
        let id = deterministic_local_track_id(&canonical_path);
        if !seen_ids.insert(id.clone()) {
            continue;
        }

        let track = build_local_track(&path, id.clone());
        registry_updates.push((id, (canonical_path, mime)));
        tracks.push(track);
    }
}

fn normalize_path_key(path: &Path) -> String {
    let raw = path.to_string_lossy();
    let stripped = raw.strip_prefix(r"\\?\").unwrap_or(&raw);
    stripped.to_lowercase()
}

fn deterministic_local_track_id(path: &Path) -> String {
    let key = normalize_path_key(path);
    deterministic_local_track_id_from_key(&key)
}

fn deterministic_local_track_id_from_key(normalized_path: &str) -> String {
    let digest = Sha256::digest(normalized_path.as_bytes());
    let mut hex16 = String::with_capacity(16);
    for byte in &digest[..8] {
        let _ = write!(&mut hex16, "{byte:02x}");
    }
    format!("{LOCAL_ID_PREFIX}{hex16}")
}

fn parse_filename_fallback(file_stem: &str) -> (Option<String>, String) {
    let trimmed = file_stem.trim();
    if trimmed.is_empty() {
        return (None, DEFAULT_TITLE.to_string());
    }

    for sep in [" - ", " – ", " — "] {
        if let Some((left, right)) = trimmed.split_once(sep) {
            let artist = left.trim();
            let title = right.trim();
            if !artist.is_empty() && !title.is_empty() {
                return (Some(artist.to_string()), title.to_string());
            }
        }
    }

    (None, trimmed.to_string())
}

fn detect_image_mime(bytes: &[u8]) -> &'static str {
    if bytes.starts_with(&[0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A]) {
        "image/png"
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        "image/gif"
    } else if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        "image/webp"
    } else if bytes.starts_with(b"BM") {
        "image/bmp"
    } else {
        "image/jpeg"
    }
}

fn build_local_track(path: &Path, id: String) -> Track {
    let file_stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or_default();
    let (fallback_artist, fallback_title) = parse_filename_fallback(file_stem);

    let tagged_file = lofty::read_from_path(path).ok();
    let duration_ms = tagged_file
        .as_ref()
        .map(|f| f.properties().duration().as_millis() as u64)
        .unwrap_or(0);

    let tag = tagged_file
        .as_ref()
        .and_then(|f| f.primary_tag().or_else(|| f.first_tag()));

    let tag_title = tag
        .and_then(|t| t.title())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let tag_artist = tag
        .and_then(|t| t.artist())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let tag_album = tag
        .and_then(|t| t.album())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let title = tag_title.unwrap_or(fallback_title);
    let artist = tag_artist
        .or(fallback_artist)
        .unwrap_or_else(|| DEFAULT_ARTIST.to_string());
    let album_name = tag_album.unwrap_or_else(|| DEFAULT_ALBUM.to_string());

    let cover_url = tag
        .and_then(|t| t.pictures().first())
        .and_then(|pic| {
            let bytes = pic.data();
            if bytes.is_empty() || bytes.len() > MAX_EMBEDDED_COVER_BYTES {
                return None;
            }
            let mime = pic
                .mime_type()
                .map(|m| m.as_str())
                .filter(|m| !m.is_empty())
                .unwrap_or_else(|| detect_image_mime(bytes));
            let b64 = base64::engine::general_purpose::STANDARD.encode(bytes);
            Some(format!("data:{mime};base64,{b64}"))
        })
        .unwrap_or_default();

    Track {
        id,
        title,
        artist,
        artist_id: String::new(),
        album_id: String::new(),
        album_name,
        cover_url,
        duration_ms,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_mime_for_audio_ext() {
        assert_eq!(mime_for_audio_ext("mp3"), Some("audio/mpeg"));
        assert_eq!(mime_for_audio_ext("MP3"), Some("audio/mpeg"));
        assert_eq!(mime_for_audio_ext(".mp3"), Some("audio/mpeg"));
        assert_eq!(mime_for_audio_ext("flac"), Some("audio/flac"));
        assert_eq!(mime_for_audio_ext("FlAc"), Some("audio/flac"));
        assert_eq!(mime_for_audio_ext("wav"), Some("audio/wav"));
        assert_eq!(mime_for_audio_ext("WAV"), Some("audio/wav"));
        assert_eq!(mime_for_audio_ext("m4a"), Some("audio/mp4"));
        assert_eq!(mime_for_audio_ext("M4A"), Some("audio/mp4"));
        assert_eq!(mime_for_audio_ext("ogg"), Some("audio/ogg"));
        assert_eq!(mime_for_audio_ext("OGG"), Some("audio/ogg"));

        assert_eq!(mime_for_audio_ext("txt"), None);
        assert_eq!(mime_for_audio_ext("aac"), None);
        assert_eq!(mime_for_audio_ext(""), None);
    }

    #[test]
    fn test_is_local_track_id() {
        assert!(is_local_track_id("local:0123456789abcdef"));
        assert!(is_local_track_id("local:a"));
        assert!(!is_local_track_id("local:"));
        assert!(!is_local_track_id(""));
        assert!(!is_local_track_id("3n3Ppam7vgaVa1iaRUc9Lp"));
        assert!(!is_local_track_id("ym:12345"));
    }

    #[test]
    fn test_parse_filename_fallback() {
        assert_eq!(
            parse_filename_fallback("Daft Punk - Instant Crush"),
            (Some("Daft Punk".to_string()), "Instant Crush".to_string())
        );
        assert_eq!(
            parse_filename_fallback("  Radiohead - Paranoid Android - Remastered  "),
            (
                Some("Radiohead".to_string()),
                "Paranoid Android - Remastered".to_string()
            )
        );
        assert_eq!(
            parse_filename_fallback("Кино – Группа крови"),
            (Some("Кино".to_string()), "Группа крови".to_string())
        );
        assert_eq!(
            parse_filename_fallback("Just A Track Name"),
            (None, "Just A Track Name".to_string())
        );
        assert_eq!(
            parse_filename_fallback(" - Missing Artist"),
            (None, "- Missing Artist".to_string())
        );
        assert_eq!(
            parse_filename_fallback("   "),
            (None, DEFAULT_TITLE.to_string())
        );
    }

    #[test]
    fn test_deterministic_id_generation() {
        let p1 = Path::new(r"C:\Music\Artist\Song.mp3");
        let p2 = Path::new(r"c:\music\artist\song.mp3");
        let p3 = Path::new(r"\\?\C:\Music\Artist\Song.mp3");
        let p4 = Path::new(r"C:\Music\Artist\Other.mp3");

        let id1 = deterministic_local_track_id(p1);
        let id2 = deterministic_local_track_id(p2);
        let id3 = deterministic_local_track_id(p3);
        let id4 = deterministic_local_track_id(p4);

        assert_eq!(id1, id2);
        assert_eq!(id1, id3);
        assert_ne!(id1, id4);
        assert!(is_local_track_id(&id1));
        assert_eq!(id1.len(), LOCAL_ID_PREFIX.len() + 16);
        assert!(id1[LOCAL_ID_PREFIX.len()..]
            .chars()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()));
    }
}
