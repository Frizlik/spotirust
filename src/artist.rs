use crate::auth::SpotifySession;
use crate::spotify::{self, Album, Track};
use regex::Regex;
use std::collections::HashMap;
use std::sync::OnceLock;
use std::time::Duration;
use tokio::sync::RwLock;

#[derive(Clone, Debug, PartialEq)]
pub struct ArtistTrack {
    pub track: Track,
    pub play_count: u64,
    pub explicit: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ArtistAlbum {
    pub album: Album,
    pub release_year: String,
    pub record_type: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RelatedArtist {
    pub name: String,
    pub spotify_id: Option<String>,
    pub image_url: String,
    pub fans_count: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ArtistProfile {
    pub name: String,
    pub image_url: String,
    pub fans_count: u64,
    pub listeners_label: String,
    pub bio: String,
    pub albums_count: u64,
    pub verified: bool,
    pub top_tracks: Vec<ArtistTrack>,
    pub discography: Vec<ArtistAlbum>,
    pub related: Vec<RelatedArtist>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ArtistSummary {
    pub name: String,
    pub image_url: String,
    pub fans_count: u64,
    pub listeners_label: String,
    pub bio: String,
    pub albums_count: u64,
}

#[derive(Clone, Debug, Default)]
struct SpotifyPublicArtist {
    name: String,
    image_url: String,
    monthly_listeners: u64,
    bio: String,
    verified: bool,
    top_tracks: Vec<ArtistTrack>,
}

fn http_client() -> &'static reqwest::Client {
    crate::http_client::fast_search_client()
}

fn ssr_client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .user_agent("curl/8.5.0")
            .tcp_nodelay(true)
            .pool_idle_timeout(Duration::from_secs(90))
            .connect_timeout(Duration::from_secs(3))
            .timeout(Duration::from_secs(4))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new())
    })
}

fn profile_cache() -> &'static RwLock<HashMap<String, ArtistProfile>> {
    static CACHE: OnceLock<RwLock<HashMap<String, ArtistProfile>>> = OnceLock::new();
    CACHE.get_or_init(|| RwLock::new(HashMap::new()))
}

fn summary_cache() -> &'static RwLock<HashMap<String, ArtistSummary>> {
    static CACHE: OnceLock<RwLock<HashMap<String, ArtistSummary>>> = OnceLock::new();
    CACHE.get_or_init(|| RwLock::new(HashMap::new()))
}

fn spotify_public_cache() -> &'static RwLock<HashMap<String, Option<SpotifyPublicArtist>>> {
    static CACHE: OnceLock<RwLock<HashMap<String, Option<SpotifyPublicArtist>>>> = OnceLock::new();
    CACHE.get_or_init(|| RwLock::new(HashMap::new()))
}

/// Безопасная нижняя граница UTF-8 символа (никогда не паникует на кириллице и эмодзи)
fn floor_char_boundary(s: &str, mut idx: usize) -> usize {
    idx = idx.min(s.len());
    while idx > 0 && !s.is_char_boundary(idx) {
        idx -= 1;
    }
    idx
}

/// Безопасная верхняя граница UTF-8 символа
fn ceil_char_boundary(s: &str, mut idx: usize) -> usize {
    idx = idx.min(s.len());
    while idx < s.len() && !s.is_char_boundary(idx) {
        idx += 1;
    }
    idx
}

/// Проверяет, что ID похож на настоящий Spotify ID (22 символа base62, не `dz:...`)
pub fn is_valid_spotify_id(id: &str) -> bool {
    let t = id.trim();
    t.len() == 22 && t.bytes().all(|b| b.is_ascii_alphanumeric())
}

/// Форматирует большие числа в стиле Spotify: 1 428 500
pub fn format_count(n: u64) -> String {
    let s = n.to_string();
    let bytes = s.as_bytes();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, &b) in bytes.iter().enumerate() {
        if i > 0 && (bytes.len() - i) % 3 == 0 {
            out.push(' ');
        }
        out.push(b as char);
    }
    out
}

pub fn primary_artist_name(artist_field: &str) -> String {
    artist_field
        .split([',', '&', '×'])
        .next()
        .unwrap_or(artist_field)
        .trim()
        .to_string()
}

fn normalize_artist_key(s: &str) -> String {
    // NFD-свёртка для русской «й» и ё -> е + оставляем только буквы и цифры в нижнем регистре
    let folded = s.replace("и\u{0306}", "й").replace("И\u{0306}", "й");
    folded
        .to_lowercase()
        .replace('ё', "е")
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect()
}

fn artist_word_tokens(s: &str) -> Vec<String> {
    let folded = s.replace("и\u{0306}", "й").replace("И\u{0306}", "й");
    folded
        .to_lowercase()
        .replace('ё', "е")
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(ToString::to_string)
        .collect()
}

/// Строгое совпадение имени артиста (регистр/пробелы/пунктуация/транслит игнорируются,
/// но разные имена вроде «YASMI» и «Yasmine» НИКОГДА не считаются одинаковыми).
pub fn artist_names_match(a: &str, b: &str) -> bool {
    let ka = normalize_artist_key(a);
    let kb = normalize_artist_key(b);
    if ka.is_empty() || kb.is_empty() {
        return false;
    }
    if ka == kb {
        return true;
    }
    let ta = normalize_artist_key(&crate::audio_source::translit_ru_to_lat_pub(&ka));
    let tb = normalize_artist_key(&crate::audio_source::translit_ru_to_lat_pub(&kb));
    !ta.is_empty() && ta == tb
}

/// Совпадение для профиля артиста: допускает дуэты вида «Miyagi & Andy Panda» при запросе «Miyagi»,
/// но гарантированно отклоняет чужих артистов с похожим началом («Yasmine» != «YASMI»).
pub fn artist_names_match_profile(candidate: &str, requested: &str) -> bool {
    if artist_names_match(candidate, requested) {
        return true;
    }
    if candidate.contains('&') || candidate.contains('×') {
        let prim = primary_artist_name(candidate);
        if artist_names_match(&prim, requested) {
            return true;
        }
    }
    false
}

/// Выбирает лучшего артиста из выдачи Deezer: сначала точное совпадение (по максимуму фанатов),
/// затем дуэт/группу с тем же основным именем, затем совпадение всех слов целиком — никогда
/// не подсовывает «Yasmine» или «Yasmine Hamdan» вместо «YASMI».
fn pick_best_deezer_artist<'a>(
    items: &'a [serde_json::Value],
    want: &str,
) -> Option<&'a serde_json::Value> {
    if let Some(exact) = items
        .iter()
        .filter(|a| {
            a["name"]
                .as_str()
                .map(|n| artist_names_match(n, want))
                .unwrap_or(false)
        })
        .max_by_key(|a| a["nb_fan"].as_u64().unwrap_or(0))
    {
        return Some(exact);
    }

    if let Some(duo) = items
        .iter()
        .filter(|a| {
            a["name"]
                .as_str()
                .map(|n| artist_names_match_profile(n, want))
                .unwrap_or(false)
        })
        .max_by_key(|a| a["nb_fan"].as_u64().unwrap_or(0))
    {
        return Some(duo);
    }

    let want_tokens = artist_word_tokens(want);
    if !want_tokens.is_empty() {
        if let Some(token_hit) = items
            .iter()
            .filter(|a| {
                a["name"]
                    .as_str()
                    .map(|n| {
                        let c_tokens = artist_word_tokens(n);
                        want_tokens
                            .iter()
                            .all(|wt| c_tokens.iter().any(|ct| ct == wt))
                    })
                    .unwrap_or(false)
            })
            .max_by_key(|a| a["nb_fan"].as_u64().unwrap_or(0))
        {
            return Some(token_hit);
        }
    }

    None
}

fn decode_html_entities(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#x27;", "'")
        .replace("&#39;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&nbsp;", " ")
        .replace("&#x2F;", "/")
}

