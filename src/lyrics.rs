use reqwest::StatusCode;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use tokio::sync::RwLock;

const MAX_DISK_CACHE_ENTRIES: usize = 600;
const MAX_MEM_CACHE_ENTRIES: usize = 1000;
const MAX_TRANSLATION_CACHE_ENTRIES: usize = 300;
const MAX_DISK_TRANSLATION_ENTRIES: usize = 200;
const MISS_CACHE_TTL: Duration = Duration::from_secs(600);
#[allow(dead_code)]
const TRANSLATE_URL_PREFIX: &str =
    "https://translate.googleapis.com/translate_a/single?client=gtx&sl=auto&tl=ru&dt=t&q=";
#[allow(dead_code)]
const MAX_TRANSLATE_URL_LEN: usize = 1400;
const TRANSLATE_GTX_POST_URL: &str =
    "https://translate.googleapis.com/translate_a/single?client=gtx&sl=auto&tl=ru&dt=t";
const TRANSLATE_CLIENTS5_POST_URL: &str =
    "https://clients5.google.com/translate_a/t?client=dict-chrome-ex&sl=auto&tl=ru";
const LINGVA_INSTANCES: &[&str] = &["https://lingva.ml", "https://lingva.lunar.icu"];
const MYMEMORY_API_URL: &str = "https://api.mymemory.translated.net/get";
const MAX_TRANSLATE_BLOCK_CHARS: usize = 3500;
const TRANSLATE_LINE_DELIMITER: &str = "\n|||\n";
const TRANSLATE_BLOCK_PAUSE_MS: u64 = 250;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LyricsData {
    /// Синхронизированные строки: (время в секундах, текст строки)
    pub synced: Vec<(f64, String)>,
    /// Обычный текст песни (если нет таймкодов)
    pub plain: String,
    pub instrumental: bool,
    pub source: String,
}

#[derive(Clone)]
enum MemCacheEntry {
    Hit(LyricsData),
    Miss(Instant),
}

enum QueryOutcome {
    Found(LyricsData),
    NotFound,
    TransientError,
}

fn http_client() -> &'static reqwest::Client {
    crate::http_client::fast_search_client()
}

fn genius_http_client() -> &'static reqwest::Client {
    crate::http_client::fast_search_client()
}

fn lyrics_cache() -> &'static RwLock<HashMap<String, MemCacheEntry>> {
    static CACHE: OnceLock<RwLock<HashMap<String, MemCacheEntry>>> = OnceLock::new();
    CACHE.get_or_init(|| RwLock::new(HashMap::new()))
}

fn disk_cache_path() -> PathBuf {
    crate::auth::app_data_dir()
        .join("cache")
        .join("lyrics_cache.json")
}

fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp_path = path.with_extension("json.tmp");
    std::fs::write(&tmp_path, bytes)?;
    match std::fs::rename(&tmp_path, path) {
        Ok(()) => Ok(()),
        Err(rename_err) => {
            if std::fs::write(path, bytes).is_ok() {
                let _ = std::fs::remove_file(&tmp_path);
                Ok(())
            } else {
                let _ = std::fs::remove_file(&tmp_path);
                Err(rename_err)
            }
        }
    }
}

struct DiskLyricsCache {
    entries: HashMap<String, LyricsData>,
    order: VecDeque<String>,
}

impl DiskLyricsCache {
    fn load() -> Self {
        let path = disk_cache_path();
        let mut entries: HashMap<String, LyricsData> = std::fs::read_to_string(&path)
            .ok()
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default();

        let mut order: VecDeque<String> = entries.keys().cloned().collect();
        while entries.len() > MAX_DISK_CACHE_ENTRIES {
            if let Some(oldest) = order.pop_front() {
                entries.remove(&oldest);
            } else {
                break;
            }
        }

        Self { entries, order }
    }

    fn get(&mut self, key: &str) -> Option<LyricsData> {
        let found = self.entries.get(key).cloned();
        if found.is_some() {
            self.touch_order(key);
        }
        found
    }

    fn insert_and_persist(&mut self, key: String, data: LyricsData) {
        if !self.entries.contains_key(&key) {
            while self.entries.len() >= MAX_DISK_CACHE_ENTRIES {
                if let Some(oldest) = self.order.pop_front() {
                    self.entries.remove(&oldest);
                } else if let Some(any_key) = self.entries.keys().next().cloned() {
                    self.entries.remove(&any_key);
                } else {
                    break;
                }
            }
            self.order.push_back(key.clone());
        } else {
            self.touch_order(&key);
        }
        self.entries.insert(key, data);

        if let Ok(bytes) = serde_json::to_vec(&self.entries) {
            let _ = write_atomic(&disk_cache_path(), &bytes);
        }
    }

    fn touch_order(&mut self, key: &str) {
        if let Some(pos) = self.order.iter().position(|k| k == key) {
            self.order.remove(pos);
        }
        self.order.push_back(key.to_string());
    }
}

fn disk_cache() -> &'static Mutex<DiskLyricsCache> {
    static DISK_CACHE: OnceLock<Mutex<DiskLyricsCache>> = OnceLock::new();
    DISK_CACHE.get_or_init(|| Mutex::new(DiskLyricsCache::load()))
}

fn disk_cache_get(key: &str) -> Option<LyricsData> {
    let mut guard = match disk_cache().lock() {
        Ok(g) => g,
        Err(poisoned) => poisoned.into_inner(),
    };
    guard.get(key)
}

fn disk_cache_put(key: String, data: LyricsData) {
    let mut guard = match disk_cache().lock() {
        Ok(g) => g,
        Err(poisoned) => poisoned.into_inner(),
    };
    guard.insert_and_persist(key, data);
}

async fn insert_mem_cache(key: String, entry: MemCacheEntry) {
    let mut cache = lyrics_cache().write().await;
    if cache.len() >= MAX_MEM_CACHE_ENTRIES && !cache.contains_key(&key) {
        cache.retain(|_, v| !matches!(v, MemCacheEntry::Miss(ts) if ts.elapsed() >= MISS_CACHE_TTL));
        if cache.len() >= MAX_MEM_CACHE_ENTRIES {
            let victim = cache
                .iter()
                .find_map(|(k, v)| matches!(v, MemCacheEntry::Miss(_)).then(|| k.clone()))
                .or_else(|| cache.keys().next().cloned());
            if let Some(k) = victim {
                cache.remove(&k);
            }
        }
    }
    cache.insert(key, entry);
}

