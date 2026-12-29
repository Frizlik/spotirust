//! Клиент каталога Netflix через TMDB API (`with_watch_providers=8&watch_region=US|RU`,
//! язык `ru-RU` с фолбэком на `en-US`) + встроенный публичный фолбэк (TVMaze / iTunes),
//! чтобы вкладка «Кино» работала сразу без обязательной авторизации и ключа.

use crate::cinema::{
    load_cached_catalog, now_unix_secs, save_cached_catalog, CinemaCatalog, CinemaDetail,
    CinemaEpisode, CinemaItem, CinemaMediaType, CinemaSeason,
};
use serde_json::Value;
use std::collections::HashSet;
use std::time::Duration;

const TMDB_BASE: &str = "https://api.themoviedb.org/3";
const TMDB_IMG_POSTER: &str = "https://image.tmdb.org/t/p/w500";
const TMDB_IMG_BACKDROP: &str = "https://image.tmdb.org/t/p/w1280";
const CATALOG_CACHE_TTL_SECS: u64 = 6 * 3600;

fn http() -> &'static reqwest::Client {
    crate::http_client::fast_search_client()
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

fn tmdb_image(prefix: &str, path: Option<&str>) -> String {
    match path.map(str::trim).filter(|s| !s.is_empty()) {
        Some(p) if p.starts_with("http://") || p.starts_with("https://") => p.to_string(),
        Some(p) => format!("{prefix}{p}"),
        None => String::new(),
    }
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
    let resp = tokio::time::timeout(Duration::from_secs(9), req.send())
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
    })
}

fn parse_tmdb_list(val: &Value, default_type: Option<CinemaMediaType>) -> Vec<CinemaItem> {
    val.get("results")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|item| parse_tmdb_item(item, default_type))
                .take(20)
                .collect()
        })
        .unwrap_or_default()
}

fn merge_en_fallback(ru_items: Vec<CinemaItem>, en_items: Vec<CinemaItem>) -> Vec<CinemaItem> {
    if ru_items.is_empty() {
        return en_items;
    }
    let en_map: std::collections::HashMap<(CinemaMediaType, u64), CinemaItem> = en_items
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

/// Загружает подборки Netflix (`with_watch_providers=8`, регион `RU`/`US`, язык `ru-RU` + `en-US` фолбэк)
/// с кэшированием в памяти и на диске. При отсутствии TMDB ключа использует живой публичный фолбэк (TVMaze + iTunes).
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
        if has_key { "tmdb" } else { "public" },
        norm_region.to_lowercase()
    );
    if !force_refresh {
        if let Some(cached) = load_cached_catalog(&cache_key, CATALOG_CACHE_TTL_SECS) {
            return Ok(cached);
        }
    }

    if has_key {
        // Если регион RU даёт пустые результаты для провайдера 8, автоматически подтягиваем US-подборку Netflix на русском языке!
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
        let trend_tv_ep = format!(
            "/discover/tv?with_watch_providers=8&watch_region=US&sort_by=vote_count.desc&include_adult=false"
        );

        let (mut popular_movies, mut popular_tv, mut new_releases, trend_tv) = tokio::join!(
            fetch_tmdb_list_with_en_fallback(api_key, &movies_ep, Some(CinemaMediaType::Movie)),
            fetch_tmdb_list_with_en_fallback(api_key, &tv_ep, Some(CinemaMediaType::Tv)),
            fetch_tmdb_list_with_en_fallback(api_key, &new_ep, Some(CinemaMediaType::Movie)),
            fetch_tmdb_list_with_en_fallback(api_key, &trend_tv_ep, Some(CinemaMediaType::Tv)),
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
        for i in 0..12 {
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

    // Живой публичный каталог без ключа (TVMaze Netflix Shows + iTunes Movies)
    let public_cat = fetch_public_catalog(norm_region).await?;
    save_cached_catalog(&cache_key, &public_cat);
    Ok(public_cat)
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
    let poster_url = v
        .pointer("/image/medium")
        .or_else(|| v.pointer("/image/original"))
        .and_then(|s| s.as_str())
        .unwrap_or_default()
        .to_string();
    let backdrop_url = v
        .pointer("/image/original")
        .or_else(|| v.pointer("/image/medium"))
        .and_then(|s| s.as_str())
        .unwrap_or_default()
        .to_string();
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
                .filter_map(|g| g.as_str().map(ToString::to_string))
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
    })
}

