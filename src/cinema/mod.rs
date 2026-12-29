//! Нативный модуль «Кино» (каталог Netflix через TMDB API, кэширование, прогресс просмотра
//! и модульный резолвер видеопотоков через локальный HTTP-прокси `127.0.0.1/stream`).

pub mod resolver;
pub mod tmdb;

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{OnceLock, RwLock};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CinemaMediaType {
    Movie,
    Tv,
}

impl CinemaMediaType {
    pub fn as_str(self) -> &'static str {
        match self {
            CinemaMediaType::Movie => "movie",
            CinemaMediaType::Tv => "tv",
        }
    }

    pub fn label_ru(self) -> &'static str {
        match self {
            CinemaMediaType::Movie => "Фильм",
            CinemaMediaType::Tv => "Сериал",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CinemaItem {
    pub id: u64,
    pub media_type: CinemaMediaType,
    pub title: String,
    #[serde(default)]
    pub original_title: String,
    #[serde(default)]
    pub overview: String,
    #[serde(default)]
    pub poster_url: String,
    #[serde(default)]
    pub backdrop_url: String,
    #[serde(default)]
    pub year: String,
    #[serde(default)]
    pub release_date: String,
    #[serde(default)]
    pub rating: f64,
    #[serde(default)]
    pub genres: Vec<String>,
    #[serde(default)]
    pub imdb_id: Option<String>,
    /// Источник метаданных (`"tmdb"`, `"cinemeta"`, `"tvmaze"`).
    #[serde(default = "default_source_tmdb")]
    pub catalog_source: String,
}

fn default_source_tmdb() -> String {
    "tmdb".to_string()
}

fn is_iso_ymd(s: &str) -> bool {
    if s.len() < 10 {
        return false;
    }
    let b = s.as_bytes();
    b[0..4].iter().all(|c| c.is_ascii_digit())
        && b[4] == b'-'
        && b[5..7].iter().all(|c| c.is_ascii_digit())
        && b[7] == b'-'
        && b[8..10].iter().all(|c| c.is_ascii_digit())
}

impl CinemaItem {
    pub fn progress_key(&self) -> String {
        format!("{}:{}", self.media_type.as_str(), self.id)
    }

    /// Возвращает `true` для ещё не вышедших фильмов и сериалов (по дате релиза `YYYY-MM-DD`,
    /// будущему году или статусу `TBA`/`TBD`), чтобы скрывать их в подборках каталога по умолчанию.
    #[allow(dead_code)]
    pub fn is_unreleased(&self) -> bool {
        self.is_unreleased_on(&today_ymd_utc())
    }

    pub fn is_unreleased_on(&self, today_ymd: &str) -> bool {
        let rd = self.release_date.trim();
        if is_iso_ymd(rd) {
            return &rd[..10] > today_ymd;
        }
        let y = self.year.trim();
        if y.eq_ignore_ascii_case("tba") || y.eq_ignore_ascii_case("tbd") {
            return true;
        }
        if y.len() == 4 && y.bytes().all(|c| c.is_ascii_digit()) && today_ymd.len() >= 4 {
            return y > &today_ymd[..4];
        }
        false
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CinemaSeason {
    pub season_number: u32,
    pub name: String,
    #[serde(default)]
    pub episode_count: u32,
    #[serde(default)]
    pub air_date: String,
    #[serde(default)]
    pub poster_url: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CinemaEpisode {
    pub season_number: u32,
    pub episode_number: u32,
    pub name: String,
    #[serde(default)]
    pub overview: String,
    #[serde(default)]
    pub still_url: String,
    #[serde(default)]
    pub runtime_min: u32,
    #[serde(default)]
    pub air_date: String,
}

/// Возвращает текущую UTC-дату в формате `YYYY-MM-DD` без внешних crate-зависимостей
/// (формула Howard Hinnant `civil_from_days`).
pub fn today_ymd_utc() -> String {
    let days = (now_unix_secs() / 86_400) as i64;
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + if m <= 2 { 1 } else { 0 };
    format!("{year:04}-{m:02}-{d:02}")
}

impl CinemaEpisode {
    /// Возвращает `true` для невышедших серий: статус `TBA`/`TBD`/`To Be Announced`
    /// или дата выхода (`YYYY-MM-DD`) строго позже сегодняшней UTC-даты.
    pub fn is_unreleased(&self) -> bool {
        self.is_unreleased_on(&today_ymd_utc())
    }

    pub fn is_unreleased_on(&self, today_ymd: &str) -> bool {
        let up = self.name.trim().to_ascii_uppercase();
        if up == "TBA"
            || up == "TBD"
            || up == "TO BE ANNOUNCED"
            || up == "TO BE DETERMINED"
            || up.starts_with("TBA ")
            || up.starts_with("TBA:")
            || up.starts_with("TBD ")
        {
            return true;
        }
        let ad = self.air_date.trim();
        if is_iso_ymd(ad) && &ad[..10] > today_ymd {
            return true;
        }
        false
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
pub struct CinemaCatalog {
    pub trending: Vec<CinemaItem>,
    pub popular_movies: Vec<CinemaItem>,
    pub popular_tv: Vec<CinemaItem>,
    pub new_releases: Vec<CinemaItem>,
    #[serde(default)]
    pub region: String,
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub fetched_at_unix: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CinemaDetail {
    pub item: CinemaItem,
    #[serde(default)]
    pub imdb_id: Option<String>,
    #[serde(default)]
    pub kp_id: Option<String>,
    #[serde(default)]
    pub runtime_min: u32,
    #[serde(default)]
    pub tagline: String,
    #[serde(default)]
    pub seasons: Vec<CinemaSeason>,
    #[serde(default)]
    pub initial_episodes: Vec<CinemaEpisode>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CinemaWatchProgress {
    pub key: String,
    pub tmdb_id: u64,
    pub media_type: CinemaMediaType,
    pub title: String,
    #[serde(default)]
    pub original_title: String,
    #[serde(default)]
    pub poster_url: String,
    #[serde(default)]
    pub backdrop_url: String,
    #[serde(default)]
    pub year: String,
    #[serde(default)]
    pub catalog_source: String,
    #[serde(default)]
    pub season: Option<u32>,
    #[serde(default)]
    pub episode: Option<u32>,
    #[serde(default)]
    pub position_sec: f64,
    #[serde(default)]
    pub duration_sec: f64,
    #[serde(default)]
    pub updated_at_unix: u64,
}

impl CinemaWatchProgress {
    pub fn progress_pct(&self) -> u32 {
        if self.duration_sec <= 1.0 {
            return 0;
        }
        ((self.position_sec / self.duration_sec) * 100.0).clamp(0.0, 100.0) as u32
    }

    pub fn to_cinema_item(&self) -> CinemaItem {
        CinemaItem {
            id: self.tmdb_id,
            media_type: self.media_type,
            title: self.title.clone(),
            original_title: self.original_title.clone(),
            overview: String::new(),
            poster_url: self.poster_url.clone(),
            backdrop_url: self.backdrop_url.clone(),
            year: self.year.clone(),
            release_date: String::new(),
            rating: 0.0,
            genres: Vec::new(),
            imdb_id: None,
            catalog_source: if self.catalog_source.is_empty() {
                "cinemeta".to_string()
            } else {
                self.catalog_source.clone()
            },
        }
    }
}

pub fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub(crate) fn cinema_dir() -> PathBuf {
    let dir = crate::auth::app_data_dir().join("cinema");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

fn catalog_cache_path(cache_key: &str) -> PathBuf {
    let clean: String = cache_key
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    cinema_dir().join(format!("catalog_{clean}.json"))
}

fn progress_file_path() -> PathBuf {
    cinema_dir().join("watch_progress.json")
}

fn catalog_mem_cache() -> &'static RwLock<HashMap<String, CinemaCatalog>> {
    static CACHE: OnceLock<RwLock<HashMap<String, CinemaCatalog>>> = OnceLock::new();
    CACHE.get_or_init(|| RwLock::new(HashMap::new()))
}

pub fn load_cached_catalog(cache_key: &str, max_age_secs: u64) -> Option<CinemaCatalog> {
    let now = now_unix_secs();
    if let Ok(guard) = catalog_mem_cache().read() {
        if let Some(cat) = guard.get(cache_key) {
            if now.saturating_sub(cat.fetched_at_unix) <= max_age_secs && !cat.trending.is_empty() {
                return Some(cat.clone());
            }
        }
    }
    let path = catalog_cache_path(cache_key);
    let raw = std::fs::read_to_string(&path).ok()?;
    let cat: CinemaCatalog = serde_json::from_str(&raw).ok()?;
    if now.saturating_sub(cat.fetched_at_unix) <= max_age_secs && !cat.trending.is_empty() {
        if let Ok(mut guard) = catalog_mem_cache().write() {
            guard.insert(cache_key.to_string(), cat.clone());
        }
        return Some(cat);
    }
    None
}

pub fn save_cached_catalog(cache_key: &str, catalog: &CinemaCatalog) {
    if let Ok(mut guard) = catalog_mem_cache().write() {
        guard.insert(cache_key.to_string(), catalog.clone());
    }
    let path = catalog_cache_path(cache_key);
    if let Ok(json) = serde_json::to_string_pretty(catalog) {
        let _ = std::fs::write(path, json);
    }
}

pub fn load_watch_progress() -> Vec<CinemaWatchProgress> {
    let path = progress_file_path();
    let Ok(raw) = std::fs::read_to_string(&path) else {
        return Vec::new();
    };
    let mut list: Vec<CinemaWatchProgress> = serde_json::from_str(&raw).unwrap_or_default();
    list.sort_by(|a, b| b.updated_at_unix.cmp(&a.updated_at_unix));
    list
}

pub fn save_watch_progress_entry(mut entry: CinemaWatchProgress) {
    if entry.key.trim().is_empty() || entry.position_sec < 2.0 {
        return;
    }
    entry.updated_at_unix = now_unix_secs();
    let mut list = load_watch_progress();
    list.retain(|x| x.key != entry.key);
    // Если досмотрели >95% фильма, убираем из «Продолжить просмотр» (для сериалов оставляем, чтобы помнить серию)
    let finished_movie = entry.media_type == CinemaMediaType::Movie
        && entry.duration_sec > 30.0
        && entry.position_sec / entry.duration_sec >= 0.95;
    if !finished_movie {
        list.insert(0, entry);
    }
    list.truncate(40);
    if let Ok(json) = serde_json::to_string_pretty(&list) {
        let _ = std::fs::write(progress_file_path(), json);
    }
}

pub fn get_watch_progress_for(
    media_type: CinemaMediaType,
    tmdb_id: u64,
) -> Option<CinemaWatchProgress> {
    let key = format!("{}:{tmdb_id}", media_type.as_str());
    load_watch_progress().into_iter().find(|x| x.key == key)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cinema_progress_pct_and_key() {
        let entry = CinemaWatchProgress {
            key: "tv:66732".to_string(),
            tmdb_id: 66732,
            media_type: CinemaMediaType::Tv,
            title: "Stranger Things".to_string(),
            original_title: "Stranger Things".to_string(),
            poster_url: String::new(),
            backdrop_url: String::new(),
            year: "2016".to_string(),
            catalog_source: "tmdb".to_string(),
            season: Some(1),
            episode: Some(3),
            position_sec: 1500.0,
            duration_sec: 3000.0,
            updated_at_unix: 1000,
        };
        assert_eq!(entry.progress_pct(), 50);
        assert_eq!(entry.to_cinema_item().progress_key(), "tv:66732");
    }

    #[test]
    fn detects_tba_and_future_unreleased_episodes() {
        let tba = CinemaEpisode {
            season_number: 5,
            episode_number: 1,
            name: "TBA".to_string(),
            overview: String::new(),
            still_url: String::new(),
            runtime_min: 0,
            air_date: String::new(),
        };
        assert!(tba.is_unreleased_on("2026-06-01"));

        let future = CinemaEpisode {
            season_number: 5,
            episode_number: 2,
            name: "Episode 2".to_string(),
            overview: String::new(),
            still_url: String::new(),
            runtime_min: 0,
            air_date: "2027-11-26".to_string(),
        };
        assert!(future.is_unreleased_on("2026-06-01"));

        let released = CinemaEpisode {
            season_number: 1,
            episode_number: 1,
            name: "Chapter One: The Vanishing of Will Byers".to_string(),
            overview: String::new(),
            still_url: "https://image.tmdb.org/t/p/w500/abc.jpg".to_string(),
            runtime_min: 48,
            air_date: "2016-07-15".to_string(),
        };
        assert!(!released.is_unreleased_on("2026-06-01"));

        let today = today_ymd_utc();
        assert_eq!(today.len(), 10);
        assert_eq!(&today[4..5], "-");
        assert_eq!(&today[7..8], "-");
    }

    #[test]
    fn filters_unreleased_catalog_items_by_release_date_and_year() {
        let mk = |year: &str, release_date: &str| CinemaItem {
            id: 1,
            media_type: CinemaMediaType::Movie,
            title: "Test".to_string(),
            original_title: "Test".to_string(),
            overview: String::new(),
            poster_url: String::new(),
            backdrop_url: String::new(),
            year: year.to_string(),
            release_date: release_date.to_string(),
            rating: 0.0,
            genres: Vec::new(),
            imdb_id: None,
            catalog_source: "cinemeta".to_string(),
        };
        assert!(!mk("2025", "2025-11-20").is_unreleased_on("2026-06-01"));
        assert!(!mk("2026", "2026-06-01").is_unreleased_on("2026-06-01"));
        assert!(mk("2026", "2026-06-02").is_unreleased_on("2026-06-01"));
        assert!(mk("2027", "").is_unreleased_on("2026-06-01"));
        assert!(mk("TBA", "").is_unreleased_on("2026-06-01"));
        assert!(!mk("2024", "").is_unreleased_on("2026-06-01"));
    }
}