/// Убирает из названия трека суффиксы вроде (feat. ...), [Remastered], - Radio Edit
pub fn clean_track_title(raw: &str) -> String {
    let mut s = raw.trim().to_string();
    for (open, close) in [('(', ')'), ('[', ']')] {
        while let Some(start) = s.find(open) {
            let Some(rel_end) = s[start + 1..].find(close) else {
                break;
            };
            let end = start + 1 + rel_end;
            let inner = s[start + 1..end].to_lowercase();
            let should_strip = inner.contains("feat")
                || inner.contains("ft.")
                || inner.contains("prod")
                || inner.contains("remaster")
                || inner.contains("official")
                || inner.contains("audio")
                || inner.contains("video")
                || inner.contains("radio edit")
                || inner.contains("bonus");
            if should_strip {
                s.replace_range(start..=end, "");
            } else {
                break;
            }
        }
    }
    if let Some((head, tail)) = s.split_once(" - ") {
        let t = tail.to_lowercase();
        if t.contains("remaster") || t.contains("radio edit") || t.contains("single version") {
            s = head.to_string();
        }
    }
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Парсит LRC-формат (`[01:23.45]Текст` или `[00:10.00][01:10.00]Припев`) в отсортированный список строк.
/// Поддерживает тег смещения `[offset:±ms]` и очищает встроенные пословные таймкоды `<mm:ss.xx>` / `<mm:ss.xxx>`.
pub fn parse_lrc(raw: &str) -> Vec<(f64, String)> {
    let mut lines: Vec<(f64, String)> = Vec::new();
    let mut offset_ms: f64 = 0.0;

    for raw_line in raw.trim_start_matches('\u{feff}').lines() {
        let mut rest = raw_line.trim();
        let mut timestamps: Vec<f64> = Vec::new();

        while rest.starts_with('[') {
            let Some(close) = rest.find(']') else {
                break;
            };
            let tag = &rest[1..close];
            if let Some(ts) = parse_lrc_timestamp(tag) {
                timestamps.push(ts);
                rest = rest[close + 1..].trim_start();
            } else {
                if timestamps.is_empty() {
                    if let Some((key, val)) = tag.split_once(':') {
                        if key.trim().eq_ignore_ascii_case("offset") {
                            if let Ok(ms) = val.trim().parse::<f64>() {
                                if ms.is_finite() {
                                    offset_ms = ms;
                                }
                            }
                        }
                    }
                    // Метаданные вида [ar:...], [ti:...], [offset:...] — пропускаем всю строку
                    timestamps.clear();
                }
                break;
            }
        }

        if timestamps.is_empty() {
            continue;
        }
        let text = strip_inline_timestamps(rest);
        if text.is_empty() {
            continue;
        }
        for ts in timestamps {
            lines.push((ts, text.clone()));
        }
    }

    if offset_ms != 0.0 {
        let offset_sec = offset_ms / 1000.0;
        for (ts, _) in &mut lines {
            *ts = (*ts - offset_sec).max(0.0);
        }
    }

    lines.sort_by(|a, b| a.0.total_cmp(&b.0));
    lines
}

fn parse_lrc_timestamp(tag: &str) -> Option<f64> {
    let (m_str, s_str) = tag.split_once(':')?;
    let m_trim = m_str.trim();
    let s_trim = s_str.trim();
    if m_trim.is_empty() || !m_trim.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let mins: u64 = m_trim.parse().ok()?;

    // Поддерживаем [mm:ss], [mm:ss.x] (*100ms), [mm:ss.xx] (*10ms), [mm:ss.xxx] (*1ms),
    // а также двоеточие как разделитель долей [mm:ss:xx] / [mm:ss:xxx].
    let (sec_str, frac_str) = if let Some((a, b)) = s_trim.split_once('.') {
        (a.trim(), Some(b.trim()))
    } else if let Some((a, b)) = s_trim.split_once(':') {
        (a.trim(), Some(b.trim()))
    } else {
        (s_trim, None)
    };

    if sec_str.is_empty() || !sec_str.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let secs: u64 = sec_str.parse().ok()?;
    if secs >= 60 {
        return None;
    }

    let frac_ms: u64 = if let Some(f) = frac_str {
        if f.is_empty() || !f.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        match f.len() {
            1 => f.parse::<u64>().ok()? * 100,
            2 => f.parse::<u64>().ok()? * 10,
            3 => f.parse::<u64>().ok()?,
            _ => f[..3].parse::<u64>().ok()?,
        }
    } else {
        0
    };

    let total_ms = mins
        .checked_mul(60_000)?
        .checked_add(secs.checked_mul(1_000)?)?
        .checked_add(frac_ms)?;
    Some(total_ms as f64 / 1000.0)
}

fn lyrics_offsets_path() -> PathBuf {
    crate::auth::app_data_dir().join("lyrics_offsets.json")
}

fn lyrics_offsets_cache() -> &'static Mutex<Option<HashMap<String, f64>>> {
    static CACHE: OnceLock<Mutex<Option<HashMap<String, f64>>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(None))
}

fn load_lyrics_offsets_map() -> HashMap<String, f64> {
    let mut guard = match lyrics_offsets_cache().lock() {
        Ok(g) => g,
        Err(p) => p.into_inner(),
    };
    if let Some(ref map) = *guard {
        return map.clone();
    }
    let loaded = std::fs::read_to_string(lyrics_offsets_path())
        .ok()
        .and_then(|s| serde_json::from_str::<HashMap<String, f64>>(&s).ok())
        .unwrap_or_default();
    *guard = Some(loaded.clone());
    loaded
}

/// Возвращает сохранённое ручное смещение синхронизации текста для `track_id` (в секундах).
pub fn get_lyrics_offset(track_id: &str) -> f64 {
    let key = track_id.trim();
    if key.is_empty() {
        return 0.0;
    }
    load_lyrics_offsets_map()
        .get(key)
        .copied()
        .filter(|v| v.is_finite())
        .map(|v| v.clamp(-15.0, 15.0))
        .unwrap_or(0.0)
}

/// Сохраняет ручное смещение синхронизации текста для `track_id` (`-15.0 ..= +15.0` сек).
pub fn set_lyrics_offset(track_id: &str, offset_sec: f64) {
    let key = track_id.trim();
    if key.is_empty() || !offset_sec.is_finite() {
        return;
    }
    let rounded = (offset_sec.clamp(-15.0, 15.0) * 10.0).round() / 10.0;
    let mut map = load_lyrics_offsets_map();
    if rounded.abs() < 0.01 {
        map.remove(key);
    } else {
        map.insert(key.to_string(), rounded);
    }
    {
        let mut guard = match lyrics_offsets_cache().lock() {
            Ok(g) => g,
            Err(p) => p.into_inner(),
        };
        *guard = Some(map.clone());
    }
    let path = lyrics_offsets_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string(&map) {
        let _ = std::fs::write(path, json);
    }
}

fn is_inline_lrc_timestamp(tag: &str) -> bool {
    let Some((m_str, s_str)) = tag.split_once(':') else {
        return false;
    };
    if m_str.is_empty() || m_str.len() > 3 || !m_str.bytes().all(|b| b.is_ascii_digit()) {
        return false;
    }
    let Some((sec_int, sec_frac)) = s_str.split_once('.') else {
        return false;
    };
    if sec_int.len() != 2
        || !sec_int.bytes().all(|b| b.is_ascii_digit())
        || sec_frac.is_empty()
        || sec_frac.len() > 3
        || !sec_frac.bytes().all(|b| b.is_ascii_digit())
    {
        return false;
    }
    sec_int.parse::<u64>().map(|s| s < 60).unwrap_or(false)
}