fn parse_itunes_movie(v: &Value) -> Option<CinemaItem> {
    let id = v.get("trackId")?.as_u64()?;
    let title = v.get("trackName")?.as_str()?.trim().to_string();
    if title.is_empty() {
        return None;
    }
    let art = v
        .get("artworkUrl100")
        .and_then(|s| s.as_str())
        .unwrap_or_default()
        .replace("100x100bb", "600x600bb");
    let overview = v
        .get("longDescription")
        .or_else(|| v.get("shortDescription"))
        .and_then(|s| s.as_str())
        .unwrap_or_default()
        .trim()
        .to_string();
    let year = v
        .get("releaseDate")
        .and_then(|s| s.as_str())
        .unwrap_or_default()
        .chars()
        .take(4)
        .collect::<String>();
    let genre = v
        .get("primaryGenreName")
        .and_then(|s| s.as_str())
        .map(|s| vec![s.to_string()])
        .unwrap_or_default();
    Some(CinemaItem {
        id,
        media_type: CinemaMediaType::Movie,
        title: title.clone(),
        original_title: title,
        overview,
        poster_url: art.clone(),
        backdrop_url: art,
        year,
        rating: 7.5,
        genres: genre,
        imdb_id: None,
        catalog_source: "itunes".to_string(),
    })
}

