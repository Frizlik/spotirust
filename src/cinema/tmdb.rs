//! Каталог фильмов и сериалов для вкладки «Кино»:
//! - Работает **сразу из коробки без API-ключа** через открытый Cinemeta API (`v3-cinemeta.strem.io`:
//!   полная база популярных фильмов, сериалов, новинок, глобальный поиск, постеры, бэкдропы,
//!   рейтинги IMDB, YouTube-трейлеры, сезоны и серии) + фолбэк TVMaze.
//! - Если пользователь опционально указал свой TMDB API Key в Настройках, автоматически
//!   используется TMDB v3 API (`with_watch_providers=8`, регион `RU`/`US`, язык `ru-RU` с фолбэком `en-US`).

use crate::cinema::{
    load_cached_catalog, now_unix_secs, save_cached_catalog, CinemaCatalog, CinemaDetail,
    CinemaEpisode, CinemaItem, CinemaMediaType, CinemaSeason,
};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::time::Duration;

const TMDB_BASE: &str = "https://api.themoviedb.org/3";
const TMDB_IMG_POSTER: &str = "https://image.tmdb.org/t/p/w500";
const TMDB_IMG_BACKDROP: &str = "https://image.tmdb.org/t/p/w1280";
const CINEMETA_BASE: &str = "https://v3-cinemeta.strem.io";
const CATALOG_CACHE_TTL_SECS: u64 = 6 * 3600;

fn http() -> &'static reqwest::Client {
    crate::http_client::fast_search_client()
}

fn translate_genre_ru(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "action" => "Боевик",
        "adventure" => "Приключения",
        "animation" => "Мультфильм",
        "comedy" => "Комедия",
        "crime" => "Криминал",
        "documentary" => "Документальный",
        "drama" => "Драма",
        "family" => "Семейный",
        "fantasy" => "Фэнтези",
        "history" => "История",
        "horror" => "Ужасы",
        "music" | "musical" => "Музыка",
        "mystery" => "Детектив",
        "romance" => "Мелодрама",
        "sci-fi" | "science fiction" => "Фантастика",
        "thriller" => "Триллер",
        "war" => "Военный",
        "western" => "Вестерн",
        "biography" => "Биография",
        "sport" => "Спорт",
        other => return other.to_string(),
    }
    .to_string()
}

fn tmdb_genre_name_ru(id: u64) -> Option<&'static str> {
    match id {
        28 => Some("Боевик"),
        12 => Some("Приключения"),
        16 => Some("Мультфильм"),
        35 => Some("Комедия"),
        80 => Some("Криминал"),
        99 => Some("Документальный"),
        18 => Some("Драма"),
        10751 => Some("Семейный"),
        14 => Some("Фэнтези"),
        36 => Some("История"),
        27 => Some("Ужасы"),
        10402 => Some("Музыка"),
        9648 => Some("Детектив"),
        10749 => Some("Мелодрама"),
        878 => Some("Фантастика"),
        53 => Some("Триллер"),
        10752 => Some("Военный"),
        37 => Some("Вестерн"),
        10759 => Some("Экшн и приключения"),
        10765 => Some("Фантастика и фэнтези"),
        10768 => Some("Война и политика"),
        _ => None,
    }
}

/// Нормализует URL изображения для iOS/Desktop: отбрасывает пустые и мусорные значения (`null`, `none`, `N/A`),
/// переводит `http://` -> `https://` (требование iOS ATS), возвращая `""` при невалидном URL,
/// чтобы `<img>` никогда не рендерился с битой ссылкой (иконка `?` на iOS).
pub(crate) fn sanitize_image_url(raw: &str) -> String {
    let s = raw.trim();
    if s.is_empty()
        || s.eq_ignore_ascii_case("null")
        || s.eq_ignore_ascii_case("none")
        || s.eq_ignore_ascii_case("undefined")
        || s.eq_ignore_ascii_case("n/a")
    {
        return String::new();
    }
    if let Some(rest) = s.strip_prefix("http://") {
        return format!("https://{rest}");
    }
    if s.starts_with("https://") {
        return s.to_string();
    }
    String::new()
}

fn tmdb_image(prefix: &str, path: Option<&str>) -> String {
    match path.map(str::trim).filter(|s| {
        !s.is_empty()
            && !s.eq_ignore_ascii_case("null")
            && !s.eq_ignore_ascii_case("none")
    }) {
        Some(p) if p.starts_with("http://") || p.starts_with("https://") => sanitize_image_url(p),
        Some(p) => sanitize_image_url(&format!("{prefix}{p}")),
        None => String::new(),
    }
}

fn numeric_id_from_imdb(imdb_id: &str) -> u64 {
    imdb_id
        .trim_start_matches("tt")
        .parse::<u64>()
        .unwrap_or_else(|_| {
            imdb_id
                .bytes()
                .fold(1469598103934665603u64, |acc, b| acc.wrapping_mul(1099511628211) ^ (b as u64))
        })
}

fn parse_runtime_min(raw: Option<&str>) -> u32 {
    let Some(s) = raw else {
        return 0;
    };
    let digits: String = s.chars().take_while(|c| !c.is_alphabetic()).filter(|c| c.is_ascii_digit()).collect();
    digits.parse::<u32>().unwrap_or(0)
}