fn strip_inline_timestamps(input: &str) -> String {
    if !input.contains('<') {
        return input.trim().to_string();
    }
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(open) = rest.find('<') {
        out.push_str(&rest[..open]);
        let after_open = &rest[open + 1..];
        if let Some(close) = after_open.find('>') {
            let inner = &after_open[..close];
            if is_inline_lrc_timestamp(inner) {
                rest = &after_open[close + 1..];
                continue;
            }
        }
        out.push('<');
        rest = after_open;
    }
    out.push_str(rest);
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn extract_lyrics_from_item(item: &serde_json::Value) -> Option<LyricsData> {
    let instrumental = item["instrumental"].as_bool().unwrap_or(false);
    let synced_raw = item["syncedLyrics"].as_str().unwrap_or_default().trim();
    let plain_raw = item["plainLyrics"].as_str().unwrap_or_default().trim();

    let synced = if !synced_raw.is_empty() {
        parse_lrc(synced_raw)
    } else {
        Vec::new()
    };

    let plain = if !plain_raw.is_empty() {
        plain_raw.to_string()
    } else if !synced.is_empty() {
        synced
            .iter()
            .map(|(_, line)| line.as_str())
            .collect::<Vec<_>>()
            .join("\n")
    } else {
        String::new()
    };

    if instrumental && synced.is_empty() && plain.is_empty() {
        return Some(LyricsData {
            synced: Vec::new(),
            plain: String::new(),
            instrumental: true,
            source: "LRCLIB".into(),
        });
    }

    if synced.is_empty() && plain.is_empty() {
        return None;
    }

    Some(LyricsData {
        synced,
        plain,
        instrumental,
        source: "LRCLIB".into(),
    })
}

async fn query_lrclib_get_url(url: &str) -> QueryOutcome {
    let resp = match http_client().get(url).send().await {
        Ok(r) => r,
        Err(_) => return QueryOutcome::TransientError,
    };
    let status = resp.status();
    if status.is_success() {
        let json: serde_json::Value = match resp.json().await {
            Ok(v) => v,
            Err(_) => return QueryOutcome::TransientError,
        };
        match extract_lyrics_from_item(&json) {
            Some(data) => QueryOutcome::Found(data),
            None => QueryOutcome::NotFound,
        }
    } else if status == StatusCode::NOT_FOUND
        || (status.is_client_error() && status != StatusCode::TOO_MANY_REQUESTS)
    {
        QueryOutcome::NotFound
    } else {
        QueryOutcome::TransientError
    }
}

async fn query_lrclib_get(artist: &str, title: &str, duration_sec: u64) -> QueryOutcome {
    let artist_enc = urlencoding::encode(artist);
    let title_enc = urlencoding::encode(title);

    if duration_sec > 0 {
        let url_with_duration = format!(
            "https://lrclib.net/api/get?artist_name={artist_enc}&track_name={title_enc}&duration={duration_sec}"
        );
        match query_lrclib_get_url(&url_with_duration).await {
            QueryOutcome::Found(data) => return QueryOutcome::Found(data),
            QueryOutcome::NotFound => {}
            QueryOutcome::TransientError => return QueryOutcome::TransientError,
        }
    }

    let url = format!(
        "https://lrclib.net/api/get?artist_name={artist_enc}&track_name={title_enc}"
    );
    query_lrclib_get_url(&url).await
}

async fn query_lrclib_search(query: &str, expected_duration_sec: u64) -> QueryOutcome {
    let url = format!(
        "https://lrclib.net/api/search?q={}",
        urlencoding::encode(query)
    );
    let resp = match http_client().get(&url).send().await {
        Ok(r) => r,
        Err(_) => return QueryOutcome::TransientError,
    };
    let status = resp.status();
    if !status.is_success() {
        return if status == StatusCode::NOT_FOUND
            || (status.is_client_error() && status != StatusCode::TOO_MANY_REQUESTS)
        {
            QueryOutcome::NotFound
        } else {
            QueryOutcome::TransientError
        };
    }
    let arr = match resp.json::<serde_json::Value>().await {
        Ok(v) => v,
        Err(_) => return QueryOutcome::TransientError,
    };
    let Some(items) = arr.as_array() else {
        return QueryOutcome::NotFound;
    };

    let mut best: Option<(i32, LyricsData)> = None;
    for item in items.iter().take(12) {
        let Some(data) = extract_lyrics_from_item(item) else {
            continue;
        };
        let mut score: i32 = 0;
        if !data.synced.is_empty() {
            score += 60;
        }
        if expected_duration_sec > 0 {
            if let Some(d) = item["duration"].as_f64() {
                let diff = (d.round() as u64).abs_diff(expected_duration_sec);
                if diff <= 4 {
                    score += 50;
                } else if diff <= 12 {
                    score += 25;
                } else if diff > 35 {
                    score -= 40;
                }
            }
        }
        if best.as_ref().map(|(s, _)| score > *s).unwrap_or(true) {
            best = Some((score, data));
        }
    }
    match best {
        Some((_, d)) => QueryOutcome::Found(d),
        None => QueryOutcome::NotFound,
    }
}

fn decode_html_entities(input: &str) -> String {
    if !input.contains('&') {
        return input.to_string();
    }
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let after = &rest[amp + 1..];
        if let Some(semi) = after.find(';') {
            if semi <= 12 {
                let entity = &after[..semi];
                let decoded = match entity {
                    "amp" => Some("&".to_string()),
                    "lt" => Some("<".to_string()),
                    "gt" => Some(">".to_string()),
                    "quot" => Some("\"".to_string()),
                    "apos" => Some("'".to_string()),
                    "nbsp" => Some(" ".to_string()),
                    "mdash" => Some("—".to_string()),
                    "ndash" => Some("–".to_string()),
                    "hellip" => Some("…".to_string()),
                    _ if entity.starts_with("#x") || entity.starts_with("#X") => {
                        u32::from_str_radix(&entity[2..], 16)
                            .ok()
                            .and_then(char::from_u32)
                            .map(|c| c.to_string())
                    }
                    _ if entity.starts_with('#') => entity[1..]
                        .parse::<u32>()
                        .ok()
                        .and_then(char::from_u32)
                        .map(|c| c.to_string()),
                    _ => None,
                };
                if let Some(val) = decoded {
                    out.push_str(&val);
                    rest = &after[semi + 1..];
                    continue;
                }
            }
        }
        out.push('&');
        rest = after;
    }
    out.push_str(rest);
    out
}

/// Извлекает текст песни из HTML-страницы Genius по всем блокам `data-lyrics-container="true"`.
/// Аккуратно отслеживает вложенные `<div>`, пропускает служебные блоки `data-exclude-from-selection="true"`,
/// заменяет `<br>` на перенос строки, очищает теги и декодирует HTML-сущности.
pub fn parse_genius_lyrics_html(html: &str) -> Option<String> {
    let mut containers: Vec<String> = Vec::new();
    let needle = "data-lyrics-container=\"true\"";
    let mut scan_pos = 0usize;

    while let Some(rel) = html[scan_pos..].find(needle) {
        let attr_idx = scan_pos + rel;
        let Some(tag_start) = html[..attr_idx].rfind('<') else {
            scan_pos = attr_idx + needle.len();
            continue;
        };
        let Some(rel_gt) = html[attr_idx..].find('>') else {
            break;
        };
        let content_start = attr_idx + rel_gt + 1;

        // Ищем парный закрывающий </div> с учётом вложенности
        let mut depth: i32 = 1;
        let mut cursor = content_start;
        let bytes = html.as_bytes();
        let mut content_end = html.len();
        let mut skip_depth: i32 = 0;
        let mut cleaned_fragment = String::new();

        while cursor < bytes.len() && depth > 0 {
            if let Some(rel_lt) = html[cursor..].find('<') {
                let text_end = cursor + rel_lt;
                if skip_depth == 0 {
                    cleaned_fragment.push_str(&html[cursor..text_end]);
                }
                let Some(rel_close) = html[text_end..].find('>') else {
                    break;
                };
                let tag_end = text_end + rel_close + 1;
                let tag_raw = &html[text_end..tag_end];
                let tag_lc = tag_raw.to_ascii_lowercase();

                if tag_lc.starts_with("<div") && !tag_lc.ends_with("/>") {
                    depth += 1;
                    if skip_depth > 0 {
                        skip_depth += 1;
                    } else if tag_lc.contains("data-exclude-from-selection=\"true\"") {
                        skip_depth = 1;
                    }
                } else if tag_lc.starts_with("</div") {
                    depth -= 1;
                    if depth == 0 {
                        content_end = text_end;
                        break;
                    }
                    if skip_depth > 0 {
                        skip_depth -= 1;
                    } else {
                        cleaned_fragment.push('\n');
                    }
                } else if skip_depth == 0 {
                    if tag_lc.starts_with("<br")
                        || tag_lc.starts_with("</p")
                        || tag_lc.starts_with("</li")
                    {
                        cleaned_fragment.push('\n');
                    }
                }
                cursor = tag_end;
            } else {
                if skip_depth == 0 {
                    cleaned_fragment.push_str(&html[cursor..]);
                }
                break;
            }
        }

        let _ = tag_start;
        let decoded = decode_html_entities(&cleaned_fragment);
        let trimmed = decoded.trim();
        if !trimmed.is_empty() {
            containers.push(trimmed.to_string());
        }
        scan_pos = content_end.max(content_start);
    }

    if containers.is_empty() {
        return None;
    }

    let joined = containers.join("\n");
    let mut normalized_lines: Vec<String> = Vec::new();
    let mut prev_blank = false;
    for line in joined.lines() {
        let t = line.trim();
        if t.is_empty() {
            if !prev_blank && !normalized_lines.is_empty() {
                normalized_lines.push(String::new());
                prev_blank = true;
            }
        } else {
            normalized_lines.push(t.to_string());
            prev_blank = false;
        }
    }
    while normalized_lines.last().map(|l| l.is_empty()).unwrap_or(false) {
        normalized_lines.pop();
    }

    let result = normalized_lines.join("\n");
    if result.len() < 12 {
        None
    } else {
        Some(result)
    }
}

fn score_genius_hit(hit: &serde_json::Value, artist: &str, title: &str) -> i32 {
    let res = &hit["result"];
    let url = res["url"].as_str().unwrap_or_default();
    if !url.starts_with("https://genius.com/") {
        return -1000;
    }
    let hit_title = clean_track_title(res["title"].as_str().unwrap_or_default()).to_lowercase();
    let hit_artist = res["primary_artist"]["name"]
        .as_str()
        .or_else(|| res["artist_names"].as_str())
        .unwrap_or_default()
        .to_lowercase();
    let full_title = res["full_title"].as_str().unwrap_or_default().to_lowercase();

    let want_title = clean_track_title(title).to_lowercase();
    let want_artist = crate::artist::primary_artist_name(artist).to_lowercase();

    let want_title_lat = crate::audio_source::translit_ru_to_lat_pub(&want_title);
    let want_artist_lat = crate::audio_source::translit_ru_to_lat_pub(&want_artist);
    let hit_title_lat = crate::audio_source::translit_ru_to_lat_pub(&hit_title);
    let hit_artist_lat = crate::audio_source::translit_ru_to_lat_pub(&hit_artist);

    let mut score = 0i32;
    if hit_title == want_title || (!want_title_lat.is_empty() && hit_title_lat == want_title_lat) {
        score += 120;
    } else if hit_title.contains(&want_title)
        || want_title.contains(&hit_title)
        || (!want_title_lat.is_empty() && hit_title_lat.contains(&want_title_lat))
    {
        score += 75;
    } else {
        score -= 80;
    }

    if !want_artist.is_empty() {
        if hit_artist == want_artist
            || (!want_artist_lat.is_empty() && hit_artist_lat == want_artist_lat)
        {
            score += 100;
        } else if hit_artist.contains(&want_artist)
            || want_artist.contains(&hit_artist)
            || full_title.contains(&want_artist)
            || (!want_artist_lat.is_empty() && hit_artist_lat.contains(&want_artist_lat))
        {
            score += 60;
        } else {
            score -= 60;
        }
    }

    // Понижаем переводы и ремиксы, если их не было в исходном названии
    let is_translation = hit_title.contains("translation")
        || hit_title.contains("перевод")
        || url.contains("-translation-");
    if is_translation && !want_title.contains("translation") && !want_title.contains("перевод") {
        score -= 110;
    }
    score
}