async fn fetch_public_catalog(region: &str) -> Result<CinemaCatalog, String> {
    let country = if region.eq_ignore_ascii_case("RU") {
        "ru"
    } else {
        "us"
    };
    let tv_fut = async {
        let mut netflix_shows = Vec::new();
        let mut top_shows = Vec::new();
        for page in [0u32, 1u32] {
            let url = format!("https://api.tvmaze.com/shows?page={page}");
            if let Ok(Ok(resp)) = tokio::time::timeout(Duration::from_secs(7), http().get(&url).send()).await {
                if let Ok(Value::Array(arr)) = resp.json::<Value>().await {
                    for s in arr {
                        let is_netflix = s
                            .pointer("/webChannel/name")
                            .and_then(|v| v.as_str())
                            .map(|n| n.eq_ignore_ascii_case("Netflix"))
                            .unwrap_or(false);
                        if let Some(item) = parse_tvmaze_show(&s) {
                            if item.poster_url.is_empty() {
                                continue;
                            }
                            if is_netflix {
                                netflix_shows.push(item);
                            } else if item.rating >= 8.0 && top_shows.len() < 30 {
                                top_shows.push(item);
                            }
                        }
                    }
                }
            }
        }
        netflix_shows.sort_by(|a, b| {
            b.rating
                .partial_cmp(&a.rating)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        if netflix_shows.len() < 12 {
            netflix_shows.extend(top_shows);
        }
        netflix_shows.truncate(20);
        netflix_shows
    };

    let movies_fut = async {
        let url = format!(
            "https://itunes.apple.com/search?media=movie&term=action&country={country}&limit=20"
        );
        let Ok(Ok(resp)) = tokio::time::timeout(Duration::from_secs(7), http().get(&url).send()).await else {
            return Vec::new();
        };
        let Ok(val) = resp.json::<Value>().await else {
            return Vec::new();
        };
        val.get("results")
            .and_then(|r| r.as_array())
            .map(|arr| arr.iter().filter_map(parse_itunes_movie).take(20).collect())
            .unwrap_or_default()
    };

    let new_fut = async {
        let url = format!(
            "https://itunes.apple.com/search?media=movie&term=2025&country={country}&limit=20"
        );
        let Ok(Ok(resp)) = tokio::time::timeout(Duration::from_secs(7), http().get(&url).send()).await else {
            return Vec::new();
        };
        let Ok(val) = resp.json::<Value>().await else {
            return Vec::new();
        };
        val.get("results")
            .and_then(|r| r.as_array())
            .map(|arr| arr.iter().filter_map(parse_itunes_movie).take(20).collect())
            .unwrap_or_default()
    };

    let (popular_tv, popular_movies, new_releases) = tokio::join!(tv_fut, movies_fut, new_fut);
    let mut trending = Vec::new();
    for i in 0..10 {
        if let Some(t) = popular_tv.get(i) {
            trending.push(t.clone());
        }
        if let Some(m) = popular_movies.get(i) {
            trending.push(m.clone());
        }
    }
    if trending.is_empty() && popular_tv.is_empty() && popular_movies.is_empty() {
        return Err("Не удалось загрузить каталог «Кино». Проверь сеть или укажи TMDB API Key в Настройках.".to_string());
    }
    Ok(CinemaCatalog {
        trending,
        popular_movies,
        popular_tv,
        new_releases,
        region: region.to_string(),
        source: "Открытый каталог (укажи TMDB API Key для полного Netflix)".to_string(),
        fetched_at_unix: now_unix_secs(),
    })
}

pub async fn search_catalog(
    api_key: &str,
    query: &str,
    region: &str,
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

    let country = if region.eq_ignore_ascii_case("RU") {
        "ru"
    } else {
        "us"
    };
    let tv_url = format!("https://api.tvmaze.com/search/shows?q={}", urlencoding::encode(q));
    let mv_url = format!(
        "https://itunes.apple.com/search?media=movie&term={}&country={country}&limit=12",
        urlencoding::encode(q)
    );
    let (tv_res, mv_res) = tokio::join!(
        tokio::time::timeout(Duration::from_secs(7), http().get(&tv_url).send()),
        tokio::time::timeout(Duration::from_secs(7), http().get(&mv_url).send()),
    );
    let mut out = Vec::new();
    if let Ok(Ok(resp)) = tv_res {
        if let Ok(Value::Array(arr)) = resp.json::<Value>().await {
            for row in arr.iter().take(12) {
                if let Some(show) = row.get("show").and_then(parse_tvmaze_show) {
                    out.push(show);
                }
            }
        }
    }
    if let Ok(Ok(resp)) = mv_res {
        if let Ok(val) = resp.json::<Value>().await {
            if let Some(arr) = val.get("results").and_then(|v| v.as_array()) {
                for m in arr.iter().take(12) {
                    if let Some(item) = parse_itunes_movie(m) {
                        out.push(item);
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
            fetch_season_episodes(api_key, item.id, first_s.season_number, &item.catalog_source)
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

    // Публичный фолбэк (TVMaze show -> сезоны и серии)
    if item.catalog_source == "tvmaze" && item.media_type == CinemaMediaType::Tv {
        let url = format!(
            "https://api.tvmaze.com/shows/{}?embed[]=seasons&embed[]=episodes",
            item.id
        );
        if let Ok(Ok(resp)) = tokio::time::timeout(Duration::from_secs(8), http().get(&url).send()).await {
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
                                let ep_cnt = s
                                    .get("episodeOrder")
                                    .and_then(|v| v.as_u64())
                                    .unwrap_or(0) as u32;
                                let air_date = s
                                    .get("premiereDate")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or_default()
                                    .to_string();
                                let poster_url = s
                                    .pointer("/image/medium")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or_default()
                                    .to_string();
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
                            .filter_map(|ep| parse_tvmaze_episode(ep))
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
        trailer_youtube_key: None,
        ru_trailer_youtube_key: None,
        en_trailer_youtube_key: None,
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
    let still_url = ep
        .pointer("/image/medium")
        .or_else(|| ep.pointer("/image/original"))
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_string();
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
        let en_map: std::collections::HashMap<u32, String> = en_res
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

    if catalog_source == "tvmaze" {
        let url = format!("https://api.tvmaze.com/shows/{tmdb_id}/episodes");
        let resp = tokio::time::timeout(Duration::from_secs(8), http().get(&url).send())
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
}
