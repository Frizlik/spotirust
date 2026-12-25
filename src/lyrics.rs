use crate::auth::WEB_UA;
use std::collections::HashMap;
use std::sync::OnceLock;
use std::time::Duration;
use tokio::sync::RwLock;

#[derive(Clone, Debug, PartialEq)]
pub struct LyricsData {
    /// Синхронизированные строки: (время в секундах, текст строки)
    pub synced: Vec<(f64, String)>,
    /// Обычный текст песни (если нет таймкодов)
    pub plain: String,
    pub instrumental: bool,
    pub source: String,
}

fn http_client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .user_agent(format!("SpotiRust/1.13 ({WEB_UA})"))
            .connect_timeout(Duration::from_secs(6))
            .timeout(Duration::from_secs(10))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new())
    })
}

fn lyrics_cache() -> &'static RwLock<HashMap<String, Option<LyricsData>>> {
    static CACHE: OnceLock<RwLock<HashMap<String, Option<LyricsData>>>> = OnceLock::new();
    CACHE.get_or_init(|| RwLock::new(HashMap::new()))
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

/// Парсит LRC-формат (`[01:23.45]Текст` или `[00:10.00][01:10.00]Припев`) в отсортированный список строк
pub fn parse_lrc(raw: &str) -> Vec<(f64, String)> {
    let mut lines: Vec<(f64, String)> = Vec::new();
    for raw_line in raw.lines() {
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
                // Метаданные вида [ar:...], [ti:...] — пропускаем всю строку
                timestamps.clear();
                break;
            }
        }

        if timestamps.is_empty() {
            continue;
        }
        let text = rest.trim().to_string();
        if text.is_empty() {
            continue;
        }
        for ts in timestamps {
            lines.push((ts, text.clone()));
        }
    }
    lines.sort_by(|a, b| a.0.total_cmp(&b.0));
    lines
}

fn parse_lrc_timestamp(tag: &str) -> Option<f64> {
    let (m_str, s_str) = tag.split_once(':')?;
    let mins: f64 = m_str.trim().parse().ok()?;
    let secs: f64 = s_str.trim().parse().ok()?;
    if mins < 0.0 || secs < 0.0 || secs >= 60.0 {
        return None;
    }
    Some(mins * 60.0 + secs)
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

async fn query_lrclib_get(artist: &str, title: &str) -> Option<LyricsData> {
    let url = format!(
        "https://lrclib.net/api/get?artist_name={}&track_name={}",
        urlencoding::encode(artist),
        urlencoding::encode(title),
    );
    let resp = http_client().get(&url).send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let json: serde_json::Value = resp.json().await.ok()?;
    extract_lyrics_from_item(&json)
}

async fn query_lrclib_search(query: &str, expected_duration_sec: u64) -> Option<LyricsData> {
    let url = format!(
        "https://lrclib.net/api/search?q={}",
        urlencoding::encode(query)
    );
    let resp = http_client().get(&url).send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let arr = resp.json::<serde_json::Value>().await.ok()?;
    let items = arr.as_array()?;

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
    best.map(|(_, d)| d)
}

/// Загружает синхронизированный (LRC) или обычный текст песни из публичного API LRCLIB.
pub async fn fetch_lyrics(artist: &str, title: &str, duration_sec: u64) -> Option<LyricsData> {
    let primary_artist = crate::artist::primary_artist_name(artist);
    let clean_title = clean_track_title(title);
    if primary_artist.is_empty() || clean_title.is_empty() {
        return None;
    }

    let cache_key = format!(
        "{}|{}",
        primary_artist.to_lowercase(),
        clean_title.to_lowercase()
    );
    if let Some(cached) = lyrics_cache().read().await.get(&cache_key).cloned() {
        return cached;
    }

    // 1. Точный запрос с полным именем артиста/трека или очищенным названием
    let mut found = query_lrclib_get(&primary_artist, &clean_title).await;

    // 2. Поиск по полному запросу (находит совпадения даже при кириллице/транслите)
    if found.is_none() || found.as_ref().map(|l| l.synced.is_empty()).unwrap_or(true) {
        let q = format!("{primary_artist} {clean_title}");
        if let Some(searched) = query_lrclib_search(&q, duration_sec).await {
            let searched_is_better = found.is_none() || !searched.synced.is_empty();
            if searched_is_better {
                found = Some(searched);
            }
        }
    }

    // 3. Последняя попытка с исходной строкой artist (например "MiyaGi & Эндшпиль")
    if found.is_none() && artist.trim() != primary_artist {
        let q = format!("{} {clean_title}", artist.trim());
        found = query_lrclib_search(&q, duration_sec).await;
    }

    lyrics_cache()
        .write()
        .await
        .insert(cache_key, found.clone());
    found
}

#[cfg(test)]
mod tests {
    use super::{clean_track_title, parse_lrc};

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
}