async fn query_genius(artist: &str, title: &str) -> QueryOutcome {
    let primary_artist = crate::artist::primary_artist_name(artist);
    let clean_title = clean_track_title(title);
    let query = format!("{primary_artist} {clean_title}");
    let search_url = format!(
        "https://genius.com/api/search/multi?q={}",
        urlencoding::encode(&query)
    );

    let resp = match genius_http_client()
        .get(&search_url)
        .header("Accept", "application/json")
        .send()
        .await
    {
        Ok(r) => r,
        Err(_) => return QueryOutcome::TransientError,
    };

    let status = resp.status();
    if status == StatusCode::FORBIDDEN || status == StatusCode::TOO_MANY_REQUESTS || status.is_server_error() {
        return QueryOutcome::TransientError;
    }
    if !status.is_success() {
        return QueryOutcome::NotFound;
    }

    let body = match resp.text().await {
        Ok(t) => t,
        Err(_) => return QueryOutcome::TransientError,
    };
    if !body.trim_start().starts_with('{') {
        // HTML-страница / anti-bot challenge — не кэшируем как постоянный промах
        return QueryOutcome::TransientError;
    }
    let json: serde_json::Value = match serde_json::from_str(&body) {
        Ok(v) => v,
        Err(_) => return QueryOutcome::TransientError,
    };

    let Some(sections) = json["response"]["sections"].as_array() else {
        return QueryOutcome::NotFound;
    };

    let mut candidates: Vec<(i32, String)> = Vec::new();
    for sec in sections {
        let sec_type = sec["type"].as_str().unwrap_or_default();
        if sec_type != "song" && sec_type != "top_hit" {
            continue;
        }
        if let Some(hits) = sec["hits"].as_array() {
            for hit in hits.iter().take(6) {
                if sec_type == "top_hit" && hit["type"].as_str() != Some("song") {
                    continue;
                }
                let sc = score_genius_hit(hit, artist, title);
                if sc >= 30 {
                    if let Some(u) = hit["result"]["url"].as_str() {
                        if !candidates.iter().any(|(_, existing)| existing == u) {
                            candidates.push((sc, u.to_string()));
                        }
                    }
                }
            }
        }
    }
    candidates.sort_by(|a, b| b.0.cmp(&a.0));

    let Some((_, song_url)) = candidates.into_iter().next() else {
        return QueryOutcome::NotFound;
    };

    let page_resp = match genius_http_client()
        .get(&song_url)
        .header("Accept", "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8")
        .send()
        .await
    {
        Ok(r) => r,
        Err(_) => return QueryOutcome::TransientError,
    };
    let pstatus = page_resp.status();
    if pstatus == StatusCode::FORBIDDEN || pstatus == StatusCode::TOO_MANY_REQUESTS || pstatus.is_server_error() {
        return QueryOutcome::TransientError;
    }
    if !pstatus.is_success() {
        return QueryOutcome::NotFound;
    }
    let html = match page_resp.text().await {
        Ok(h) => h,
        Err(_) => return QueryOutcome::TransientError,
    };

    if let Some(plain) = parse_genius_lyrics_html(&html) {
        QueryOutcome::Found(LyricsData {
            synced: Vec::new(),
            plain,
            instrumental: false,
            source: "Genius".into(),
        })
    } else if html.contains("cf_chl_opt") || html.contains("cloudflare") {
        QueryOutcome::TransientError
    } else {
        QueryOutcome::NotFound
    }
}

/// Загружает текст песни: сначала LRCLIB (синхронные караоке-тайминги), затем фолбэк на Genius.
/// Кэширует результат по `track_id` (если задан) и по паре `artist|title` в памяти и на диске.
pub async fn fetch_lyrics_for_track(
    track_id: &str,
    artist: &str,
    title: &str,
    duration_sec: u64,
) -> Option<LyricsData> {
    let primary_artist = crate::artist::primary_artist_name(artist);
    let clean_title = clean_track_title(title);
    if primary_artist.is_empty() || clean_title.is_empty() {
        return None;
    }

    let clean_tid = track_id.trim();
    let id_key = (!clean_tid.is_empty()).then(|| format!("id:{clean_tid}"));
    let text_key = format!(
        "{}|{}",
        primary_artist.to_lowercase(),
        clean_title.to_lowercase()
    );

    // 1. Проверяем кэш в памяти (сначала по track_id, затем по artist|title)
    {
        let cache = lyrics_cache().read().await;
        for key in id_key.iter().chain(std::iter::once(&text_key)) {
            if let Some(entry) = cache.get(key) {
                match entry {
                    MemCacheEntry::Hit(data) => return Some(data.clone()),
                    MemCacheEntry::Miss(recorded_at) if recorded_at.elapsed() < MISS_CACHE_TTL => {
                        return None;
                    }
                    MemCacheEntry::Miss(_) => {}
                }
            }
        }
    }

    // 2. Проверяем дисковый кэш (сначала по track_id, затем по artist|title)
    let id_key_disk = id_key.clone();
    let text_key_disk = text_key.clone();
    if let Ok(Some(disk_data)) = tokio::task::spawn_blocking(move || {
        if let Some(ref ik) = id_key_disk {
            if let Some(hit) = disk_cache_get(ik) {
                return Some(hit);
            }
        }
        disk_cache_get(&text_key_disk)
    })
    .await
    {
        if let Some(ref ik) = id_key {
            insert_mem_cache(ik.clone(), MemCacheEntry::Hit(disk_data.clone())).await;
        }
        insert_mem_cache(text_key, MemCacheEntry::Hit(disk_data.clone())).await;
        return Some(disk_data);
    }

    let mut had_transient_error = false;

    // 3. Точный запрос к LRCLIB /api/get (с duration, при 404/пустом ответе — без duration)
    let mut found = match query_lrclib_get(&primary_artist, &clean_title, duration_sec).await {
        QueryOutcome::Found(data) => Some(data),
        QueryOutcome::NotFound => None,
        QueryOutcome::TransientError => {
            had_transient_error = true;
            None
        }
    };

    // 4. Поиск по полному запросу в LRCLIB (находит совпадения даже при кириллице/транслите)
    if found.is_none() || found.as_ref().map(|l| l.synced.is_empty()).unwrap_or(true) {
        let q = format!("{primary_artist} {clean_title}");
        match query_lrclib_search(&q, duration_sec).await {
            QueryOutcome::Found(searched) => {
                let searched_is_better = found.is_none() || !searched.synced.is_empty();
                if searched_is_better {
                    found = Some(searched);
                }
            }
            QueryOutcome::NotFound => {}
            QueryOutcome::TransientError => {
                had_transient_error = true;
            }
        }
    }

    // 5. Попытка в LRCLIB с исходной строкой artist (например "MiyaGi & Эндшпиль")
    if found.is_none() && artist.trim() != primary_artist {
        let q = format!("{} {clean_title}", artist.trim());
        match query_lrclib_search(&q, duration_sec).await {
            QueryOutcome::Found(searched) => {
                found = Some(searched);
            }
            QueryOutcome::NotFound => {}
            QueryOutcome::TransientError => {
                had_transient_error = true;
            }
        }
    }

    // 6. Фолбэк на публичный веб-API Genius (для свежих и русскоязычных релизов, которых нет в LRCLIB)
    if found.is_none() {
        match query_genius(artist, title).await {
            QueryOutcome::Found(genius_data) => {
                found = Some(genius_data);
            }
            QueryOutcome::NotFound => {}
            QueryOutcome::TransientError => {
                had_transient_error = true;
            }
        }
    }

    if let Some(data) = found {
        if let Some(ref ik) = id_key {
            insert_mem_cache(ik.clone(), MemCacheEntry::Hit(data.clone())).await;
        }
        insert_mem_cache(text_key.clone(), MemCacheEntry::Hit(data.clone())).await;
        let data_for_disk = data.clone();
        let id_key_save = id_key.clone();
        let _ = tokio::task::spawn_blocking(move || {
            if let Some(ik) = id_key_save {
                disk_cache_put(ik, data_for_disk.clone());
            }
            disk_cache_put(text_key, data_for_disk);
        })
        .await;
        Some(data)
    } else {
        if !had_transient_error {
            if let Some(ik) = id_key {
                insert_mem_cache(ik, MemCacheEntry::Miss(Instant::now())).await;
            }
            insert_mem_cache(text_key, MemCacheEntry::Miss(Instant::now())).await;
        }
        None
    }
}