/// Парсит элемент из открытого Cinemeta API (`v3-cinemeta.strem.io`).
pub(crate) fn parse_cinemeta_item(val: &Value, default_type: CinemaMediaType) -> Option<CinemaItem> {
    let imdb_raw = val
        .get("imdb_id")
        .or_else(|| val.get("id"))
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())?;
    let title = val
        .get("name")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())?
        .to_string();
    let media_type = match val.get("type").and_then(|v| v.as_str()) {
        Some("movie") => CinemaMediaType::Movie,
        Some("series") => CinemaMediaType::Tv,
        _ => default_type,
    };
    let id = val
        .get("moviedb_id")
        .and_then(|v| v.as_u64())
        .filter(|&n| n > 0)
        .unwrap_or_else(|| numeric_id_from_imdb(imdb_raw));
    let overview = val
        .get("description")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .trim()
        .to_string();
    let year = val
        .get("year")
        .and_then(|v| v.as_str().map(ToString::to_string).or_else(|| v.as_u64().map(|n| n.to_string())))
        .or_else(|| {
            val.get("releaseInfo")
                .and_then(|v| v.as_str())
                .map(|s| s.chars().take(4).collect())
        })
        .or_else(|| {
            val.get("released")
                .and_then(|v| v.as_str())
                .map(|s| s.chars().take(4).collect())
        })
        .unwrap_or_default()
        .chars()
        .take(4)
        .collect();
    let rating = val
        .get("imdbRating")
        .and_then(|v| {
            v.as_f64()
                .or_else(|| v.as_str().and_then(|s| s.trim().parse::<f64>().ok()))
        })
        .unwrap_or(0.0);
    let poster_url = val
        .get("poster")
        .and_then(|v| v.as_str())
        .map(|s| sanitize_image_url(&s.replace("/poster/small/", "/poster/medium/")))
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| format!("https://images.metahub.space/poster/medium/{imdb_raw}/img"));
    let backdrop_url = val
        .get("background")
        .and_then(|v| v.as_str())
        .map(sanitize_image_url)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| format!("https://images.metahub.space/background/medium/{imdb_raw}/img"));

    let genres = val
        .get("genres")
        .or_else(|| val.get("genre"))
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|g| g.as_str())
                .map(translate_genre_ru)
                .collect()
        })
        .unwrap_or_default();

    let trailer_youtube_key = val
        .get("trailers")
        .and_then(|v| v.as_array())
        .and_then(|arr| {
            arr.iter()
                .find_map(|t| t.get("source").and_then(|s| s.as_str()).filter(|s| s.len() == 11))
        })
        .or_else(|| {
            val.get("trailerStreams")
                .and_then(|v| v.as_array())
                .and_then(|arr| {
                    arr.iter()
                        .find_map(|t| t.get("ytId").and_then(|s| s.as_str()).filter(|s| s.len() == 11))
                })
        })
        .map(ToString::to_string);

    Some(CinemaItem {
        id,
        media_type,
        title: title.clone(),
        original_title: title,
        overview,
        poster_url,
        backdrop_url,
        year,
        rating,
        genres,
        imdb_id: Some(imdb_raw.to_string()),
        catalog_source: "cinemeta".to_string(),
        trailer_youtube_key,
    })
}

async fn cinemeta_get_json(path: &str) -> Option<Value> {
    let url = format!("{CINEMETA_BASE}{path}");
    let resp = tokio::time::timeout(Duration::from_secs(7), http().get(&url).send())
        .await
        .ok()?
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    resp.json::<Value>().await.ok()
}

fn parse_cinemeta_list(val: Option<Value>, default_type: CinemaMediaType, limit: usize) -> Vec<CinemaItem> {
    val.and_then(|v| v.get("metas").and_then(|m| m.as_array()).cloned())
        .map(|arr| {
            arr.iter()
                .filter_map(|m| parse_cinemeta_item(m, default_type))
                .take(limit)
                .collect()
        })
        .unwrap_or_default()
}

async fn tmdb_get_json(api_key: &str, path_and_query: &str) -> Result<Value, String> {
    let key = api_key.trim();
    if key.is_empty() {
        return Err("TMDB API ключ не задан".to_string());
    }
    let is_bearer = key.len() > 45 || key.contains('.');
    let url = if is_bearer {
        format!("{TMDB_BASE}{path_and_query}")
    } else {
        let sep = if path_and_query.contains('?') { '&' } else { '?' };
        format!("{TMDB_BASE}{path_and_query}{sep}api_key={}", urlencoding::encode(key))
    };
    let mut req = http().get(&url);
    if is_bearer {
        req = req.header("Authorization", format!("Bearer {key}"));
    }
    let resp = tokio::time::timeout(Duration::from_secs(8), req.send())
        .await
        .map_err(|_| "Таймаут запроса к TMDB API".to_string())?
        .map_err(|e| format!("Ошибка сети TMDB API: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("TMDB API вернул HTTP {}", resp.status().as_u16()));
    }
    resp.json::<Value>()
        .await
        .map_err(|e| format!("Ошибка разбора ответа TMDB: {e}"))
}

pub(crate) fn parse_tmdb_item(val: &Value, default_type: Option<CinemaMediaType>) -> Option<CinemaItem> {
    let id = val.get("id")?.as_u64()?;
    let media_type = match val.get("media_type").and_then(|v| v.as_str()) {
        Some("movie") => CinemaMediaType::Movie,
        Some("tv") => CinemaMediaType::Tv,
        Some(_) => return None,
        None => default_type.unwrap_or_else(|| {
            if val.get("first_air_date").is_some() || val.get("name").is_some() {
                CinemaMediaType::Tv
            } else {
                CinemaMediaType::Movie
            }
        }),
    };
    let title = val
        .get("title")
        .or_else(|| val.get("name"))
        .or_else(|| val.get("original_title"))
        .or_else(|| val.get("original_name"))
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .trim()
        .to_string();
    if title.is_empty() {
        return None;
    }
    let original_title = val
        .get("original_title")
        .or_else(|| val.get("original_name"))
        .and_then(|v| v.as_str())
        .unwrap_or(&title)
        .trim()
        .to_string();
    let overview = val
        .get("overview")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .trim()
        .to_string();
    let date_raw = val
        .get("release_date")
        .or_else(|| val.get("first_air_date"))
        .and_then(|v| v.as_str())
        .unwrap_or_default();
    let year = date_raw.chars().take(4).collect::<String>();
    let rating = val
        .get("vote_average")
        .and_then(|v| v.as_f64())
        .unwrap_or(0.0);
    let poster_url = tmdb_image(TMDB_IMG_POSTER, val.get("poster_path").and_then(|v| v.as_str()));
    let backdrop_url = tmdb_image(
        TMDB_IMG_BACKDROP,
        val.get("backdrop_path").and_then(|v| v.as_str()),
    );
    let mut genres: Vec<String> = Vec::new();
    if let Some(arr) = val.get("genres").and_then(|v| v.as_array()) {
        for g in arr {
            if let Some(name) = g.get("name").and_then(|v| v.as_str()) {
                genres.push(name.to_string());
            }
        }
    } else if let Some(arr) = val.get("genre_ids").and_then(|v| v.as_array()) {
        for g in arr {
            if let Some(gid) = g.as_u64() {
                if let Some(name) = tmdb_genre_name_ru(gid) {
                    genres.push(name.to_string());
                }
            }
        }
    }
    Some(CinemaItem {
        id,
        media_type,
        title,
        original_title,
        overview,
        poster_url,
        backdrop_url,
        year,
        rating,
        genres,
        imdb_id: None,
        catalog_source: "tmdb".to_string(),
        trailer_youtube_key: None,
    })
}

fn parse_tmdb_list(val: &Value, default_type: Option<CinemaMediaType>) -> Vec<CinemaItem> {
    val.get("results")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|item| parse_tmdb_item(item, default_type))
                .take(24)
                .collect()
        })
        .unwrap_or_default()
}