fn parse_monthly_listeners_from_html(html: &str) -> u64 {
    static RE_EXACT: OnceLock<Regex> = OnceLock::new();
    let re_exact = RE_EXACT
        .get_or_init(|| Regex::new(r"(?i)([0-9]{1,3}(?:[,\s\u{00A0}][0-9]{3})+)\s+monthly listeners").unwrap());
    for cap in re_exact.captures_iter(html) {
        let digits: String = cap[1].chars().filter(|c| c.is_ascii_digit()).collect();
        if let Ok(n) = digits.parse::<u64>() {
            if n > 0 {
                return n;
            }
        }
    }

    static RE_PLAIN: OnceLock<Regex> = OnceLock::new();
    let re_plain =
        RE_PLAIN.get_or_init(|| Regex::new(r"(?i)([0-9]{3,})\s+monthly listeners").unwrap());
    if let Some(cap) = re_plain.captures(html) {
        if let Ok(n) = cap[1].parse::<u64>() {
            if n > 0 {
                return n;
            }
        }
    }

    static RE_COMPACT: OnceLock<Regex> = OnceLock::new();
    let re_compact = RE_COMPACT
        .get_or_init(|| Regex::new(r"(?i)([0-9]+(?:\.[0-9]+)?)\s*([KMB])\s+monthly listeners").unwrap());
    if let Some(cap) = re_compact.captures(html) {
        if let Ok(base) = cap[1].parse::<f64>() {
            let mult = match cap[2].to_ascii_uppercase().as_str() {
                "K" => 1_000.0,
                "M" => 1_000_000.0,
                "B" => 1_000_000_000.0,
                _ => 1.0,
            };
            return (base * mult).round() as u64;
        }
    }

    0
}