/// Обратная совместимость: загрузка текста по `(artist, title, duration_sec)`.
#[allow(dead_code)]
pub async fn fetch_lyrics(artist: &str, title: &str, duration_sec: u64) -> Option<LyricsData> {
    fetch_lyrics_for_track("", artist, title, duration_sec).await
}

fn translation_cache() -> &'static RwLock<HashMap<String, Vec<String>>> {
    static CACHE: OnceLock<RwLock<HashMap<String, Vec<String>>>> = OnceLock::new();
    CACHE.get_or_init(|| RwLock::new(HashMap::new()))
}

#[derive(Default, Serialize, Deserialize)]
struct DiskTranslationCache {
    entries: HashMap<String, Vec<String>>,
    order: VecDeque<String>,
}

fn translation_disk_cache_path() -> PathBuf {
    crate::auth::app_data_dir()
        .join("cache")
        .join("lyrics_translations.json")
}

fn translation_disk_lock() -> &'static Mutex<()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
}

fn load_translation_disk_cache() -> DiskTranslationCache {
    let path = translation_disk_cache_path();
    let Ok(bytes) = std::fs::read(&path) else {
        return DiskTranslationCache::default();
    };
    serde_json::from_slice::<DiskTranslationCache>(&bytes).unwrap_or_default()
}

fn translation_disk_cache_get(key: &str) -> Option<Vec<String>> {
    let _guard = translation_disk_lock().lock().ok()?;
    let cache = load_translation_disk_cache();
    cache.entries.get(key).cloned()
}

fn translation_disk_cache_put(key: String, lines: Vec<String>) {
    let Ok(_guard) = translation_disk_lock().lock() else {
        return;
    };
    let mut cache = load_translation_disk_cache();
    if cache.entries.contains_key(&key) {
        cache.order.retain(|k| k != &key);
    }
    cache.order.push_back(key.clone());
    cache.entries.insert(key, lines);
    while cache.order.len() > MAX_DISK_TRANSLATION_ENTRIES {
        if let Some(oldest) = cache.order.pop_front() {
            cache.entries.remove(&oldest);
        }
    }
    if let Ok(bytes) = serde_json::to_vec(&cache) {
        let _ = write_atomic(&translation_disk_cache_path(), &bytes);
    }
}

fn translation_cache_key(track_id: &str, source_lines: &[String]) -> String {
    let tid = track_id.trim();
    if !tid.is_empty() {
        format!("{tid}:ru")
    } else {
        let mut h: u64 = 0xcbf29ce484222325;
        for line in source_lines {
            for b in line.trim().to_lowercase().as_bytes() {
                h ^= *b as u64;
                h = h.wrapping_mul(0x100000001b3);
            }
            h ^= 0xff;
            h = h.wrapping_mul(0x100000001b3);
        }
        format!("hash:{h:016x}:ru")
    }
}

fn extract_source_lines(lyrics: &LyricsData) -> Vec<String> {
    if !lyrics.synced.is_empty() {
        lyrics.synced.iter().map(|(_, s)| s.clone()).collect()
    } else {
        lyrics.plain.lines().map(ToString::to_string).collect()
    }
}

#[allow(dead_code)]
fn build_translation_batches(
    indexed_lines: &[(usize, String)],
    max_url_len: usize,
) -> Vec<Vec<(usize, String)>> {
    let max_encoded_q = max_url_len
        .saturating_sub(TRANSLATE_URL_PREFIX.len())
        .max(64);
    let mut batches: Vec<Vec<(usize, String)>> = Vec::new();
    let mut current: Vec<(usize, String)> = Vec::new();
    let mut current_encoded_len: usize = 0;

    for (idx, line) in indexed_lines {
        let encoded_len = urlencoding::encode(line).len();
        let sep_len = if current.is_empty() { 0 } else { 3 }; // "%0A"
        if !current.is_empty() && current_encoded_len + sep_len + encoded_len > max_encoded_q {
            batches.push(std::mem::take(&mut current));
            current_encoded_len = 0;
        }
        if !current.is_empty() {
            current_encoded_len += 3;
        }
        current_encoded_len += encoded_len;
        current.push((*idx, line.clone()));
    }
    if !current.is_empty() {
        batches.push(current);
    }
    batches
}

fn build_translation_char_batches(
    indexed_lines: &[(usize, String)],
    max_chars: usize,
) -> Vec<Vec<(usize, String)>> {
    let limit = max_chars.max(120);
    let sep_chars = TRANSLATE_LINE_DELIMITER.chars().count();
    let mut batches: Vec<Vec<(usize, String)>> = Vec::new();
    let mut current: Vec<(usize, String)> = Vec::new();
    let mut current_chars: usize = 0;

    for (idx, line) in indexed_lines {
        let line_chars = line.chars().count();
        let add_sep = if current.is_empty() { 0 } else { sep_chars };
        if !current.is_empty() && current_chars + add_sep + line_chars > limit {
            batches.push(std::mem::take(&mut current));
            current_chars = 0;
        }
        if !current.is_empty() {
            current_chars += sep_chars;
        }
        current_chars += line_chars;
        current.push((*idx, line.clone()));
    }
    if !current.is_empty() {
        batches.push(current);
    }
    batches
}

fn parse_google_translate_raw(json: &serde_json::Value) -> Result<String, String> {
    let segments = json
        .get(0)
        .and_then(|v| v.as_array())
        .ok_or_else(|| "Неожиданный формат ответа Google Translate".to_string())?;

    let mut combined = String::new();
    for seg in segments {
        if let Some(piece) = seg.get(0).and_then(|v| v.as_str()) {
            combined.push_str(piece);
        }
    }
    Ok(combined)
}

#[allow(dead_code)]
fn parse_google_translate_json(json: &serde_json::Value) -> Result<Vec<String>, String> {
    let combined = parse_google_translate_raw(json)?;
    let normalized = combined.replace("\r\n", "\n");
    let trimmed = normalized.trim_end_matches('\n');
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    Ok(trimmed
        .split('\n')
        .map(|line| line.trim().to_string())
        .collect())
}

fn parse_clients5_translate_raw(json: &serde_json::Value) -> Result<String, String> {
    // clients5?client=dict-chrome-ex&sl=auto&tl=ru возвращает либо [["перевод", "en"]],
    // либо ["перевод", "en"], либо массив сегментов.
    let arr = json
        .as_array()
        .ok_or_else(|| "Неожиданный формат ответа clients5".to_string())?;
    if arr.is_empty() {
        return Err("Пустой ответ clients5".to_string());
    }
    if let Some(first_str) = arr[0].as_str() {
        return Ok(first_str.to_string());
    }
    let mut combined = String::new();
    for item in arr {
        if let Some(s) = item.as_str() {
            combined.push_str(s);
        } else if let Some(inner) = item.as_array() {
            if let Some(s) = inner.first().and_then(|v| v.as_str()) {
                combined.push_str(s);
            }
        }
    }
    if combined.trim().is_empty() {
        Err("Пустой текст ответа clients5".to_string())
    } else {
        Ok(combined)
    }
}

fn parse_lingva_translate_raw(json: &serde_json::Value) -> Result<String, String> {
    json.get("translation")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| "Пустой ответ Lingva".to_string())
}