fn merge_en_fallback(ru_items: Vec<CinemaItem>, en_items: Vec<CinemaItem>) -> Vec<CinemaItem> {
    if ru_items.is_empty() {
        return en_items;
    }
    let en_map: HashMap<(CinemaMediaType, u64), CinemaItem> = en_items
        .into_iter()
        .map(|i| ((i.media_type, i.id), i))
        .collect();
    ru_items
        .into_iter()
        .map(|mut item| {
            if let Some(en) = en_map.get(&(item.media_type, item.id)) {
                if item.overview.is_empty() {
                    item.overview = en.overview.clone();
                }
                if item.poster_url.is_empty() {
                    item.poster_url = en.poster_url.clone();
                }
                if item.backdrop_url.is_empty() {
                    item.backdrop_url = en.backdrop_url.clone();
                }
            }
            item
        })
        .collect()
}

async fn fetch_tmdb_list_with_en_fallback(
    api_key: &str,
    endpoint_no_lang: &str,
    default_type: Option<CinemaMediaType>,
) -> Vec<CinemaItem> {
    let sep = if endpoint_no_lang.contains('?') { '&' } else { '?' };
    let ru_ep = format!("{endpoint_no_lang}{sep}language=ru-RU");
    let en_ep = format!("{endpoint_no_lang}{sep}language=en-US");
    let (ru_res, en_res) = tokio::join!(
        tmdb_get_json(api_key, &ru_ep),
        tmdb_get_json(api_key, &en_ep)
    );
    let ru_list = ru_res
        .ok()
        .map(|v| parse_tmdb_list(&v, default_type))
        .unwrap_or_default();
    let en_list = en_res
        .ok()
        .map(|v| parse_tmdb_list(&v, default_type))
        .unwrap_or_default();
    merge_en_fallback(ru_list, en_list)
}

/// Загружает полный каталог фильмов и сериалов (популярное, новинки, тренды) с кэшем на диске:
/// - При заданном TMDB API Key — TMDB v3 Netflix (`with_watch_providers=8`, `ru-RU` + `en-US`).
/// - Без ключа — сразу из коробки через открытый Cinemeta API (`v3-cinemeta.strem.io`) + фолбэк TVMaze.
pub async fn fetch_netflix_catalog(
    api_key: &str,
    region: &str,
    force_refresh: bool,
) -> Result<CinemaCatalog, String> {
    let norm_region = if region.eq_ignore_ascii_case("US") {
        "US"
    } else {
        "RU"
    };
    let has_key = !api_key.trim().is_empty();
    let cache_key = format!(
        "{}_{}",
        if has_key { "tmdb" } else { "cinemeta_v2" },
        norm_region.to_lowercase()
    );
    if !force_refresh {
        if let Some(cached) = load_cached_catalog(&cache_key, CATALOG_CACHE_TTL_SECS) {
            return Ok(cached);
        }
    }

    if has_key {
        let watch_reg = norm_region;
        let movies_ep = format!(
            "/discover/movie?with_watch_providers=8&watch_region={watch_reg}&sort_by=popularity.desc&include_adult=false"
        );
        let tv_ep = format!(
            "/discover/tv?with_watch_providers=8&watch_region={watch_reg}&sort_by=popularity.desc&include_adult=false"
        );
        let new_ep = format!(
            "/discover/movie?with_watch_providers=8&watch_region={watch_reg}&sort_by=primary_release_date.desc&vote_count.gte=20&include_adult=false"
        );
        let trend_tv_ep =
            "/discover/tv?with_watch_providers=8&watch_region=US&sort_by=vote_count.desc&include_adult=false";

        let (mut popular_movies, mut popular_tv, mut new_releases, trend_tv) = tokio::join!(
            fetch_tmdb_list_with_en_fallback(api_key, &movies_ep, Some(CinemaMediaType::Movie)),
            fetch_tmdb_list_with_en_fallback(api_key, &tv_ep, Some(CinemaMediaType::Tv)),
            fetch_tmdb_list_with_en_fallback(api_key, &new_ep, Some(CinemaMediaType::Movie)),
            fetch_tmdb_list_with_en_fallback(api_key, trend_tv_ep, Some(CinemaMediaType::Tv)),
        );

        if popular_movies.is_empty() && watch_reg != "US" {
            popular_movies = fetch_tmdb_list_with_en_fallback(
                api_key,
                "/discover/movie?with_watch_providers=8&watch_region=US&sort_by=popularity.desc&include_adult=false",
                Some(CinemaMediaType::Movie),
            )
            .await;
        }
        if popular_tv.is_empty() && watch_reg != "US" {
            popular_tv = fetch_tmdb_list_with_en_fallback(
                api_key,
                "/discover/tv?with_watch_providers=8&watch_region=US&sort_by=popularity.desc&include_adult=false",
                Some(CinemaMediaType::Tv),
            )
            .await;
        }
        if new_releases.is_empty() {
            new_releases = fetch_tmdb_list_with_en_fallback(
                api_key,
                "/discover/movie?with_watch_providers=8&watch_region=US&sort_by=primary_release_date.desc&vote_count.gte=20&include_adult=false",
                Some(CinemaMediaType::Movie),
            )
            .await;
        }

        let mut trending = Vec::new();
        let mut seen = HashSet::new();
        for i in 0..14 {
            if let Some(m) = popular_movies.get(i) {
                if seen.insert((m.media_type, m.id)) {
                    trending.push(m.clone());
                }
            }
            if let Some(t) = popular_tv.get(i).or_else(|| trend_tv.get(i)) {
                if seen.insert((t.media_type, t.id)) {
                    trending.push(t.clone());
                }
            }
        }
        if !trending.is_empty() {
            let cat = CinemaCatalog {
                trending,
                popular_movies,
                popular_tv,
                new_releases,
                region: norm_region.to_string(),
                source: "TMDB • Netflix".to_string(),
                fetched_at_unix: now_unix_secs(),
            };
            save_cached_catalog(&cache_key, &cat);
            return Ok(cat);
        }
    }

    // Полный каталог без ключа через Cinemeta (`v3-cinemeta.strem.io`)
    let cat = fetch_cinemeta_catalog(norm_region).await?;
    save_cached_catalog(&cache_key, &cat);
    Ok(cat)
}