fn parse_meta_property(html: &str, prop: &str) -> String {
    let pattern = format!(r#"<meta[^>]+property="{prop}"[^>]+content="([^"]+)""#);
    if let Ok(re) = Regex::new(&pattern) {
        if let Some(cap) = re.captures(html) {
            return decode_html_entities(&cap[1]).trim().to_string();
        }
    }
    let pattern_rev = format!(r#"<meta[^>]+content="([^"]+)"[^>]+property="{prop}""#);
    if let Ok(re) = Regex::new(&pattern_rev) {
        if let Some(cap) = re.captures(html) {
            return decode_html_entities(&cap[1]).trim().to_string();
        }
    }
    String::new()
}

fn parse_spotify_bio(html: &str) -> String {
    let Some(pos) = html.find("expandable-description") else {
        return String::new();
    };
    let end = ceil_char_boundary(html, pos.saturating_add(6000));
    let slice = &html[pos..end];
    static RE_SPAN: OnceLock<Regex> = OnceLock::new();
    let re = RE_SPAN.get_or_init(|| Regex::new(r#"(?s)<span[^>]*>(.*?)</span>"#).unwrap());
    static RE_TAGS: OnceLock<Regex> = OnceLock::new();
    let re_tags = RE_TAGS.get_or_init(|| Regex::new(r"<[^>]+>").unwrap());
    let mut best = String::new();
    for cap in re.captures_iter(slice) {
        let clean = decode_html_entities(&re_tags.replace_all(&cap[1], " "))
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        if clean.len() > best.len() && clean.len() >= 20 {
            best = clean;
        }
    }
    best
}

fn parse_spotify_top_tracks(
    html: &str,
    artist_name: &str,
    spotify_artist_id: &str,
    fallback_cover: &str,
) -> Vec<ArtistTrack> {
    static RE_ROW: OnceLock<Regex> = OnceLock::new();
    let re_row = RE_ROW.get_or_init(|| {
        Regex::new(
            r#"(?s)id="listrow-title-track-spotify:track:([A-Za-z0-9]{22})-\d+"[^>]*>(?:<span[^>]*>)?([^<]+)(?:</span>)?</p>.*?data-encore-id="text">([0-9]{1,3}(?:,[0-9]{3})+|[0-9]{4,})</span>"#,
        )
        .unwrap()
    });
    static RE_IMG: OnceLock<Regex> = OnceLock::new();
    let re_img = RE_IMG
        .get_or_init(|| Regex::new(r#"src="(https://i\.scdn\.co/image/[^"]+)""#).unwrap());

    let mut out = Vec::new();
    for cap in re_row.captures_iter(html) {
        let Some(m) = cap.get(0) else {
            continue;
        };
        let track_id = cap[1].to_string();
        let title = decode_html_entities(&cap[2]).trim().to_string();
        let digits: String = cap[3].chars().filter(|c| c.is_ascii_digit()).collect();
        let play_count = digits.parse::<u64>().unwrap_or(0);

        let start = floor_char_boundary(html, m.start().saturating_sub(1500));
        let before = &html[start..m.start()];
        let cover_url = re_img
            .captures_iter(before)
            .last()
            .map(|c| c[1].to_string())
            .unwrap_or_else(|| fallback_cover.to_string());

        let after_end = ceil_char_boundary(html, m.end().saturating_add(400));
        let row_snippet = &html[m.start()..after_end];
        let explicit = row_snippet.contains("Explicit") || row_snippet.contains(">E<");

        out.push(ArtistTrack {
            track: Track {
                id: track_id,
                title,
                artist: artist_name.to_string(),
                artist_id: spotify_artist_id.to_string(),
                album_id: String::new(),
                album_name: String::new(),
                cover_url,
                duration_ms: 0,
            },
            play_count,
            explicit,
        });
        if out.len() >= 10 {
            break;
        }
    }
    out
}

fn parse_spotify_artist_html(html: &str, spotify_artist_id: &str) -> Option<SpotifyPublicArtist> {
    let monthly_listeners = parse_monthly_listeners_from_html(html);
    let name = parse_meta_property(html, "og:title");
    let image_url = parse_meta_property(html, "og:image");
    if monthly_listeners == 0 && name.is_empty() {
        return None;
    }
    let bio = parse_spotify_bio(html);
    let verified = html.contains("Verified Artist") || monthly_listeners >= 1_000;
    let top_tracks = parse_spotify_top_tracks(html, &name, spotify_artist_id, &image_url);
    Some(SpotifyPublicArtist {
        name,
        image_url,
        monthly_listeners,
        bio,
        verified,
        top_tracks,
    })
}

async fn fetch_spotify_artist_public(spotify_id: &str) -> Option<SpotifyPublicArtist> {
    if !is_valid_spotify_id(spotify_id) {
        return None;
    }
    if let Some(cached) = spotify_public_cache().read().await.get(spotify_id).cloned() {
        return cached;
    }

    let url = format!("https://open.spotify.com/artist/{spotify_id}");
    let req = async {
        let resp = ssr_client()
            .get(&url)
            .header("Accept-Language", "en-US,en;q=0.9")
            .send()
            .await
            .ok()?;
        if !resp.status().is_success() {
            return None;
        }
        let html = resp.text().await.ok()?;
        parse_spotify_artist_html(&html, spotify_id)
    };
    let parsed = tokio::time::timeout(Duration::from_secs(4), req)
        .await
        .ok()
        .flatten();

    eprintln!(
        "[SpotiRust][Artist] SSR open.spotify.com/artist/{spotify_id} -> ok={}",
        parsed.is_some()
    );

    spotify_public_cache()
        .write()
        .await
        .insert(spotify_id.to_string(), parsed.clone());
    parsed
}

async fn get_json(url: &str) -> Option<serde_json::Value> {
    let req = async {
        let resp = http_client().get(url).send().await.ok()?;
        if !resp.status().is_success() {
            return None;
        }
        resp.json::<serde_json::Value>().await.ok()
    };
    tokio::time::timeout(Duration::from_secs(4), req)
        .await
        .ok()
        .flatten()
}

pub async fn fetch_artist_summary(
    raw_artist: &str,
    spotify_artist_id: Option<&str>,
) -> Option<ArtistSummary> {
    let name_q = primary_artist_name(raw_artist);
    if name_q.is_empty() {
        return None;
    }
    let sp_id = spotify_artist_id.filter(|id| is_valid_spotify_id(id));
    let cache_key = format!("{}|{}", name_q.to_lowercase(), sp_id.unwrap_or(""));
    if let Some(cached) = summary_cache().read().await.get(&cache_key).cloned() {
        return Some(cached);
    }

    let dz_url = format!(
        "https://api.deezer.com/search/artist?q={}&limit=10",
        urlencoding::encode(&name_q)
    );
    let sp_fut = async {
        match sp_id {
            Some(id) => fetch_spotify_artist_public(id).await,
            None => None,
        }
    };
    let (mut sp_opt, dz_opt) = tokio::join!(sp_fut, get_json(&dz_url));

    if let Some(ref sp) = sp_opt {
        if !sp.name.is_empty()
            && !artist_names_match_profile(&sp.name, &name_q)
            && !artist_names_match_profile(&sp.name, raw_artist.trim())
        {
            eprintln!(
                "[SpotiRust][Artist] summary: rejecting mismatched Spotify SSR name=\"{}\" for requested=\"{}\"",
                sp.name, name_q
            );
            sp_opt = None;
        }
    }

    let dz_a = dz_opt
        .as_ref()
        .and_then(|j| j["data"].as_array())
        .and_then(|arr| pick_best_deezer_artist(arr, &name_q));

    if sp_opt.is_none() && dz_a.is_none() {
        return None;
    }

    let dz_name = dz_a
        .and_then(|a| a["name"].as_str())
        .unwrap_or(&name_q)
        .to_string();
    let dz_img = dz_a
        .and_then(|a| {
            a["picture_xl"]
                .as_str()
                .or_else(|| a["picture_big"].as_str())
                .or_else(|| a["picture_medium"].as_str())
        })
        .unwrap_or_default()
        .to_string();
    let dz_fans = dz_a.and_then(|a| a["nb_fan"].as_u64()).unwrap_or(0);
    let dz_albums = dz_a.and_then(|a| a["nb_album"].as_u64()).unwrap_or(0);

    let (name, image_url, fans_count, listeners_label, bio) = match sp_opt {
        Some(sp) if sp.monthly_listeners > 0 => (
            if !sp.name.is_empty() { sp.name } else { dz_name },
            if !sp.image_url.is_empty() {
                sp.image_url
            } else {
                dz_img
            },
            sp.monthly_listeners,
            "слушателей в месяц".to_string(),
            sp.bio,
        ),
        Some(sp) => (
            if !sp.name.is_empty() { sp.name } else { dz_name },
            if !sp.image_url.is_empty() {
                sp.image_url
            } else {
                dz_img
            },
            dz_fans,
            "подписчиков (Deezer)".to_string(),
            sp.bio,
        ),
        None => (
            dz_name,
            dz_img,
            dz_fans,
            "подписчиков (Deezer)".to_string(),
            String::new(),
        ),
    };

    let summary = ArtistSummary {
        name,
        image_url,
        fans_count,
        listeners_label,
        bio,
        albums_count: dz_albums,
    };
    summary_cache()
        .write()
        .await
        .insert(cache_key, summary.clone());
    Some(summary)
}

/// Мгновенная проверка кэша профиля артиста по Spotify ID или имени
pub async fn get_cached_artist_profile(
    raw_artist: &str,
    spotify_artist_id: Option<&str>,
) -> Option<ArtistProfile> {
    let cache = profile_cache().read().await;
    let name_q = primary_artist_name(raw_artist);
    if let Some(id) = spotify_artist_id.filter(|id| is_valid_spotify_id(id)) {
        if let Some(prof) = cache.get(&format!("id:{id}")).cloned() {
            if name_q.is_empty()
                || artist_names_match_profile(&prof.name, &name_q)
                || artist_names_match_profile(&prof.name, raw_artist.trim())
            {
                return Some(prof);
            }
        }
    }
    if !name_q.is_empty() {
        if let Some(prof) = cache.get(&format!("name:{}", name_q.to_lowercase())).cloned() {
            return Some(prof);
        }
    }
    None
}

pub async fn fetch_artist_profile_with_session(
    raw_artist: &str,
    spotify_artist_id: Option<&str>,
    oauth_sess: Option<&SpotifySession>,
) -> Result<ArtistProfile, String> {
    let name_q = primary_artist_name(raw_artist);
    if name_q.is_empty() {
        return Err("Пустое имя исполнителя.".into());
    }
    let sp_id = spotify_artist_id.filter(|id| is_valid_spotify_id(id));

    if let Some(cached) = get_cached_artist_profile(&name_q, sp_id).await {
        return Ok(cached);
    }

    let search_url = format!(
        "https://api.deezer.com/search/artist?q={}&limit=10",
        urlencoding::encode(&name_q)
    );
    let sp_pub_fut = async {
        match sp_id {
            Some(id) => fetch_spotify_artist_public(id).await,
            None => None,
        }
    };
    let sp_api_fut = async {
        match (sp_id, oauth_sess) {
            (Some(id), Some(sess)) => Some(spotify::get_artist_bundle(id, sess).await),
            _ => None,
        }
    };

    let (mut sp_opt, mut sp_bundle_opt, search_json) =
        tokio::join!(sp_pub_fut, sp_api_fut, get_json(&search_url));

    let mut sp_id_rejected = false;
    if let Some(ref sp) = sp_opt {
        if !sp.name.is_empty()
            && !artist_names_match_profile(&sp.name, &name_q)
            && !artist_names_match_profile(&sp.name, raw_artist.trim())
        {
            eprintln!(
                "[SpotiRust][Artist] rejecting mismatched Spotify SSR name=\"{}\" for requested=\"{}\" (id={:?})",
                sp.name, name_q, sp_id
            );
            sp_opt = None;
            sp_id_rejected = true;
        }
    }
    if let Some((Some(ref d), _, _)) = sp_bundle_opt {
        if !d.name.is_empty()
            && !artist_names_match_profile(&d.name, &name_q)
            && !artist_names_match_profile(&d.name, raw_artist.trim())
        {
            eprintln!(
                "[SpotiRust][Artist] rejecting mismatched Spotify OAuth name=\"{}\" for requested=\"{}\" (id={:?})",
                d.name, name_q, sp_id
            );
            sp_bundle_opt = None;
            sp_id_rejected = true;
        }
    }
    let effective_sp_id = if sp_id_rejected { None } else { sp_id };

    let artist_obj = search_json
        .as_ref()
        .and_then(|j| j["data"].as_array())
        .and_then(|arr| pick_best_deezer_artist(arr, &name_q));

    let has_sp_bundle = sp_bundle_opt
        .as_ref()
        .map(|(d, t, a)| d.is_some() || !t.is_empty() || !a.is_empty())
        .unwrap_or(false);

    if sp_opt.is_none() && artist_obj.is_none() && !has_sp_bundle {
        return Err(format!(
            "Не удалось загрузить профиль «{name_q}» — проверь интернет или VPN."
        ));
    }

    let mut dz_top_tracks = Vec::new();
    let mut discography = Vec::new();
    let mut related = Vec::new();
    let mut dz_name = name_q.clone();
    let mut dz_image = String::new();
    let mut dz_fans = 0u64;
    let mut albums_count = 0u64;

    if let Some(a_obj) = artist_obj {
        dz_name = a_obj["name"].as_str().unwrap_or(&name_q).to_string();
        dz_image = a_obj["picture_xl"]
            .as_str()
            .or_else(|| a_obj["picture_big"].as_str())
            .or_else(|| a_obj["picture_medium"].as_str())
            .unwrap_or_default()
            .to_string();
        dz_fans = a_obj["nb_fan"].as_u64().unwrap_or(0);
        albums_count = a_obj["nb_album"].as_u64().unwrap_or(0);

        if let Some(dz_id) = a_obj["id"].as_u64() {
            let top_url = format!("https://api.deezer.com/artist/{dz_id}/top?limit=10");
            let alb_url = format!("https://api.deezer.com/artist/{dz_id}/albums?limit=20");
            let rel_url = format!("https://api.deezer.com/artist/{dz_id}/related?limit=10");

            let (top_json, alb_json, rel_json) = tokio::join!(
                get_json(&top_url),
                get_json(&alb_url),
                get_json(&rel_url)
            );

            if let Some(items) = top_json.and_then(|j| j["data"].as_array().cloned()) {
                for t in items {
                    let id = t["id"]
                        .as_u64()
                        .map(|n| format!("dz:{n}"))
                        .unwrap_or_default();
                    if id.is_empty() {
                        continue;
                    }
                    let title = t["title"].as_str().unwrap_or("Unknown").to_string();
                    let artist_str = t["contributors"]
                        .as_array()
                        .map(|arr| {
                            arr.iter()
                                .filter_map(|c| c["name"].as_str())
                                .collect::<Vec<_>>()
                                .join(", ")
                        })
                        .filter(|s| !s.is_empty())
                        .unwrap_or_else(|| dz_name.clone());
                    let album_id = t["album"]["id"]
                        .as_u64()
                        .map(|n| format!("dz:{n}"))
                        .unwrap_or_default();
                    let album_name = t["album"]["title"].as_str().unwrap_or_default().to_string();
                    let cover_url = t["album"]["cover_xl"]
                        .as_str()
                        .or_else(|| t["album"]["cover_big"].as_str())
                        .or_else(|| t["album"]["cover_medium"].as_str())
                        .unwrap_or(&dz_image)
                        .to_string();
                    let duration_ms = t["duration"].as_u64().unwrap_or(0) * 1000;
                    let play_count = t["rank"].as_u64().unwrap_or(0);
                    let explicit = t["explicit_lyrics"].as_bool().unwrap_or(false);

                    dz_top_tracks.push(ArtistTrack {
                        track: Track {
                            id,
                            title,
                            artist: artist_str,
                            artist_id: effective_sp_id
                                .map(str::to_string)
                                .unwrap_or_else(|| format!("dz:{dz_id}")),
                            album_id,
                            album_name,
                            cover_url,
                            duration_ms,
                        },
                        play_count,
                        explicit,
                    });
                }
            }

            if let Some(items) = alb_json.and_then(|j| j["data"].as_array().cloned()) {
                for a in items {
                    let Some(aid) = a["id"].as_u64() else {
                        continue;
                    };
                    let release_year = a["release_date"]
                        .as_str()
                        .and_then(|d| d.split('-').next())
                        .unwrap_or("")
                        .to_string();
                    let record_type = match a["record_type"].as_str().unwrap_or("album") {
                        "single" => "Сингл",
                        "ep" => "EP",
                        "compile" => "Сборник",
                        _ => "Альбом",
                    }
                    .to_string();
                    discography.push(ArtistAlbum {
                        album: Album {
                            id: format!("dz:{aid}"),
                            name: a["title"].as_str().unwrap_or("Album").to_string(),
                            artist: dz_name.clone(),
                            cover_url: a["cover_xl"]
                                .as_str()
                                .or_else(|| a["cover_big"].as_str())
                                .or_else(|| a["cover_medium"].as_str())
                                .unwrap_or_default()
                                .to_string(),
                        },
                        release_year,
                        record_type,
                    });
                }
            }

            if let Some(items) = rel_json.and_then(|j| j["data"].as_array().cloned()) {
                for r in items {
                    let Some(rname) = r["name"].as_str() else {
                        continue;
                    };
                    related.push(RelatedArtist {
                        name: rname.to_string(),
                        spotify_id: None,
                        image_url: r["picture_xl"]
                            .as_str()
                            .or_else(|| r["picture_big"].as_str())
                            .or_else(|| r["picture_medium"].as_str())
                            .unwrap_or_default()
                            .to_string(),
                        fans_count: r["nb_fan"].as_u64().unwrap_or(0),
                    });
                }
            }
        }
    }

    // Если есть официальные данные Spotify Web API (OAuth), дополняем дискографию и треки
    let mut oauth_name = String::new();
    let mut oauth_img = String::new();
    let mut oauth_followers = 0u64;
    let mut oauth_tracks: Vec<ArtistTrack> = Vec::new();
    if let Some((details_opt, tracks_api, albums_api)) = sp_bundle_opt {
        if let Some(d) = details_opt {
            oauth_name = d.name;
            oauth_img = d.image_url;
            oauth_followers = d.followers;
        }
        for (tr, explicit) in tracks_api {
            oauth_tracks.push(ArtistTrack {
                track: tr,
                play_count: 0,
                explicit,
            });
        }
        if !albums_api.is_empty() {
            discography = albums_api
                .into_iter()
                .map(|(album, release_year, record_type)| ArtistAlbum {
                    album,
                    release_year,
                    record_type,
                })
                .collect();
            albums_count = albums_count.max(discography.len() as u64);
        }
    }

    // Сортируем дискографию по году выхода по убыванию (самый свежий релиз первым!)
    discography.sort_by(|a, b| b.release_year.cmp(&a.release_year));

    let (artist_name, image_url, fans_count, listeners_label, bio, verified, top_tracks) =
        if let Some(sp) = sp_opt {
            let final_name = if !sp.name.is_empty() {
                sp.name
            } else if !oauth_name.is_empty() {
                oauth_name
            } else {
                dz_name
            };
            let final_img = if !sp.image_url.is_empty() {
                sp.image_url
            } else if !oauth_img.is_empty() {
                oauth_img
            } else {
                dz_image
            };
            let (final_fans, final_label) = if sp.monthly_listeners > 0 {
                (sp.monthly_listeners, "слушателей в месяц".to_string())
            } else if oauth_followers > 0 {
                (oauth_followers, "подписчиков в Spotify".to_string())
            } else {
                (dz_fans, "подписчиков (Deezer)".to_string())
            };

            let merged_tracks = if !sp.top_tracks.is_empty() {
                let mut meta_by_title: HashMap<String, (u64, String, String, bool)> = HashMap::new();
                for dt in dz_top_tracks.iter().chain(oauth_tracks.iter()) {
                    meta_by_title.insert(
                        dt.track.title.to_lowercase(),
                        (
                            dt.track.duration_ms,
                            dt.track.album_id.clone(),
                            dt.track.album_name.clone(),
                            dt.explicit,
                        ),
                    );
                }
                let mut merged: Vec<ArtistTrack> = sp
                    .top_tracks
                    .into_iter()
                    .map(|mut st| {
                        if let Some((dur, aid, alb, exp)) =
                            meta_by_title.get(&st.track.title.to_lowercase())
                        {
                            if st.track.duration_ms == 0 {
                                st.track.duration_ms = *dur;
                            }
                            if st.track.album_id.is_empty() {
                                st.track.album_id = aid.clone();
                            }
                            if st.track.album_name.is_empty() {
                                st.track.album_name = alb.clone();
                            }
                            st.explicit = st.explicit || *exp;
                        }
                        if st.track.artist.is_empty() {
                            st.track.artist = final_name.clone();
                        }
                        st
                    })
                    .collect();
                for extra in oauth_tracks.into_iter().chain(dz_top_tracks.into_iter()) {
                    if merged.len() >= 10 {
                        break;
                    }
                    let exists = merged
                        .iter()
                        .any(|m| m.track.title.eq_ignore_ascii_case(&extra.track.title));
                    if !exists {
                        merged.push(extra);
                    }
                }
                merged
            } else if !oauth_tracks.is_empty() {
                oauth_tracks
            } else {
                dz_top_tracks
            };

            (
                final_name,
                final_img,
                final_fans,
                final_label,
                sp.bio,
                sp.verified,
                merged_tracks,
            )
        } else {
            let final_name = if !oauth_name.is_empty() {
                oauth_name
            } else {
                dz_name
            };
            let final_img = if !oauth_img.is_empty() {
                oauth_img
            } else {
                dz_image
            };
            let (final_fans, final_label) = if oauth_followers > 0 {
                (oauth_followers, "подписчиков в Spotify".to_string())
            } else {
                (dz_fans, "подписчиков (Deezer)".to_string())
            };
            let tracks = if !oauth_tracks.is_empty() {
                oauth_tracks
            } else {
                dz_top_tracks
            };
            (
                final_name,
                final_img,
                final_fans,
                final_label,
                String::new(),
                final_fans >= 1000,
                tracks,
            )
        };

    let profile = ArtistProfile {
        name: artist_name.clone(),
        image_url: image_url.clone(),
        fans_count,
        listeners_label: listeners_label.clone(),
        bio: bio.clone(),
        albums_count,
        verified,
        top_tracks,
        discography,
        related,
    };

    let sum_key = format!("{}|{}", name_q.to_lowercase(), effective_sp_id.unwrap_or(""));
    summary_cache().write().await.insert(
        sum_key,
        ArtistSummary {
            name: artist_name.clone(),
            image_url,
            fans_count,
            listeners_label,
            bio,
            albums_count,
        },
    );

    let mut pcache = profile_cache().write().await;
    pcache.insert(format!("name:{}", name_q.to_lowercase()), profile.clone());
    pcache.insert(
        format!("name:{}", artist_name.to_lowercase()),
        profile.clone(),
    );
    if let Some(id) = effective_sp_id {
        pcache.insert(format!("id:{id}"), profile.clone());
    }

    Ok(profile)
}

pub async fn fetch_deezer_album_tracks(
    dz_album_id: &str,
    album_name: &str,
    album_cover: &str,
) -> Result<Vec<Track>, String> {
    let numeric_id = dz_album_id.strip_prefix("dz:").unwrap_or(dz_album_id);
    let url = format!("https://api.deezer.com/album/{numeric_id}/tracks?limit=100");
    let json = get_json(&url)
        .await
        .ok_or_else(|| "Не удалось загрузить треки альбома.".to_string())?;

    let mut out = Vec::new();
    if let Some(items) = json["data"].as_array() {
        for t in items {
            let Some(tid) = t["id"].as_u64() else {
                continue;
            };
            let artist_name = t["artist"]["name"]
                .as_str()
                .unwrap_or("Unknown")
                .to_string();
            out.push(Track {
                id: format!("dz:{tid}"),
                title: t["title"].as_str().unwrap_or("Unknown").to_string(),
                artist: artist_name,
                artist_id: t["artist"]["id"]
                    .as_u64()
                    .map(|n| format!("dz:{n}"))
                    .unwrap_or_default(),
                album_id: format!("dz:{numeric_id}"),
                album_name: album_name.to_string(),
                cover_url: album_cover.to_string(),
                duration_ms: t["duration"].as_u64().unwrap_or(0) * 1000,
            });
        }
    }
    Ok(out)
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PublicSearchCatalog {
    pub tracks: Vec<Track>,
    pub artists: Vec<RelatedArtist>,
    pub albums: Vec<ArtistAlbum>,
    pub playlists: Vec<crate::spotify::Playlist>,
}

/// Быстрый публичный поиск артистов, альбомов и треков (дополняет поиск Spotify на вкладке Search)
pub async fn search_public_catalog(query: &str) -> PublicSearchCatalog {
    let q = query.trim();
    if q.is_empty() {
        return PublicSearchCatalog::default();
    }
    let enc = urlencoding::encode(q);
    let tr_url = format!("https://api.deezer.com/search/track?q={enc}&limit=12");
    let ar_url = format!("https://api.deezer.com/search/artist?q={enc}&limit=8");
    let al_url = format!("https://api.deezer.com/search/album?q={enc}&limit=10");

    let (tr_json, ar_json, al_json) =
        tokio::join!(get_json(&tr_url), get_json(&ar_url), get_json(&al_url));

    let mut tracks = Vec::new();
    if let Some(items) = tr_json.and_then(|j| j["data"].as_array().cloned()) {
        for t in items {
            let Some(tid) = t["id"].as_u64() else {
                continue;
            };
            tracks.push(Track {
                id: format!("dz:{tid}"),
                title: t["title"].as_str().unwrap_or("Unknown").to_string(),
                artist: t["artist"]["name"].as_str().unwrap_or("Unknown").to_string(),
                artist_id: t["artist"]["id"]
                    .as_u64()
                    .map(|n| format!("dz:{n}"))
                    .unwrap_or_default(),
                album_id: t["album"]["id"]
                    .as_u64()
                    .map(|n| format!("dz:{n}"))
                    .unwrap_or_default(),
                album_name: t["album"]["title"].as_str().unwrap_or_default().to_string(),
                cover_url: t["album"]["cover_xl"]
                    .as_str()
                    .or_else(|| t["album"]["cover_big"].as_str())
                    .or_else(|| t["album"]["cover_medium"].as_str())
                    .unwrap_or_default()
                    .to_string(),
                duration_ms: t["duration"].as_u64().unwrap_or(0) * 1000,
            });
        }
    }

    let mut artists = Vec::new();
    if let Some(items) = ar_json.and_then(|j| j["data"].as_array().cloned()) {
        for a in items {
            let Some(name) = a["name"].as_str() else {
                continue;
            };
            artists.push(RelatedArtist {
                name: name.to_string(),
                spotify_id: None,
                image_url: a["picture_xl"]
                    .as_str()
                    .or_else(|| a["picture_big"].as_str())
                    .or_else(|| a["picture_medium"].as_str())
                    .unwrap_or_default()
                    .to_string(),
                fans_count: a["nb_fan"].as_u64().unwrap_or(0),
            });
        }
    }

    let mut albums = Vec::new();
    if let Some(items) = al_json.and_then(|j| j["data"].as_array().cloned()) {
        for a in items {
            let Some(aid) = a["id"].as_u64() else {
                continue;
            };
            let record_type = match a["record_type"].as_str().unwrap_or("album") {
                "single" => "Сингл",
                "ep" => "EP",
                "compile" => "Сборник",
                _ => "Альбом",
            }
            .to_string();
            albums.push(ArtistAlbum {
                album: Album {
                    id: format!("dz:{aid}"),
                    name: a["title"].as_str().unwrap_or("Album").to_string(),
                    artist: a["artist"]["name"].as_str().unwrap_or("Unknown").to_string(),
                    cover_url: a["cover_xl"]
                        .as_str()
                        .or_else(|| a["cover_big"].as_str())
                        .or_else(|| a["cover_medium"].as_str())
                        .unwrap_or_default()
                        .to_string(),
                },
                release_year: String::new(),
                record_type,
            });
        }
    }

    PublicSearchCatalog {
        tracks,
        artists,
        albums,
        playlists: Vec::new(),
    }
}

/// Быстрый поиск и загрузка альбома в Deezer (1 запрос поиска альбома/трека + 1 запрос треков).
/// Используется как основной источник для `dz:` и как надёжный фолбэк при пустом `album_id` или бесплатном Spotify API.
pub async fn find_and_fetch_deezer_album(
    artist: &str,
    album_name: &str,
    fallback_track_title: &str,
) -> Result<(Album, String, String, Vec<Track>), String> {
    let prim_artist = primary_artist_name(artist);
    let clean_alb = album_name.trim();
    let clean_tr = fallback_track_title.trim();

    let mut chosen_id: Option<u64> = None;
    let mut chosen_name = clean_alb.to_string();
    let mut chosen_artist = if prim_artist.is_empty() {
        artist.trim().to_string()
    } else {
        prim_artist.clone()
    };
    let mut chosen_cover = String::new();
    let mut chosen_type = "Альбом".to_string();
    let mut chosen_year = String::new();

    // 1. Быстрый прямой поиск альбома: `/search/album?q=...` (1 запрос вместо 3!)
    if !clean_alb.is_empty() {
        let q = if prim_artist.is_empty() {
            clean_alb.to_string()
        } else {
            format!("{prim_artist} {clean_alb}")
        };
        let url = format!(
            "https://api.deezer.com/search/album?q={}&limit=5",
            urlencoding::encode(&q)
        );
        if let Some(items) = get_json(&url)
            .await
            .and_then(|j| j["data"].as_array().cloned())
        {
            let target_alb_lc = clean_alb.to_lowercase();
            let target_art_lc = prim_artist.to_lowercase();
            let best = items
                .iter()
                .find(|a| {
                    let t = a["title"].as_str().unwrap_or_default().to_lowercase();
                    let ar = a["artist"]["name"].as_str().unwrap_or_default().to_lowercase();
                    (t == target_alb_lc || t.contains(&target_alb_lc))
                        && (target_art_lc.is_empty()
                            || ar.contains(&target_art_lc)
                            || target_art_lc.contains(&ar))
                })
                .or_else(|| {
                    items.iter().find(|a| {
                        let ar = a["artist"]["name"].as_str().unwrap_or_default().to_lowercase();
                        !target_art_lc.is_empty()
                            && (ar.contains(&target_art_lc) || target_art_lc.contains(&ar))
                    })
                });
            if let Some(a) = best {
                if let Some(aid) = a["id"].as_u64() {
                    chosen_id = Some(aid);
                    chosen_name = a["title"].as_str().unwrap_or(clean_alb).to_string();
                    chosen_artist = a["artist"]["name"]
                        .as_str()
                        .unwrap_or(&chosen_artist)
                        .to_string();
                    chosen_cover = a["cover_xl"]
                        .as_str()
                        .or_else(|| a["cover_big"].as_str())
                        .or_else(|| a["cover_medium"].as_str())
                        .unwrap_or_default()
                        .to_string();
                    chosen_type = match a["record_type"].as_str().unwrap_or("album") {
                        "single" => "Сингл",
                        "ep" => "EP",
                        "compile" => "Сборник",
                        _ => "Альбом",
                    }
                    .to_string();
                }
            }
        }
    }

    // 2. Фолбэк для синглов/треков: ищем сам трек и берём его `album.id`
    if chosen_id.is_none() && (!clean_tr.is_empty() || !clean_alb.is_empty()) {
        let q = if !clean_tr.is_empty() {
            format!("{prim_artist} {clean_tr}")
        } else {
            format!("{prim_artist} {clean_alb}")
        };
        let url = format!(
            "https://api.deezer.com/search/track?q={}&limit=5",
            urlencoding::encode(q.trim())
        );
        if let Some(items) = get_json(&url)
            .await
            .and_then(|j| j["data"].as_array().cloned())
        {
            let target_art_lc = prim_artist.to_lowercase();
            let best_tr = items
                .iter()
                .find(|t| {
                    let ar = t["artist"]["name"].as_str().unwrap_or_default().to_lowercase();
                    target_art_lc.is_empty()
                        || ar.contains(&target_art_lc)
                        || target_art_lc.contains(&ar)
                })
                .or_else(|| items.first());
            if let Some(t) = best_tr {
                if let Some(aid) = t["album"]["id"].as_u64() {
                    chosen_id = Some(aid);
                    chosen_name = t["album"]["title"]
                        .as_str()
                        .unwrap_or(if !clean_alb.is_empty() { clean_alb } else { clean_tr })
                        .to_string();
                    chosen_artist = t["artist"]["name"]
                        .as_str()
                        .unwrap_or(&chosen_artist)
                        .to_string();
                    chosen_cover = t["album"]["cover_xl"]
                        .as_str()
                        .or_else(|| t["album"]["cover_big"].as_str())
                        .or_else(|| t["album"]["cover_medium"].as_str())
                        .unwrap_or_default()
                        .to_string();
                }
            }
        }
    }

    let Some(dz_aid) = chosen_id else {
        return Err(format!(
            "Альбом «{}» не найден.",
            if !clean_alb.is_empty() { clean_alb } else { clean_tr }
        ));
    };

    // 3. Одним запросом `/album/{id}` получаем и метаданные (год, тип, обложку), и треклист!
    let full_url = format!("https://api.deezer.com/album/{dz_aid}");
    let mut tracks = Vec::new();
    if let Some(json) = get_json(&full_url).await {
        if let Some(t) = json["title"].as_str().filter(|s| !s.is_empty()) {
            chosen_name = t.to_string();
        }
        if let Some(a) = json["artist"]["name"].as_str().filter(|s| !s.is_empty()) {
            chosen_artist = a.to_string();
        }
        if let Some(cov) = json["cover_xl"]
            .as_str()
            .or_else(|| json["cover_big"].as_str())
            .or_else(|| json["cover_medium"].as_str())
        {
            chosen_cover = cov.to_string();
        }
        if let Some(yr) = json["release_date"].as_str().and_then(|d| d.split('-').next()) {
            chosen_year = yr.to_string();
        }
        if let Some(rt) = json["record_type"].as_str() {
            chosen_type = match rt {
                "single" => "Сингл",
                "ep" => "EP",
                "compile" => "Сборник",
                _ => "Альбом",
            }
            .to_string();
        }
        if let Some(items) = json["tracks"]["data"].as_array() {
            for t in items {
                let Some(tid) = t["id"].as_u64() else {
                    continue;
                };
                tracks.push(Track {
                    id: format!("dz:{tid}"),
                    title: t["title"].as_str().unwrap_or("Unknown").to_string(),
                    artist: t["artist"]["name"]
                        .as_str()
                        .unwrap_or(&chosen_artist)
                        .to_string(),
                    artist_id: t["artist"]["id"]
                        .as_u64()
                        .map(|n| format!("dz:{n}"))
                        .unwrap_or_default(),
                    album_id: format!("dz:{dz_aid}"),
                    album_name: chosen_name.clone(),
                    cover_url: chosen_cover.clone(),
                    duration_ms: t["duration"].as_u64().unwrap_or(0) * 1000,
                });
            }
        }
    }

    if tracks.is_empty() {
        tracks = fetch_deezer_album_tracks(&format!("dz:{dz_aid}"), &chosen_name, &chosen_cover).await?;
    }
    if tracks.is_empty() {
        return Err(format!("В альбоме «{chosen_name}» не найдено треков."));
    }

    Ok((
        Album {
            id: format!("dz:{dz_aid}"),
            name: chosen_name,
            artist: chosen_artist,
            cover_url: chosen_cover,
        },
        chosen_year,
        chosen_type,
        tracks,
    ))
}

/// Нормализованный ключ названия альбома или трека для дедупликации каталога Яндекс vs Deezer.
pub fn normalize_catalog_title(title: &str) -> String {
    let cleaned = crate::lyrics::clean_track_title(title);
    let folded = cleaned.replace("и\u{0306}", "й").replace("И\u{0306}", "й");
    folded
        .to_lowercase()
        .replace('ё', "е")
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect()
}

#[derive(Clone, Debug, Default)]
pub struct DeezerArtistCatalog {
    pub name: String,
    pub image_url: String,
    pub fans_count: u64,
    pub top_tracks: Vec<ArtistTrack>,
    /// `(ArtistAlbum, release_date_iso)` — полная дата `YYYY-MM-DD` для точной сортировки от новых к старым.
    pub discography: Vec<(ArtistAlbum, String)>,
}

/// Загружает каталог исполнителя из бесплатного Deezer API:
/// `/search/artist?q=...` -> параллельно `/artist/{id}/albums?limit=50` и `/artist/{id}/top?limit=15`.
pub async fn fetch_deezer_artist_catalog(artist_name: &str) -> Option<DeezerArtistCatalog> {
    let q = primary_artist_name(artist_name);
    if q.is_empty() {
        return None;
    }
    let search_url = format!(
        "https://api.deezer.com/search/artist?q={}&limit=8",
        urlencoding::encode(&q)
    );
    let search_json = tokio::time::timeout(Duration::from_millis(3500), get_json(&search_url))
        .await
        .ok()??;
    let items = search_json["data"].as_array()?;
    let best = pick_best_deezer_artist(items, &q)?;
    let dz_id = best["id"].as_u64()?;
    let dz_name = best["name"].as_str().unwrap_or(&q).trim().to_string();
    let dz_image = best["picture_xl"]
        .as_str()
        .or_else(|| best["picture_big"].as_str())
        .or_else(|| best["picture_medium"].as_str())
        .unwrap_or_default()
        .to_string();
    let dz_fans = best["nb_fan"].as_u64().unwrap_or(0);

    let albums_url = format!("https://api.deezer.com/artist/{dz_id}/albums?limit=50");
    let top_url = format!("https://api.deezer.com/artist/{dz_id}/top?limit=15");
    let (albums_res, top_res) = tokio::join!(
        tokio::time::timeout(Duration::from_millis(3500), get_json(&albums_url)),
        tokio::time::timeout(Duration::from_millis(3500), get_json(&top_url)),
    );

    let mut discography: Vec<(ArtistAlbum, String)> = Vec::new();
    let mut seen_alb = std::collections::HashSet::new();
    if let Ok(Some(al_json)) = albums_res {
        if let Some(arr) = al_json["data"].as_array() {
            for a in arr {
                let Some(aid) = a["id"].as_u64() else {
                    continue;
                };
                let title = a["title"].as_str().unwrap_or("Альбом").trim().to_string();
                if title.is_empty() {
                    continue;
                }
                let norm = normalize_catalog_title(&title);
                if !norm.is_empty() && !seen_alb.insert(norm) {
                    continue;
                }
                let release_date = a["release_date"]
                    .as_str()
                    .unwrap_or_default()
                    .trim()
                    .to_string();
                let release_year = release_date
                    .split('-')
                    .next()
                    .unwrap_or_default()
                    .to_string();
                let record_type = match a["record_type"].as_str().unwrap_or("album") {
                    "single" => "Сингл",
                    "ep" => "EP",
                    "compile" => "Сборник",
                    _ => "Альбом",
                }
                .to_string();
                let cover_url = a["cover_xl"]
                    .as_str()
                    .or_else(|| a["cover_big"].as_str())
                    .or_else(|| a["cover_medium"].as_str())
                    .unwrap_or_default()
                    .to_string();
                discography.push((
                    ArtistAlbum {
                        album: Album {
                            id: format!("dz:{aid}"),
                            name: title,
                            artist: dz_name.clone(),
                            cover_url,
                        },
                        release_year,
                        record_type,
                    },
                    release_date,
                ));
            }
        }
    }
    discography.sort_by(|a, b| b.1.cmp(&a.1));

    let mut top_tracks: Vec<ArtistTrack> = Vec::new();
    let mut seen_tr = std::collections::HashSet::new();
    if let Ok(Some(top_json)) = top_res {
        if let Some(arr) = top_json["data"].as_array() {
            for t in arr.iter().take(15) {
                let Some(tid) = t["id"].as_u64() else {
                    continue;
                };
                let title = t["title"].as_str().unwrap_or_default().trim().to_string();
                if title.is_empty() {
                    continue;
                }
                let norm = normalize_catalog_title(&title);
                if !norm.is_empty() && !seen_tr.insert(norm) {
                    continue;
                }
                let artist = t["artist"]["name"]
                    .as_str()
                    .unwrap_or(&dz_name)
                    .to_string();
                let album_id = t["album"]["id"]
                    .as_u64()
                    .map(|n| format!("dz:{n}"))
                    .unwrap_or_default();
                let album_name = t["album"]["title"]
                    .as_str()
                    .unwrap_or_default()
                    .to_string();
                let cover_url = t["album"]["cover_xl"]
                    .as_str()
                    .or_else(|| t["album"]["cover_big"].as_str())
                    .or_else(|| t["album"]["cover_medium"].as_str())
                    .unwrap_or_default()
                    .to_string();
                top_tracks.push(ArtistTrack {
                    track: Track {
                        id: format!("dz:{tid}"),
                        title,
                        artist,
                        artist_id: format!("dz:{dz_id}"),
                        album_id,
                        album_name,
                        cover_url,
                        duration_ms: t["duration"].as_u64().unwrap_or(0) * 1000,
                    },
                    play_count: 0,
                    explicit: t["explicit_lyrics"].as_bool().unwrap_or(false),
                });
            }
        }
    }

    Some(DeezerArtistCatalog {
        name: dz_name,
        image_url: dz_image,
        fans_count: dz_fans,
        top_tracks,
        discography,
    })
}

/// Быстрое дополнение поиска в режиме Яндекс Музыки через `https://api.deezer.com/search?q={query}&limit=15` (таймаут 3с).
pub async fn search_deezer_yandex_supplement(query: &str) -> PublicSearchCatalog {
    let q = query.trim();
    if q.is_empty() {
        return PublicSearchCatalog::default();
    }
    let url = format!(
        "https://api.deezer.com/search?q={}&limit=15",
        urlencoding::encode(q)
    );
    let Ok(Some(json)) = tokio::time::timeout(Duration::from_secs(3), get_json(&url)).await else {
        return PublicSearchCatalog::default();
    };
    let Some(items) = json["data"].as_array() else {
        return PublicSearchCatalog::default();
    };

    let mut tracks = Vec::new();
    let mut albums = Vec::new();
    let mut artists = Vec::new();
    let mut seen_alb_ids = std::collections::HashSet::new();
    let mut seen_art_names = std::collections::HashSet::new();

    for t in items {
        let Some(tid) = t["id"].as_u64() else {
            continue;
        };
        let title = t["title"].as_str().unwrap_or("Unknown").trim().to_string();
        let art_name = t["artist"]["name"]
            .as_str()
            .unwrap_or("Unknown")
            .trim()
            .to_string();
        let art_id = t["artist"]["id"]
            .as_u64()
            .map(|n| format!("dz:{n}"))
            .unwrap_or_default();
        let alb_num = t["album"]["id"].as_u64();
        let alb_id = alb_num.map(|n| format!("dz:{n}")).unwrap_or_default();
        let alb_title = t["album"]["title"]
            .as_str()
            .unwrap_or_default()
            .trim()
            .to_string();
        let cover_url = t["album"]["cover_xl"]
            .as_str()
            .or_else(|| t["album"]["cover_big"].as_str())
            .or_else(|| t["album"]["cover_medium"].as_str())
            .unwrap_or_default()
            .to_string();

        tracks.push(Track {
            id: format!("dz:{tid}"),
            title,
            artist: art_name.clone(),
            artist_id: art_id,
            album_id: alb_id.clone(),
            album_name: alb_title.clone(),
            cover_url: cover_url.clone(),
            duration_ms: t["duration"].as_u64().unwrap_or(0) * 1000,
        });

        if let Some(aid) = alb_num {
            if !alb_title.is_empty() && seen_alb_ids.insert(aid) {
                albums.push(ArtistAlbum {
                    album: Album {
                        id: format!("dz:{aid}"),
                        name: alb_title,
                        artist: art_name.clone(),
                        cover_url,
                    },
                    release_year: String::new(),
                    record_type: "Релиз".to_string(),
                });
            }
        }

        let art_key = normalize_artist_key(&art_name);
        if !art_key.is_empty() && seen_art_names.insert(art_key) {
            let pic = t["artist"]["picture_xl"]
                .as_str()
                .or_else(|| t["artist"]["picture_big"].as_str())
                .or_else(|| t["artist"]["picture_medium"].as_str())
                .unwrap_or_default()
                .to_string();
            artists.push(RelatedArtist {
                name: art_name,
                spotify_id: None,
                image_url: pic,
                fans_count: 0,
            });
        }
    }

    PublicSearchCatalog {
        tracks,
        artists,
        albums,
        playlists: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::{
        artist_names_match, artist_names_match_profile, format_count, is_valid_spotify_id,
        parse_monthly_listeners_from_html, parse_spotify_bio, parse_spotify_top_tracks,
        pick_best_deezer_artist, primary_artist_name,
    };

    #[test]
    fn formats_spotify_listener_counts() {
        assert_eq!(format_count(0), "0");
        assert_eq!(format_count(950), "950");
        assert_eq!(format_count(14050), "14 050");
        assert_eq!(format_count(9384847), "9 384 847");
    }

    #[test]
    fn extracts_primary_artist() {
        assert_eq!(primary_artist_name("MiyaGi & Endspiel, Rem Digga"), "MiyaGi");
        assert_eq!(primary_artist_name("YASMI"), "YASMI");
    }

    #[test]
    fn rejects_yasmine_for_yasmi_and_accepts_case_variants() {
        assert!(artist_names_match("YASMI", "Yasmi"));
        assert!(artist_names_match("YASMI", "yasmi"));
        assert!(artist_names_match("Скриптонит", "Skriptonit"));
        assert!(!artist_names_match("Yasmine", "YASMI"));
        assert!(!artist_names_match("Yasmine Hamdan", "YASMI"));
        assert!(!artist_names_match_profile("Yasmine", "YASMI"));
        assert!(!artist_names_match_profile("Yasmine Hamdan", "YASMI"));
        assert!(artist_names_match_profile("Miyagi & Andy Panda", "Miyagi"));
    }

    #[test]
    fn picks_exact_deezer_artist_over_more_popular_prefix_collision() {
        let items = vec![
            serde_json::json!({ "id": 1632428, "name": "Yasmine", "nb_fan": 459833 }),
            serde_json::json!({ "id": 123539182, "name": "Yasmi", "nb_fan": 54 }),
            serde_json::json!({ "id": 106670252, "name": "YASMI", "nb_fan": 336 }),
        ];
        let best = pick_best_deezer_artist(&items, "YASMI").expect("must pick YASMI");
        assert_eq!(best["id"].as_u64(), Some(106670252));

        let only_wrong = vec![
            serde_json::json!({ "id": 1632428, "name": "Yasmine", "nb_fan": 459833 }),
            serde_json::json!({ "id": 9999, "name": "Yasmine Hamdan", "nb_fan": 31798 }),
        ];
        assert!(pick_best_deezer_artist(&only_wrong, "YASMI").is_none());
    }

    #[test]
    fn validates_spotify_ids() {
        assert!(is_valid_spotify_id("6hN9F0iuULZYWXppob22Aj"));
        assert!(!is_valid_spotify_id("dz:12345"));
        assert!(!is_valid_spotify_id(""));
    }

    #[test]
    fn parses_exact_and_compact_spotify_monthly_listeners() {
        let exact_html = r#"<meta property="og:description" content="Artist · 9.4M monthly listeners."/><div>9,384,847 monthly listeners</div>"#;
        assert_eq!(parse_monthly_listeners_from_html(exact_html), 9_384_847);

        let compact_html = r#"<meta property="og:description" content="Artist · 1.8M monthly listeners."/>"#;
        assert_eq!(parse_monthly_listeners_from_html(compact_html), 1_800_000);
    }

    #[test]
    fn parses_spotify_ssr_top_tracks_with_play_counts() {
        let sample = r#"<img src="https://i.scdn.co/image/ab67616d000048510143f3a3fdce907232ec9f94"/><p id="listrow-title-track-spotify:track:5Y8Rj0s6wuM5DlQdllYiWl-0"><span>Don&#x27;t You (Forget About Me)</span></p><div><span data-encore-id="text">1,352,237,945</span></div>"#;
        let tracks = parse_spotify_top_tracks(sample, "Simple Minds", "6hN9F0iuULZYWXppob22Aj", "");
        assert_eq!(tracks.len(), 1);
        assert_eq!(tracks[0].track.title, "Don't You (Forget About Me)");
        assert_eq!(tracks[0].play_count, 1_352_237_945);
        assert_eq!(
            tracks[0].track.cover_url,
            "https://i.scdn.co/image/ab67616d000048510143f3a3fdce907232ec9f94"
        );
    }

    #[test]
    fn cyrillic_html_slicing_never_panics_on_utf8_boundaries() {
        // Симулируем длинный кириллический HTML (> 1500 и > 6000 байт), как на странице YASMI
        let cyr_pad = "Я".repeat(1200);
        let bio_html = format!(
            r#"<div data-testid="expandable-description"><span>YASMI — российский хип-хоп исполнитель. {cyr_pad}</span></div>"#
        );
        let bio = parse_spotify_bio(&bio_html);
        assert!(bio.contains("YASMI"));

        let track_html = format!(
            r#"{cyr_pad}<img src="https://i.scdn.co/image/ab67616d000048511234"/><p id="listrow-title-track-spotify:track:1234567890123456789012-0"><span>Давай заново 2</span></p><div><span>Explicit</span><span data-encore-id="text">4,812,300</span></div>{cyr_pad}"#
        );
        let tracks = parse_spotify_top_tracks(&track_html, "YASMI", "1234567890123456789012", "");
        assert_eq!(tracks.len(), 1);
        assert_eq!(tracks[0].track.title, "Давай заново 2");
        assert_eq!(tracks[0].play_count, 4_812_300);
        assert!(tracks[0].explicit);
    }

    #[tokio::test]
    #[ignore]
    async fn live_yasmi_profile_loads_fast_and_caches() {
        let t0 = std::time::Instant::now();
        let prof = super::fetch_artist_profile_with_session("YASMI", None, None)
            .await
            .expect("YASMI profile must load");
        let first_ms = t0.elapsed().as_millis();
        assert_eq!(prof.name.to_uppercase(), "YASMI");
        assert!(!prof.top_tracks.is_empty());
        assert!(!prof.discography.is_empty());

        let t1 = std::time::Instant::now();
        let cached = super::fetch_artist_profile_with_session("YASMI", None, None)
            .await
            .expect("Cached YASMI profile must load");
        let cached_ms = t1.elapsed().as_millis();
        assert_eq!(cached.name, prof.name);
        println!(
            "LIVE YASMI OK: first={}ms, cached={}ms, tracks={}, disco={}",
            first_ms,
            cached_ms,
            prof.top_tracks.len(),
            prof.discography.len()
        );
    }

    #[tokio::test]
    #[ignore]
    async fn live_album_from_track_loads_fast() {
        for (artist, album_name, track_title) in [
            ("The Weeknd", "After Hours", "Blinding Lights"),
            ("Santiz", "52 Герца", "Забытый бала"),
            ("Big Baby Tape", "", "Gimme The Loot"),
        ] {
            let t0 = std::time::Instant::now();
            let (alb, yr, rt, tracks) =
                super::find_and_fetch_deezer_album(artist, album_name, track_title)
                    .await
                    .expect("album from track must resolve");
            let ms = t0.elapsed().as_millis();
            assert!(!tracks.is_empty(), "album tracks must not be empty");
            let prim_lc = super::primary_artist_name(artist).to_lowercase();
            assert!(
                alb.artist.to_lowercase().contains(&prim_lc),
                "expected album by {}, got \"{}\" by {}",
                artist,
                alb.name,
                alb.artist
            );
            println!(
                "LIVE ALBUM OK ({ms}ms): \"{}\" by {} [{} • {}] -> {} tracks (id={})",
                alb.name,
                alb.artist,
                yr,
                rt,
                tracks.len(),
                alb.id
            );
        }
    }
}