fn parse_mymemory_translate_raw(json: &serde_json::Value) -> Result<String, String> {
    let status_ok = json
        .get("responseStatus")
        .and_then(|v| v.as_u64().or_else(|| v.as_str().and_then(|s| s.parse().ok())))
        .map(|s| s == 200)
        .unwrap_or(false);
    if !status_ok {
        return Err("MyMemory вернул статус != 200".to_string());
    }
    let text = json
        .get("responseData")
        .and_then(|v| v.get("translatedText"))
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .trim();
    if text.is_empty()
        || text.contains("MYMEMORY WARNING")
        || text.contains("PLEASE SELECT TWO DISTINCT LANGUAGES")
    {
        return Err("MyMemory вернул лимит/предупреждение".to_string());
    }
    Ok(text.to_string())
}

fn join_lines_with_delimiter(lines: &[&str]) -> String {
    lines
        .iter()
        .map(|l| l.replace("|||", "|"))
        .collect::<Vec<_>>()
        .join(TRANSLATE_LINE_DELIMITER)
}

fn align_parts_to_count(mut parts: Vec<String>, expected: usize, originals: &[&str]) -> Vec<String> {
    if expected == 0 {
        return Vec::new();
    }
    if parts.len() == expected {
        return parts;
    }
    if parts.len() > expected {
        // Если переводчик вставил лишний перенос строки, склеиваем хвост в последнюю строку.
        let tail = parts.split_off(expected - 1).join(" ");
        parts.push(tail.trim().to_string());
        return parts;
    }
    // Если строк чуть меньше — дополняем оригиналом, чтобы индексы всегда совпадали 1-к-1 без повторного спама HTTP.
    while parts.len() < expected {
        let fallback = originals.get(parts.len()).copied().unwrap_or_default();
        parts.push(fallback.to_string());
    }
    parts
}

fn split_translated_block(raw: &str, originals: &[&str]) -> Vec<String> {
    let expected = originals.len();
    if expected == 0 {
        return Vec::new();
    }
    let normalized = raw.replace("\r\n", "\n");
    if expected == 1 {
        let single = normalized
            .replace("|||", " ")
            .lines()
            .map(|l| l.trim())
            .filter(|l| !l.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        return vec![if single.is_empty() {
            originals[0].to_string()
        } else {
            single
        }];
    }

    // 1. Основной способ: строго по разделителю `|||`
    let by_delim: Vec<String> = normalized
        .split("|||")
        .map(|seg| {
            seg.lines()
                .map(|l| l.trim())
                .filter(|l| !l.is_empty())
                .collect::<Vec<_>>()
                .join(" ")
        })
        .collect();
    if by_delim.len() == expected {
        return by_delim;
    }

    // 2. Фолбэк: по переводам строк (игнорируя голые `|||`)
    let by_nl: Vec<String> = normalized
        .lines()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty() && *l != "|||")
        .map(|l| l.replace("|||", "").trim().to_string())
        .filter(|l| !l.is_empty())
        .collect();
    if by_nl.len() == expected {
        return by_nl;
    }

    // 3. Выбираем наиболее близкое разбиение и аккуратно выравниваем длину 1-к-1
    let delim_diff = by_delim.len().abs_diff(expected);
    let nl_diff = by_nl.len().abs_diff(expected);
    if by_delim.len() > 1 && delim_diff <= nl_diff {
        align_parts_to_count(by_delim, expected, originals)
    } else if !by_nl.is_empty() {
        align_parts_to_count(by_nl, expected, originals)
    } else {
        align_parts_to_count(by_delim, expected, originals)
    }
}

async fn request_google_gtx_post(lines: &[&str]) -> Result<Vec<String>, String> {
    let joined = join_lines_with_delimiter(lines);
    let resp = http_client()
        .post(TRANSLATE_GTX_POST_URL)
        .timeout(Duration::from_millis(4500))
        .header("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/134.0.0.0 Safari/537.36")
        .form(&[("q", joined.as_str())])
        .send()
        .await
        .map_err(|e| format!("gtx network: {e}"))?;

    let status = resp.status();
    if !status.is_success() {
        return Err(format!("gtx HTTP {status}"));
    }
    let json: serde_json::Value = resp
        .json()
        .await
        .map_err(|e| format!("gtx json: {e}"))?;
    let raw = parse_google_translate_raw(&json)?;
    Ok(split_translated_block(&raw, lines))
}

async fn request_google_clients5_post(lines: &[&str]) -> Result<Vec<String>, String> {
    let joined = join_lines_with_delimiter(lines);
    let resp = http_client()
        .post(TRANSLATE_CLIENTS5_POST_URL)
        .timeout(Duration::from_millis(4500))
        .header("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/134.0.0.0 Safari/537.36")
        .form(&[("q", joined.as_str())])
        .send()
        .await
        .map_err(|e| format!("clients5 network: {e}"))?;

    let status = resp.status();
    if !status.is_success() {
        return Err(format!("clients5 HTTP {status}"));
    }
    let json: serde_json::Value = resp
        .json()
        .await
        .map_err(|e| format!("clients5 json: {e}"))?;
    let raw = parse_clients5_translate_raw(&json)?;
    Ok(split_translated_block(&raw, lines))
}

async fn request_lingva_instance(base_url: &str, lines: &[&str]) -> Result<Vec<String>, String> {
    // Lingva принимает текст в URL-сегменте, поэтому режем на подблоки <= 1000 символов.
    let indexed: Vec<(usize, String)> = lines
        .iter()
        .enumerate()
        .map(|(i, s)| (i, (*s).to_string()))
        .collect();
    let sub_batches = build_translation_char_batches(&indexed, 1000);
    let mut out = Vec::with_capacity(lines.len());

    for (bi, sub) in sub_batches.iter().enumerate() {
        if bi > 0 {
            tokio::time::sleep(Duration::from_millis(180)).await;
        }
        let sub_refs: Vec<&str> = sub.iter().map(|(_, s)| s.as_str()).collect();
        let joined = join_lines_with_delimiter(&sub_refs);
        let encoded = urlencoding::encode(&joined);
        let url = format!("{base_url}/api/v1/auto/ru/{encoded}");
        let resp = http_client()
            .get(&url)
            .timeout(Duration::from_secs(4))
            .send()
            .await
            .map_err(|e| format!("lingva({base_url}) network: {e}"))?;
        let status = resp.status();
        if !status.is_success() {
            return Err(format!("lingva({base_url}) HTTP {status}"));
        }
        let json: serde_json::Value = resp
            .json()
            .await
            .map_err(|e| format!("lingva({base_url}) json: {e}"))?;
        let raw = parse_lingva_translate_raw(&json)?;
        out.extend(split_translated_block(&raw, &sub_refs));
    }
    Ok(out)
}