async fn fetch_cinemeta_catalog(region: &str) -> Result<CinemaCatalog, String> {
    let (top_mv_j, top_tv_j, year_mv_j, rated_mv_j) = tokio::join!(
        cinemeta_get_json("/catalog/movie/top.json"),
        cinemeta_get_json("/catalog/series/top.json"),
        cinemeta_get_json("/catalog/movie/year.json"),
        cinemeta_get_json("/catalog/movie/imdbRating.json"),
    );

    let popular_movies = parse_cinemeta_list(top_mv_j, CinemaMediaType::Movie, 30);
    let popular_tv = parse_cinemeta_list(top_tv_j, CinemaMediaType::Tv, 30);
    let mut new_releases = parse_cinemeta_list(year_mv_j, CinemaMediaType::Movie, 24);
    if new_releases.is_empty() {
        new_releases = parse_cinemeta_list(rated_mv_j, CinemaMediaType::Movie, 24);
    }

    let mut trending = Vec::new();
    let mut seen = HashSet::new();
    for i in 0..15 {
        if let Some(m) = popular_movies.get(i) {
            if seen.insert((m.media_type, m.id)) {
                trending.push(m.clone());
            }
        }
        if let Some(t) = popular_tv.get(i) {
            if seen.insert((t.media_type, t.id)) {
                trending.push(t.clone());
            }
        }
    }

    if !trending.is_empty() || !popular_movies.is_empty() || !popular_tv.is_empty() {
        return Ok(CinemaCatalog {
            trending,
            popular_movies,
            popular_tv,
            new_releases,
            region: region.to_string(),
            source: "Cinemeta • Фильмы и сериалы".to_string(),
            fetched_at_unix: now_unix_secs(),
        });
    }

    // Последний фолбэк: TVMaze
    fetch_tvmaze_fallback_catalog(region).await
}

fn strip_html_tags(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut in_tag = false;
    for ch in raw.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out.replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&nbsp;", " ")
        .trim()
        .to_string()
}

fn parse_tvmaze_show(v: &Value) -> Option<CinemaItem> {
    let id = v.get("id")?.as_u64()?;
    let title = v.get("name")?.as_str()?.trim().to_string();
    if title.is_empty() {
        return None;
    }
    let poster_url = sanitize_image_url(
        v.pointer("/image/medium")
            .or_else(|| v.pointer("/image/original"))
            .and_then(|s| s.as_str())
            .unwrap_or_default(),
    );
    let backdrop_url = sanitize_image_url(
        v.pointer("/image/original")
            .or_else(|| v.pointer("/image/medium"))
            .and_then(|s| s.as_str())
            .unwrap_or_default(),
    );
    let overview = strip_html_tags(v.get("summary").and_then(|s| s.as_str()).unwrap_or_default());
    let year = v
        .get("premiered")
        .and_then(|s| s.as_str())
        .unwrap_or_default()
        .chars()
        .take(4)
        .collect::<String>();
    let rating = v
        .pointer("/rating/average")
        .and_then(|n| n.as_f64())
        .unwrap_or(0.0);
    let genres = v
        .get("genres")
        .and_then(|a| a.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|g| g.as_str())
                .map(translate_genre_ru)
                .collect()
        })
        .unwrap_or_default();
    let imdb_id = v
        .pointer("/externals/imdb")
        .and_then(|s| s.as_str())
        .filter(|s| !s.trim().is_empty())
        .map(ToString::to_string);

    Some(CinemaItem {
        id,
        media_type: CinemaMediaType::Tv,
        title: title.clone(),
        original_title: title,
        overview,
        poster_url,
        backdrop_url,
        year,
        rating,
        genres,
        imdb_id,
        catalog_source: "tvmaze".to_string(),
        trailer_youtube_key: None,
    })
}

async fn fetch_tvmaze_fallback_catalog(region: &str) -> Result<CinemaCatalog, String> {
    let mut shows = Vec::new();
    if let Ok(Ok(resp)) = tokio::time::timeout(
        Duration::from_secs(7),
        http().get("https://api.tvmaze.com/shows?page=0").send(),
    )
    .await
    {
        if let Ok(Value::Array(arr)) = resp.json::<Value>().await {
            for s in arr {
                if let Some(item) = parse_tvmaze_show(&s) {
                    if !item.poster_url.is_empty() {
                        shows.push(item);
                    }
                }
                if shows.len() >= 24 {
                    break;
                }
            }
        }
    }
    if shows.is_empty() {
        return Err("Не удалось загрузить каталог «Кино». Проверь подключение к интернету.".to_string());
    }
    Ok(CinemaCatalog {
        trending: shows.clone(),
        popular_movies: Vec::new(),
        popular_tv: shows,
        new_releases: Vec::new(),
        region: region.to_string(),
        source: "Каталог «Кино»".to_string(),
        fetched_at_unix: now_unix_secs(),
    })
}

/// Глобальный поиск по всем фильмам и сериалам (работает без ключа через Cinemeta + TVMaze; с ключом — через TMDB).
pub async fn search_catalog(
    api_key: &str,
    query: &str,
    _region: &str,
) -> Result<Vec<CinemaItem>, String> {
    let q = query.trim();
    if q.is_empty() {
        return Ok(Vec::new());
    }
    if !api_key.trim().is_empty() {
        let ep = format!("/search/multi?query={}&include_adult=false", urlencoding::encode(q));
        let found = fetch_tmdb_list_with_en_fallback(api_key, &ep, None).await;
        if !found.is_empty() {
            return Ok(found);
        }
    }

    let enc = urlencoding::encode(q);
    let mv_path = format!("/catalog/movie/top/search={enc}.json");
    let tv_path = format!("/catalog/series/top/search={enc}.json");
    let tvmaze_url = format!("https://api.tvmaze.com/search/shows?q={enc}");

    let (mv_j, tv_j, tvm_res) = tokio::join!(
        cinemeta_get_json(&mv_path),
        cinemeta_get_json(&tv_path),
        tokio::time::timeout(Duration::from_secs(6), http().get(&tvmaze_url).send()),
    );

    let mv_items = parse_cinemeta_list(mv_j, CinemaMediaType::Movie, 20);
    let tv_items = parse_cinemeta_list(tv_j, CinemaMediaType::Tv, 20);

    let mut out = Vec::new();
    let mut seen_imdb: HashSet<String> = HashSet::new();

    for i in 0..20 {
        if let Some(m) = mv_items.get(i) {
            let key = m.imdb_id.clone().unwrap_or_else(|| format!("m:{}", m.id));
            if seen_imdb.insert(key) {
                out.push(m.clone());
            }
        }
        if let Some(t) = tv_items.get(i) {
            let key = t.imdb_id.clone().unwrap_or_else(|| format!("t:{}", t.id));
            if seen_imdb.insert(key) {
                out.push(t.clone());
            }
        }
    }

    if out.len() < 6 {
        if let Ok(Ok(resp)) = tvm_res {
            if let Ok(Value::Array(arr)) = resp.json::<Value>().await {
                for row in arr.iter().take(10) {
                    if let Some(show) = row.get("show").and_then(parse_tvmaze_show) {
                        let key = show.imdb_id.clone().unwrap_or_else(|| format!("tv:{}", show.id));
                        if seen_imdb.insert(key) {
                            out.push(show);
                        }
                    }
                }
            }
        }
    }

    Ok(out)
}

fn pick_trailer_youtube_key(videos_obj: Option<&Value>) -> Option<String> {
    let arr = videos_obj?.get("results")?.as_array()?;
    let mut fallback_key: Option<String> = None;
    for v in arr {
        let site = v.get("site").and_then(|s| s.as_str()).unwrap_or_default();
        if !site.eq_ignore_ascii_case("YouTube") {
            continue;
        }
        let Some(key) = v.get("key").and_then(|s| s.as_str()).filter(|s| !s.is_empty()) else {
            continue;
        };
        let kind = v.get("type").and_then(|s| s.as_str()).unwrap_or_default();
        if kind.eq_ignore_ascii_case("Trailer") {
            return Some(key.to_string());
        }
        if fallback_key.is_none() {
            fallback_key = Some(key.to_string());
        }
    }
    fallback_key
}

fn parse_cinemeta_seasons_and_episodes(meta: &Value) -> (Vec<CinemaSeason>, Vec<CinemaEpisode>) {
    let Some(videos) = meta.get("videos").and_then(|v| v.as_array()) else {
        return (Vec::new(), Vec::new());
    };
    let mut by_season: BTreeMap<u32, Vec<CinemaEpisode>> = BTreeMap::new();
    for v in videos {
        let season = v.get("season").and_then(|n| n.as_u64()).unwrap_or(0) as u32;
        if season == 0 {
            continue;
        }
        let ep_num = v
            .get("episode")
            .or_else(|| v.get("number"))
            .and_then(|n| n.as_u64())
            .unwrap_or(0) as u32;
        if ep_num == 0 {
            continue;
        }
        let name = v
            .get("name")
            .or_else(|| v.get("title"))
            .and_then(|s| s.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string)
            .unwrap_or_else(|| format!("Серия {ep_num}"));
        let overview = v
            .get("overview")
            .or_else(|| v.get("description"))
            .and_then(|s| s.as_str())
            .unwrap_or_default()
            .trim()
            .to_string();
        let still_url = sanitize_image_url(
            v.get("thumbnail")
                .and_then(|s| s.as_str())
                .unwrap_or_default(),
        );
        let air_date = v
            .get("released")
            .or_else(|| v.get("firstAired"))
            .and_then(|s| s.as_str())
            .unwrap_or_default()
            .chars()
            .take(10)
            .collect();
        by_season.entry(season).or_default().push(CinemaEpisode {
            season_number: season,
            episode_number: ep_num,
            name,
            overview,
            still_url,
            runtime_min: 0,
            air_date,
        });
    }

    let mut seasons = Vec::new();
    let mut initial_episodes = Vec::new();
    for (s_num, mut eps) in by_season {
        eps.sort_by_key(|e| e.episode_number);
        let air = eps.first().map(|e| e.air_date.clone()).unwrap_or_default();
        seasons.push(CinemaSeason {
            season_number: s_num,
            name: format!("Сезон {s_num}"),
            episode_count: eps.len() as u32,
            air_date: air,
            poster_url: String::new(),
        });
        if initial_episodes.is_empty() {
            initial_episodes = eps;
        }
    }
    (seasons, initial_episodes)
}