async fn request_mymemory(lines: &[&str]) -> Result<Vec<String>, String> {
    // MyMemory имеет лимит 500 символов на один запрос — режем на компактные блоки <= 420 символов.
    let indexed: Vec<(usize, String)> = lines
        .iter()
        .enumerate()
        .map(|(i, s)| (i, (*s).to_string()))
        .collect();
    let sub_batches = build_translation_char_batches(&indexed, 420);
    let mut out = Vec::with_capacity(lines.len());

    for (bi, sub) in sub_batches.iter().enumerate() {
        if bi > 0 {
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        let sub_refs: Vec<&str> = sub.iter().map(|(_, s)| s.as_str()).collect();
        let joined = join_lines_with_delimiter(&sub_refs);
        let url = format!(
            "{MYMEMORY_API_URL}?q={}&langpair=en|ru",
            urlencoding::encode(&joined)
        );
        let resp = http_client()
            .get(&url)
            .timeout(Duration::from_secs(4))
            .send()
            .await
            .map_err(|e| format!("mymemory network: {e}"))?;
        let status = resp.status();
        if !status.is_success() {
            return Err(format!("mymemory HTTP {status}"));
        }
        let json: serde_json::Value = resp
            .json()
            .await
            .map_err(|e| format!("mymemory json: {e}"))?;
        let raw = parse_mymemory_translate_raw(&json)?;
        out.extend(split_translated_block(&raw, &sub_refs));
    }
    Ok(out)
}

async fn translate_block_with_fallbacks(lines: &[&str]) -> Result<Vec<String>, String> {
    if lines.is_empty() {
        return Ok(Vec::new());
    }
    let mut errors: Vec<String> = Vec::new();

    // 1. Основной: Google Translate gtx через POST (без лимита длины URL)
    match request_google_gtx_post(lines).await {
        Ok(res) if res.len() == lines.len() => return Ok(res),
        Ok(_) => errors.push("gtx count mismatch".to_string()),
        Err(e) => {
            eprintln!("[Translate] {e}");
            errors.push(e);
        }
    }

    // 2. Фолбэк 1: clients5.google.com dict-chrome-ex через POST
    match request_google_clients5_post(lines).await {
        Ok(res) if res.len() == lines.len() => return Ok(res),
        Ok(_) => errors.push("clients5 count mismatch".to_string()),
        Err(e) => {
            eprintln!("[Translate] {e}");
            errors.push(e);
        }
    }

    // 3. Фолбэк 2: публичные инстансы Lingva (таймаут 4s)
    for instance in LINGVA_INSTANCES {
        match request_lingva_instance(instance, lines).await {
            Ok(res) if res.len() == lines.len() => return Ok(res),
            Ok(_) => errors.push(format!("lingva({instance}) count mismatch")),
            Err(e) => {
                eprintln!("[Translate] {e}");
                errors.push(e);
            }
        }
    }

    // 4. Фолбэк 3: MyMemory API (таймаут 4s)
    match request_mymemory(lines).await {
        Ok(res) if res.len() == lines.len() => return Ok(res),
        Ok(_) => errors.push("mymemory count mismatch".to_string()),
        Err(e) => {
            eprintln!("[Translate] {e}");
            errors.push(e);
        }
    }

    Err(format!(
        "Не удалось перевести текст (все провайдеры недоступны: {})",
        errors.into_iter().take(3).collect::<Vec<_>>().join(" | ")
    ))
}

/// Переводит текст песни на русский язык пакетно (1–2 запроса вместо 50) с цепочкой фолбэков
/// при 429/403/5xx и кэшированием в памяти и на диске по ключу `"{track_id}:ru"`.
/// Индексы возвращаемого `Vec<String>` строго 1-к-1 соответствуют `lyrics.synced`
/// (если не пуст) либо `lyrics.plain.lines()`. Пустые/пробельные строки сохраняются как `""`.
#[allow(dead_code)]
pub async fn translate_lyrics_to_ru(
    track_id: &str,
    lyrics: &LyricsData,
) -> Result<Vec<String>, String> {
    let source_lines = extract_source_lines(lyrics);
    if source_lines.is_empty() {
        return Ok(Vec::new());
    }

    let cache_key = translation_cache_key(track_id, &source_lines);

    // 1. Кэш в памяти
    if let Some(cached) = translation_cache().read().await.get(&cache_key).cloned() {
        if cached.len() == source_lines.len() {
            return Ok(cached);
        }
    }

    // 2. Кэш на диске (`cache/lyrics_translations.json`)
    let disk_key = cache_key.clone();
    if let Ok(Some(disk_cached)) =
        tokio::task::spawn_blocking(move || translation_disk_cache_get(&disk_key)).await
    {
        if disk_cached.len() == source_lines.len() {
            let mut mem = translation_cache().write().await;
            mem.insert(cache_key, disk_cached.clone());
            return Ok(disk_cached);
        }
    }

    let mut result = vec![String::new(); source_lines.len()];
    let indexed_non_empty: Vec<(usize, String)> = source_lines
        .iter()
        .enumerate()
        .filter_map(|(i, line)| {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some((i, trimmed.to_string()))
            }
        })
        .collect();

    if indexed_non_empty.is_empty() {
        return Ok(result);
    }

    // Пакетный перевод: склеиваем в 1–2 блока до 3500 символов через `\n|||\n` с паузой 250ms между блоками
    let batches = build_translation_char_batches(&indexed_non_empty, MAX_TRANSLATE_BLOCK_CHARS);
    for (bi, batch) in batches.into_iter().enumerate() {
        if bi > 0 {
            tokio::time::sleep(Duration::from_millis(TRANSLATE_BLOCK_PAUSE_MS)).await;
        }
        let refs: Vec<&str> = batch.iter().map(|(_, s)| s.as_str()).collect();
        let translated = translate_block_with_fallbacks(&refs).await?;
        for ((orig_idx, _), tr_line) in batch.into_iter().zip(translated.into_iter()) {
            result[orig_idx] = tr_line;
        }
    }

    {
        let mut cache = translation_cache().write().await;
        if cache.len() >= MAX_TRANSLATION_CACHE_ENTRIES && !cache.contains_key(&cache_key) {
            if let Some(victim) = cache.keys().next().cloned() {
                cache.remove(&victim);
            }
        }
        cache.insert(cache_key.clone(), result.clone());
    }

    let disk_val = result.clone();
    let _ = tokio::task::spawn_blocking(move || translation_disk_cache_put(cache_key, disk_val))
        .await;

    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::{
        build_translation_batches, clean_track_title, extract_source_lines,
        parse_google_translate_json, parse_lrc, LyricsData, MAX_TRANSLATE_URL_LEN,
        TRANSLATE_URL_PREFIX,
    };

    #[test]
    fn parses_lrc_timestamps_and_multi_tags() {
        let sample = "\
[ti:Test Song]
[00:12.50]Первая строка
[00:25.125]Вторая строка
[00:40.00][01:20.00]Припев
";
        let lines = parse_lrc(sample);
        assert_eq!(lines.len(), 4);
        assert!((lines[0].0 - 12.5).abs() < 0.01);
        assert_eq!(lines[0].1, "Первая строка");
        assert!((lines[1].0 - 25.125).abs() < 0.01);
        assert_eq!(lines[2].1, "Припев");
        assert!((lines[3].0 - 80.0).abs() < 0.01);
        assert_eq!(lines[3].1, "Припев");
    }

    #[test]
    fn applies_lrc_offset_and_clamps_to_zero() {
        let sample_pos = "\
[offset:+500]
[00:00.20]Start
[00:10.00]Middle
";
        let lines = parse_lrc(sample_pos);
        assert_eq!(lines.len(), 2);
        assert!((lines[0].0 - 0.0).abs() < 0.001);
        assert!((lines[1].0 - 9.5).abs() < 0.001);

        let sample_neg = "\
[OFFSET:-250]
[00:10.00]Delayed
";
        let lines_neg = parse_lrc(sample_neg);
        assert_eq!(lines_neg.len(), 1);
        assert!((lines_neg[0].0 - 10.25).abs() < 0.001);
    }

    #[test]
    fn strips_inline_word_level_timestamps() {
        let sample = "\
[00:12.00] <00:12.04> When <00:12.16> the <00:12.825> truth <00:13.20> is found
[00:15.00]Hel<00:15.20>lo <00:15.50>world
[00:18.00]I <3 you <00:18.450> always
";
        let lines = parse_lrc(sample);
        assert_eq!(lines.len(), 3);
        assert_eq!(lines[0].1, "When the truth is found");
        assert_eq!(lines[1].1, "Hello world");
        assert_eq!(lines[2].1, "I <3 you always");
    }

    #[test]
    fn serializes_and_deserializes_lyrics_data() {
        let data = LyricsData {
            synced: vec![(1.5, "Line one".into()), (4.25, "Line two".into())],
            plain: "Line one\nLine two".into(),
            instrumental: false,
            source: "LRCLIB".into(),
        };
        let json = serde_json::to_string(&data).unwrap();
        let decoded: LyricsData = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded, data);
    }

    #[test]
    fn cleans_feat_and_remastered_suffixes() {
        assert_eq!(
            clean_track_title("Untouchable (feat. Rem Digga)"),
            "Untouchable"
        );
        assert_eq!(
            clean_track_title("Song Name - 2024 Remastered"),
            "Song Name"
        );
        assert_eq!(
            clean_track_title("Глаза твои карие (Acoustic)"),
            "Глаза твои карие (Acoustic)"
        );
    }

    #[test]
    fn parses_genius_lyrics_containers_and_strips_excluded_headers() {
        let html = r#"
        <html><body>
        <div data-lyrics-container="true" class="Lyrics__Container">
            <div data-exclude-from-selection="true"><div>5 Contributors</div><div>Translations</div></div>
            [Интро]<br/>Let it show, <i>baby</i><br>Питер на связи &amp; 52&#x27;s
        </div>
        <div data-lyrics-container="true">
            <a href="/123"><span>[Припев]</span></a><br/>
            <span>Сквозь туман &mdash; мы идём вперёд</span>
        </div>
        </body></html>
        "#;
        let parsed = super::parse_genius_lyrics_html(html).expect("should parse Genius lyrics");
        assert!(parsed.contains("[Интро]"));
        assert!(parsed.contains("Let it show, baby"));
        assert!(parsed.contains("Питер на связи & 52's"));
        assert!(parsed.contains("[Припев]"));
        assert!(parsed.contains("Сквозь туман — мы идём вперёд"));
        assert!(!parsed.contains("Contributors"));
        assert!(!parsed.contains("Translations"));
    }

    #[test]
    fn parses_google_translate_json_segments_into_lines() {
        let json: serde_json::Value = serde_json::json!([
            [
                ["Привет, мир\n", "Hello, world\n", null, null, 10],
                ["Как твои дела?\n", "How are you?\n", null, null, 10],
                ["Всё отлично", "All good", null, null, 10]
            ],
            null,
            "en"
        ]);
        let lines = parse_google_translate_json(&json).expect("valid translate JSON");
        assert_eq!(lines, vec!["Привет, мир", "Как твои дела?", "Всё отлично"]);

        // Хвостовой перевод строки и CRLF нормализуются без лишнего пустого элемента
        let trailing_nl: serde_json::Value = serde_json::json!([
            [
                ["Строка 1\r\n", "Line 1\n"],
                ["Строка 2\n", "Line 2\n"]
            ]
        ]);
        assert_eq!(
            parse_google_translate_json(&trailing_nl).unwrap(),
            vec!["Строка 1", "Строка 2"]
        );

        // Невалидная структура возвращает ошибку
        let bad_json = serde_json::json!({"error": "bad"});
        assert!(parse_google_translate_json(&bad_json).is_err());
    }

    #[test]
    fn parses_lrc_fraction_precisions_accurately() {
        let lrc = "\
[01:23]Whole
[01:23.5]Tenths
[01:23.45]Hundredths
[01:23.456]Thousandths
[01:23:45]ColonHundredths
";
        let lines = parse_lrc(lrc);
        assert_eq!(lines.len(), 5);
        assert!((lines[0].0 - 83.000).abs() < 1e-6);
        assert_eq!(lines[0].1, "Whole");
        assert!((lines[1].0 - 83.450).abs() < 1e-6);
        assert_eq!(lines[1].1, "Hundredths");
        assert!((lines[2].0 - 83.450).abs() < 1e-6);
        assert_eq!(lines[2].1, "ColonHundredths");
        assert!((lines[3].0 - 83.456).abs() < 1e-6);
        assert_eq!(lines[3].1, "Thousandths");
        assert!((lines[4].0 - 83.500).abs() < 1e-6);
        assert_eq!(lines[4].1, "Tenths");
    }

    #[test]
    fn chunks_translation_batches_under_url_limit() {
        // Генерируем много строк с пробелами и не-ASCII символами (расширяются при percent-encoding)
        let lines: Vec<(usize, String)> = (0..40)
            .map(|i| {
                (
                    i * 2,
                    format!("Line #{i}: Never gonna give you up, jamais t'abandonner!"),
                )
            })
            .collect();

        let batches = build_translation_batches(&lines, MAX_TRANSLATE_URL_LEN);
        assert!(batches.len() > 1, "expected multiple batches");

        let mut total = 0usize;
        for batch in &batches {
            assert!(!batch.is_empty());
            let joined = batch
                .iter()
                .map(|(_, s)| s.as_str())
                .collect::<Vec<_>>()
                .join("\n");
            let full_url = format!("{TRANSLATE_URL_PREFIX}{}", urlencoding::encode(&joined));
            assert!(
                full_url.len() <= MAX_TRANSLATE_URL_LEN,
                "batch URL too long: {} > {}",
                full_url.len(),
                MAX_TRANSLATE_URL_LEN
            );
            total += batch.len();
        }
        assert_eq!(total, lines.len());

        // Слишком длинная одиночная строка не теряется и попадает в отдельный батч
        let huge = vec![
            (0, "short".to_string()),
            (1, "x".repeat(2000)),
            (2, "tail".to_string()),
        ];
        let huge_batches = build_translation_batches(&huge, MAX_TRANSLATE_URL_LEN);
        assert_eq!(huge_batches.len(), 3);
        assert_eq!(huge_batches[1][0].0, 1);
    }

    #[test]
    fn extracts_source_lines_preferring_synced_over_plain() {
        let synced_lyrics = LyricsData {
            synced: vec![(1.0, "One".into()), (2.0, "".into()), (3.0, "Three".into())],
            plain: "Fallback plain".into(),
            instrumental: false,
            source: "LRCLIB".into(),
        };
        assert_eq!(
            extract_source_lines(&synced_lyrics),
            vec!["One", "", "Three"]
        );

        let plain_lyrics = LyricsData {
            synced: Vec::new(),
            plain: "First line\n\nThird line".into(),
            instrumental: false,
            source: "Genius".into(),
        };
        assert_eq!(
            extract_source_lines(&plain_lyrics),
            vec!["First line", "", "Third line"]
        );
    }

    #[test]
    fn splits_delimiter_aligned_translation_cleanly() {
        let originals = ["Hello world", "How are you", "Good night"];
        let raw = "Привет мир\n|||\nКак дела\n|||\nСпокойной ночи";
        let split = super::split_translated_block(raw, &originals);
        assert_eq!(split, vec!["Привет мир", "Как дела", "Спокойной ночи"]);

        // Даже если переводчик убрал переводы строк вокруг `|||`
        let raw_inline = "Привет мир ||| Как дела ||| Спокойной ночи";
        let split2 = super::split_translated_block(raw_inline, &originals);
        assert_eq!(split2, vec!["Привет мир", "Как дела", "Спокойной ночи"]);

        // Батчинг по 3500 символов собирает песню в 1-2 блока
        let indexed: Vec<(usize, String)> = (0..50)
            .map(|i| (i, format!("Short lyric line number {i} in English")))
            .collect();
        let char_batches = super::build_translation_char_batches(&indexed, 3500);
        assert_eq!(char_batches.len(), 1);
    }

    #[test]
    fn parses_clients5_lingva_and_mymemory_json() {
        let c5_a = serde_json::json!([["Привет\n|||\nМир", "en"]]);
        assert_eq!(
            super::parse_clients5_translate_raw(&c5_a).unwrap(),
            "Привет\n|||\nМир"
        );
        let c5_b = serde_json::json!(["Привет мир", "en"]);
        assert_eq!(
            super::parse_clients5_translate_raw(&c5_b).unwrap(),
            "Привет мир"
        );
        let lingva = serde_json::json!({ "translation": "Привет мир" });
        assert_eq!(
            super::parse_lingva_translate_raw(&lingva).unwrap(),
            "Привет мир"
        );
        let mm_ok = serde_json::json!({
            "responseStatus": 200,
            "responseData": { "translatedText": "Привет мир" }
        });
        assert_eq!(
            super::parse_mymemory_translate_raw(&mm_ok).unwrap(),
            "Привет мир"
        );
        let mm_warn = serde_json::json!({
            "responseStatus": 200,
            "responseData": { "translatedText": "MYMEMORY WARNING: YOU USED ALL AVAILABLE FREE TRANSLATIONS" }
        });
        assert!(super::parse_mymemory_translate_raw(&mm_warn).is_err());
    }

    #[tokio::test]
    #[ignore]
    async fn live_translate_lyrics_no_429() {
        let lyr = LyricsData {
            synced: vec![
                (1.0, "Never gonna give you up".into()),
                (3.0, "Never gonna let you down".into()),
                (5.0, "Never gonna run around and desert you".into()),
                (7.0, "Never gonna make you cry".into()),
            ],
            plain: String::new(),
            instrumental: false,
            source: "LRCLIB".into(),
        };
        let res = super::translate_lyrics_to_ru("live_test_rick_v12010", &lyr)
            .await
            .expect("live translation should succeed without 429");
        println!("LIVE TRANSLATE RU: {res:?}");
        assert_eq!(res.len(), 4);
        assert!(res.iter().all(|s| !s.trim().is_empty()));
    }

    #[tokio::test]
    #[ignore]
    async fn live_fetch_lyrics_alblak_52_let_it_show() {
        let res = super::fetch_lyrics_for_track("live_test_alblak", "ALBLAK 52", "Let It Show", 145).await;
        match res {
            Some(d) => {
                println!(
                    "LIVE LYRICS OK: source={} synced_lines={} plain_len={}\nPREVIEW:\n{}",
                    d.source,
                    d.synced.len(),
                    d.plain.len(),
                    d.plain.lines().take(6).collect::<Vec<_>>().join("\n")
                );
            }
            None => {
                println!("LIVE LYRICS: not found or challenged by Genius Cloudflare from this IP");
            }
        }
    }
}