pub async fn fetch_detail(api_key: &str, item: &CinemaItem) -> Result<CinemaDetail, String> {
    if item.catalog_source == "tmdb" && !api_key.trim().is_empty() {
        let kind = item.media_type.as_str();
        let ru_ep = format!(
            "/{kind}/{}?language=ru-RU&append_to_response=external_ids,videos",
            item.id
        );
        let en_ep = format!(
            "/{kind}/{}?language=en-US&append_to_response=external_ids,videos",
            item.id
        );
        let (ru_res, en_res) = tokio::join!(
            tmdb_get_json(api_key, &ru_ep),
            tmdb_get_json(api_key, &en_ep)
        );
        let primary = ru_res.or(en_res.clone())?;
        let en_val = en_res.ok();

        let mut merged_item = parse_tmdb_item(&primary, Some(item.media_type))
            .unwrap_or_else(|| item.clone());
        if merged_item.overview.is_empty() {
            if let Some(ref ev) = en_val {
                merged_item.overview = ev
                    .get("overview")
                    .and_then(|v| v.as_str())
                    .unwrap_or_default()
                    .trim()
                    .to_string();
            }
        }
        let imdb_id = primary
            .pointer("/external_ids/imdb_id")
            .or_else(|| primary.get("imdb_id"))
            .and_then(|v| v.as_str())
            .filter(|s| !s.trim().is_empty())
            .map(ToString::to_string);
        merged_item.imdb_id = imdb_id.clone();

        let runtime_min = primary
            .get("runtime")
            .and_then(|v| v.as_u64())
            .or_else(|| {
                primary
                    .get("episode_run_time")
                    .and_then(|v| v.as_array())
                    .and_then(|a| a.first())
                    .and_then(|v| v.as_u64())
            })
            .unwrap_or(0) as u32;
        let tagline = primary
            .get("tagline")
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .trim()
            .to_string();
        let ru_trailer_youtube_key = pick_trailer_youtube_key(primary.get("videos"));
        let en_trailer_youtube_key =
            en_val.as_ref().and_then(|e| pick_trailer_youtube_key(e.get("videos")));
        let trailer_youtube_key = ru_trailer_youtube_key
            .clone()
            .or_else(|| en_trailer_youtube_key.clone());

        let mut seasons = Vec::new();
        if let Some(arr) = primary.get("seasons").and_then(|v| v.as_array()) {
            for s in arr {
                let snum = s.get("season_number").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
                if snum == 0 {
                    continue;
                }
                let name = s
                    .get("name")
                    .and_then(|v| v.as_str())
                    .map(ToString::to_string)
                    .unwrap_or_else(|| format!("Сезон {snum}"));
                let ep_cnt = s.get("episode_count").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
                let air_date = s
                    .get("air_date")
                    .and_then(|v| v.as_str())
                    .unwrap_or_default()
                    .to_string();
                let poster_url = tmdb_image(
                    TMDB_IMG_POSTER,
                    s.get("poster_path").and_then(|v| v.as_str()),
                );
                seasons.push(CinemaSeason {
                    season_number: snum,
                    name,
                    episode_count: ep_cnt,
                    air_date,
                    poster_url,
                });
            }
        }

        let initial_episodes = if let Some(first_s) = seasons.first() {
            fetch_season_episodes(
                api_key,
                item.id,
                imdb_id.as_deref(),
                first_s.season_number,
                &item.catalog_source,
            )
            .await
            .unwrap_or_default()
        } else {
            Vec::new()
        };

        return Ok(CinemaDetail {
            item: merged_item,
            imdb_id,
            kp_id: None,
            runtime_min,
            tagline,
            seasons,
            initial_episodes,
            trailer_youtube_key,
            ru_trailer_youtube_key,
            en_trailer_youtube_key,
        });
    }

    // Полные метаданные Cinemeta (фильмы + все сезоны и серии сериалов без ключа!)
    if let Some(ref imdb) = item.imdb_id.clone().filter(|s| s.starts_with("tt")) {
        let kind_cm = match item.media_type {
            CinemaMediaType::Movie => "movie",
            CinemaMediaType::Tv => "series",
        };
        let path = format!("/meta/{kind_cm}/{imdb}.json");
        if let Some(val) = cinemeta_get_json(&path).await {
            if let Some(meta) = val.get("meta") {
                let mut merged = parse_cinemeta_item(meta, item.media_type)
                    .unwrap_or_else(|| item.clone());
                if merged.poster_url.is_empty() {
                    merged.poster_url = item.poster_url.clone();
                }
                if merged.backdrop_url.is_empty() {
                    merged.backdrop_url = item.backdrop_url.clone();
                }
                let runtime_min = parse_runtime_min(meta.get("runtime").and_then(|v| v.as_str()));
                let (seasons, initial_episodes) = parse_cinemeta_seasons_and_episodes(meta);
                let en_key = merged
                    .trailer_youtube_key
                    .clone()
                    .or_else(|| item.trailer_youtube_key.clone());
                return Ok(CinemaDetail {
                    item: merged,
                    imdb_id: Some(imdb.clone()),
                    kp_id: None,
                    runtime_min,
                    tagline: String::new(),
                    seasons,
                    initial_episodes,
                    trailer_youtube_key: en_key.clone(),
                    ru_trailer_youtube_key: None,
                    en_trailer_youtube_key: en_key,
                });
            }
        }
    }

    // Фолбэк TVMaze (если карточка пришла из TVMaze без imdb_id)
    if item.catalog_source == "tvmaze" && item.media_type == CinemaMediaType::Tv {
        let url = format!(
            "https://api.tvmaze.com/shows/{}?embed[]=seasons&embed[]=episodes",
            item.id
        );
        if let Ok(Ok(resp)) = tokio::time::timeout(Duration::from_secs(7), http().get(&url).send()).await {
            if let Ok(val) = resp.json::<Value>().await {
                let mut merged = parse_tvmaze_show(&val).unwrap_or_else(|| item.clone());
                let imdb_id = merged.imdb_id.clone();
                let runtime_min = val
                    .get("averageRuntime")
                    .or_else(|| val.get("runtime"))
                    .and_then(|v| v.as_u64())
                    .unwrap_or(45) as u32;
                let seasons: Vec<CinemaSeason> = val
                    .pointer("/_embedded/seasons")
                    .and_then(|v| v.as_array())
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|s| {
                                let num = s.get("number")?.as_u64()? as u32;
                                let name = s
                                    .get("name")
                                    .and_then(|v| v.as_str())
                                    .filter(|st| !st.trim().is_empty())
                                    .map(ToString::to_string)
                                    .unwrap_or_else(|| format!("Сезон {num}"));
                                let ep_cnt = s.get("episodeOrder").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
                                let air_date = s.get("premiereDate").and_then(|v| v.as_str()).unwrap_or_default().to_string();
                                let poster_url = sanitize_image_url(
                                    s.pointer("/image/medium")
                                        .and_then(|v| v.as_str())
                                        .unwrap_or_default(),
                                );
                                Some(CinemaSeason {
                                    season_number: num,
                                    name,
                                    episode_count: ep_cnt,
                                    air_date,
                                    poster_url,
                                })
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                let first_season = seasons.first().map(|s| s.season_number).unwrap_or(1);
                let initial_episodes: Vec<CinemaEpisode> = val
                    .pointer("/_embedded/episodes")
                    .and_then(|v| v.as_array())
                    .map(|arr| {
                        arr.iter()
                            .filter_map(parse_tvmaze_episode)
                            .filter(|ep| ep.season_number == first_season)
                            .collect()
                    })
                    .unwrap_or_default();
                if merged.poster_url.is_empty() {
                    merged.poster_url = item.poster_url.clone();
                }
                return Ok(CinemaDetail {
                    item: merged,
                    imdb_id,
                    kp_id: None,
                    runtime_min,
                    tagline: String::new(),
                    seasons,
                    initial_episodes,
                    trailer_youtube_key: None,
                    ru_trailer_youtube_key: None,
                    en_trailer_youtube_key: None,
                });
            }
        }
    }

    Ok(CinemaDetail {
        item: item.clone(),
        imdb_id: item.imdb_id.clone(),
        kp_id: None,
        runtime_min: 0,
        tagline: String::new(),
        seasons: Vec::new(),
        initial_episodes: Vec::new(),
        trailer_youtube_key: item.trailer_youtube_key.clone(),
        ru_trailer_youtube_key: None,
        en_trailer_youtube_key: item.trailer_youtube_key.clone(),
    })
}

fn parse_tvmaze_episode(ep: &Value) -> Option<CinemaEpisode> {
    let season_number = ep.get("season")?.as_u64()? as u32;
    let episode_number = ep.get("number")?.as_u64()? as u32;
    let name = ep
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or("Серия")
        .trim()
        .to_string();
    let overview = strip_html_tags(ep.get("summary").and_then(|v| v.as_str()).unwrap_or_default());
    let still_url = sanitize_image_url(
        ep.pointer("/image/medium")
            .or_else(|| ep.pointer("/image/original"))
            .and_then(|v| v.as_str())
            .unwrap_or_default(),
    );
    let runtime_min = ep.get("runtime").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
    let air_date = ep
        .get("airdate")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_string();
    Some(CinemaEpisode {
        season_number,
        episode_number,
        name,
        overview,
        still_url,
        runtime_min,
        air_date,
    })
}

pub async fn fetch_season_episodes(
    api_key: &str,
    tmdb_id: u64,
    imdb_id: Option<&str>,
    season_number: u32,
    catalog_source: &str,
) -> Result<Vec<CinemaEpisode>, String> {
    if catalog_source == "tmdb" && !api_key.trim().is_empty() {
        let ru_ep = format!("/tv/{tmdb_id}/season/{season_number}?language=ru-RU");
        let en_ep = format!("/tv/{tmdb_id}/season/{season_number}?language=en-US");
        let (ru_res, en_res) = tokio::join!(
            tmdb_get_json(api_key, &ru_ep),
            tmdb_get_json(api_key, &en_ep)
        );
        let primary = ru_res.or(en_res.clone())?;
        let en_map: HashMap<u32, String> = en_res
            .ok()
            .and_then(|v| v.get("episodes").and_then(|a| a.as_array()).cloned())
            .unwrap_or_default()
            .into_iter()
            .filter_map(|e| {
                let n = e.get("episode_number")?.as_u64()? as u32;
                let ov = e.get("overview")?.as_str()?.trim().to_string();
                Some((n, ov))
            })
            .collect();

        let eps = primary
            .get("episodes")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|e| {
                        let ep_num = e.get("episode_number")?.as_u64()? as u32;
                        let name = e
                            .get("name")
                            .and_then(|v| v.as_str())
                            .map(ToString::to_string)
                            .unwrap_or_else(|| format!("Серия {ep_num}"));
                        let mut overview = e
                            .get("overview")
                            .and_then(|v| v.as_str())
                            .unwrap_or_default()
                            .trim()
                            .to_string();
                        if overview.is_empty() {
                            if let Some(en_ov) = en_map.get(&ep_num) {
                                overview = en_ov.clone();
                            }
                        }
                        let still_url = tmdb_image(
                            TMDB_IMG_POSTER,
                            e.get("still_path").and_then(|v| v.as_str()),
                        );
                        let runtime_min =
                            e.get("runtime").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
                        let air_date = e
                            .get("air_date")
                            .and_then(|v| v.as_str())
                            .unwrap_or_default()
                            .to_string();
                        Some(CinemaEpisode {
                            season_number,
                            episode_number: ep_num,
                            name,
                            overview,
                            still_url,
                            runtime_min,
                            air_date,
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        return Ok(eps);
    }

    if let Some(imdb) = imdb_id.filter(|s| s.starts_with("tt")) {
        let path = format!("/meta/series/{imdb}.json");
        if let Some(val) = cinemeta_get_json(&path).await {
            if let Some(videos) = val.pointer("/meta/videos").and_then(|v| v.as_array()) {
                let mut eps: Vec<CinemaEpisode> = videos
                    .iter()
                    .filter_map(|v| {
                        let s = v.get("season").and_then(|n| n.as_u64()).unwrap_or(0) as u32;
                        if s != season_number {
                            return None;
                        }
                        let ep_num = v
                            .get("episode")
                            .or_else(|| v.get("number"))
                            .and_then(|n| n.as_u64())
                            .unwrap_or(0) as u32;
                        if ep_num == 0 {
                            return None;
                        }
                        let name = v
                            .get("name")
                            .or_else(|| v.get("title"))
                            .and_then(|x| x.as_str())
                            .map(str::trim)
                            .filter(|x| !x.is_empty())
                            .map(ToString::to_string)
                            .unwrap_or_else(|| format!("Серия {ep_num}"));
                        let overview = v
                            .get("overview")
                            .or_else(|| v.get("description"))
                            .and_then(|x| x.as_str())
                            .unwrap_or_default()
                            .trim()
                            .to_string();
                        let still_url = sanitize_image_url(
                            v.get("thumbnail")
                                .and_then(|x| x.as_str())
                                .unwrap_or_default(),
                        );
                        let air_date = v
                            .get("released")
                            .or_else(|| v.get("firstAired"))
                            .and_then(|x| x.as_str())
                            .unwrap_or_default()
                            .chars()
                            .take(10)
                            .collect();
                        Some(CinemaEpisode {
                            season_number,
                            episode_number: ep_num,
                            name,
                            overview,
                            still_url,
                            runtime_min: 0,
                            air_date,
                        })
                    })
                    .collect();
                eps.sort_by_key(|e| e.episode_number);
                return Ok(eps);
            }
        }
    }

    if catalog_source == "tvmaze" {
        let url = format!("https://api.tvmaze.com/shows/{tmdb_id}/episodes");
        let resp = tokio::time::timeout(Duration::from_secs(7), http().get(&url).send())
            .await
            .map_err(|_| "Таймаут загрузки серий".to_string())?
            .map_err(|e| format!("Ошибка сети: {e}"))?;
        let Value::Array(arr) = resp
            .json::<Value>()
            .await
            .map_err(|e| format!("Ошибка разбора серий: {e}"))?
        else {
            return Ok(Vec::new());
        };
        let eps = arr
            .iter()
            .filter_map(parse_tvmaze_episode)
            .filter(|ep| ep.season_number == season_number)
            .collect();
        return Ok(eps);
    }

    Ok(Vec::new())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_tmdb_movie_item_correctly() {
        let val = serde_json::json!({
            "id": 603,
            "title": "Матрица",
            "original_title": "The Matrix",
            "overview": "Мир — иллюзия.",
            "release_date": "1999-03-30",
            "vote_average": 8.7,
            "poster_path": "/matrix.jpg",
            "backdrop_path": "/matrix_bg.jpg",
            "genre_ids": [28, 878]
        });
        let item = parse_tmdb_item(&val, Some(CinemaMediaType::Movie)).unwrap();
        assert_eq!(item.id, 603);
        assert_eq!(item.title, "Матрица");
        assert_eq!(item.year, "1999");
        assert_eq!(item.poster_url, "https://image.tmdb.org/t/p/w500/matrix.jpg");
        assert_eq!(item.genres, vec!["Боевик", "Фантастика"]);
    }

    #[test]
    fn parses_cinemeta_keyless_item_with_imdb_and_trailer() {
        let val = serde_json::json!({
            "imdb_id": "tt0133093",
            "moviedb_id": 603,
            "name": "The Matrix",
            "type": "movie",
            "year": "1999",
            "imdbRating": "8.7",
            "genres": ["Action", "Sci-Fi"],
            "trailers": [{ "source": "vKQi3bBA1y8", "type": "Trailer" }]
        });
        let item = parse_cinemeta_item(&val, CinemaMediaType::Movie).unwrap();
        assert_eq!(item.id, 603);
        assert_eq!(item.imdb_id.as_deref(), Some("tt0133093"));
        assert_eq!(item.genres, vec!["Боевик", "Фантастика"]);
        assert_eq!(item.trailer_youtube_key.as_deref(), Some("vKQi3bBA1y8"));
    }

    #[test]
    fn sanitizes_image_urls_for_ios_ats_and_empty_placeholders() {
        assert_eq!(sanitize_image_url(""), "");
        assert_eq!(sanitize_image_url("null"), "");
        assert_eq!(sanitize_image_url("N/A"), "");
        assert_eq!(sanitize_image_url("/relative.jpg"), "");
        assert_eq!(
            sanitize_image_url("http://images.example.com/ep1.jpg"),
            "https://images.example.com/ep1.jpg"
        );
        assert_eq!(
            sanitize_image_url("https://images.metahub.space/poster/medium/tt4574334/img"),
            "https://images.metahub.space/poster/medium/tt4574334/img"
        );
    }
}
