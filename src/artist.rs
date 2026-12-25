use crate::auth::WEB_UA;
use crate::spotify::{Album, Track};
use regex::Regex;
use std::collections::HashMap;
use std::sync::OnceLock;
use std::time::Duration;
use tokio::sync::RwLock;

#[derive(Clone, Debug, PartialEq)]
pub struct ArtistTrack {
    pub track: Track,
    pub play_count: u64,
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
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .user_agent(WEB_UA)
            .connect_timeout(Duration::from_secs(6))
            .timeout(Duration::from_secs(12))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new())
    })
}

fn ssr_client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .user_agent("curl/8.5.0")
            .connect_timeout(Duration::from_secs(6))
            .timeout(Duration::from_secs(12))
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
    // 1. Точное число: "9,384,847 monthly listeners" или "452 120 monthly listeners"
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

    // 2. Простое целое без разделителей: "85420 monthly listeners"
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

    // 3. Компактный формат в og:description: "9.4M monthly listeners", "842.1K monthly listeners"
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
    let slice = &html[pos..html.len().min(pos + 6000)];
    static RE_SPAN: OnceLock<Regex> = OnceLock::new();
    let re = RE_SPAN.get_or_init(|| Regex::new(r#"(?s)<span[^>]*>(.*?)</span>"#).unwrap());
    let mut best = String::new();
    for cap in re.captures_iter(slice) {
        static RE_TAGS: OnceLock<Regex> = OnceLock::new();
        let re_tags = RE_TAGS.get_or_init(|| Regex::new(r"<[^>]+>").unwrap());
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
        let m = cap.get(0).unwrap();
        let track_id = cap[1].to_string();
        let title = decode_html_entities(&cap[2]).trim().to_string();
        let digits: String = cap[3].chars().filter(|c| c.is_ascii_digit()).collect();
        let play_count = digits.parse::<u64>().unwrap_or(0);

        // Ищем ближайшую обложку трека в пределах 1500 байт до заголовка
        let start = m.start().saturating_sub(1500);
        let before = &html[start..m.start()];
        let cover_url = re_img
            .captures_iter(before)
            .last()
            .map(|c| c[1].to_string())
            .unwrap_or_else(|| fallback_cover.to_string());

        out.push(ArtistTrack {
            track: Track {
                id: track_id,
                title,
                artist: artist_name.to_string(),
                artist_id: spotify_artist_id.to_string(),
                album_name: String::new(),
                cover_url,
                duration_ms: 0,
            },
            play_count,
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
    let parsed = match ssr_client()
        .get(&url)
        .header("Accept-Language", "en-US,en;q=0.9")
        .send()
        .await
    {
        Ok(resp) if resp.status().is_success() => resp
            .text()
            .await
            .ok()
            .and_then(|html| parse_spotify_artist_html(&html, spotify_id)),
        _ => None,
    };

    spotify_public_cache()
        .write()
        .await
        .insert(spotify_id.to_string(), parsed.clone());
    parsed
}

async fn get_json(url: &str) -> Option<serde_json::Value> {
    let resp = http_client().get(url).send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    resp.json::<serde_json::Value>().await.ok()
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
        "https://api.deezer.com/search/artist?q={}&limit=1",
        urlencoding::encode(&name_q)
    );
    let sp_fut = async {
        match sp_id {
            Some(id) => fetch_spotify_artist_public(id).await,
            None => None,
        }
    };
    let (sp_opt, dz_opt) = tokio::join!(sp_fut, get_json(&dz_url));

    let dz_a = dz_opt
        .as_ref()
        .and_then(|j| j["data"].as_array())
        .and_then(|arr| arr.first());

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

pub async fn fetch_artist_profile(
    raw_artist: &str,
    spotify_artist_id: Option<&str>,
) -> Result<ArtistProfile, String> {
    let name_q = primary_artist_name(raw_artist);
    if name_q.is_empty() {
        return Err("Пустое имя исполнителя.".into());
    }
    let sp_id = spotify_artist_id.filter(|id| is_valid_spotify_id(id));
    let cache_key = format!("{}|{}", name_q.to_lowercase(), sp_id.unwrap_or(""));
    if let Some(cached) = profile_cache().read().await.get(&cache_key).cloned() {
        return Ok(cached);
    }

    let search_url = format!(
        "https://api.deezer.com/search/artist?q={}&limit=1",
        urlencoding::encode(&name_q)
    );
    let sp_fut = async {
        match sp_id {
            Some(id) => fetch_spotify_artist_public(id).await,
            None => None,
        }
    };
    let (sp_opt, search_json) = tokio::join!(sp_fut, get_json(&search_url));

    let artist_obj = search_json
        .as_ref()
        .and_then(|j| j["data"].as_array())
        .and_then(|arr| arr.first());

    if sp_opt.is_none() && artist_obj.is_none() {
        return Err(format!("Исполнитель «{name_q}» не найден."));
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
            let alb_url = format!("https://api.deezer.com/artist/{dz_id}/albums?limit=16");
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
                    let album_name = t["album"]["title"].as_str().unwrap_or_default().to_string();
                    let cover_url = t["album"]["cover_xl"]
                        .as_str()
                        .or_else(|| t["album"]["cover_big"].as_str())
                        .or_else(|| t["album"]["cover_medium"].as_str())
                        .unwrap_or(&dz_image)
                        .to_string();
                    let duration_ms = t["duration"].as_u64().unwrap_or(0) * 1000;
                    let play_count = t["rank"].as_u64().unwrap_or(0);

                    dz_top_tracks.push(ArtistTrack {
                        track: Track {
                            id,
                            title,
                            artist: artist_str,
                            artist_id: sp_id
                                .map(str::to_string)
                                .unwrap_or_else(|| format!("dz:{dz_id}")),
                            album_name,
                            cover_url,
                            duration_ms,
                        },
                        play_count,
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

    // Объединяем данные: если есть настоящие данные Spotify (слушатели в месяц + реальные прослушивания),
    // отдаём приоритет им, а длительности/дискографию дополняем из Deezer!
    let (artist_name, image_url, fans_count, listeners_label, bio, verified, top_tracks) =
        if let Some(sp) = sp_opt {
            let final_name = if !sp.name.is_empty() { sp.name } else { dz_name };
            let final_img = if !sp.image_url.is_empty() {
                sp.image_url
            } else {
                dz_image
            };
            let (final_fans, final_label) = if sp.monthly_listeners > 0 {
                (sp.monthly_listeners, "слушателей в месяц".to_string())
            } else {
                (dz_fans, "подписчиков (Deezer)".to_string())
            };

            let merged_tracks = if !sp.top_tracks.is_empty() {
                let mut dz_dur_by_title: HashMap<String, (u64, String)> = HashMap::new();
                for dt in &dz_top_tracks {
                    dz_dur_by_title.insert(
                        dt.track.title.to_lowercase(),
                        (dt.track.duration_ms, dt.track.album_name.clone()),
                    );
                }
                let mut merged: Vec<ArtistTrack> = sp
                    .top_tracks
                    .into_iter()
                    .map(|mut st| {
                        if let Some((dur, alb)) = dz_dur_by_title.get(&st.track.title.to_lowercase()) {
                            st.track.duration_ms = *dur;
                            if st.track.album_name.is_empty() {
                                st.track.album_name = alb.clone();
                            }
                        }
                        if st.track.artist.is_empty() {
                            st.track.artist = final_name.clone();
                        }
                        st
                    })
                    .collect();
                // Если Spotify SSR вернул 5 треков, дополняем до 10 уникальными из Deezer
                for dt in dz_top_tracks {
                    if merged.len() >= 10 {
                        break;
                    }
                    let exists = merged
                        .iter()
                        .any(|m| m.track.title.eq_ignore_ascii_case(&dt.track.title));
                    if !exists {
                        merged.push(dt);
                    }
                }
                merged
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
            (
                dz_name,
                dz_image,
                dz_fans,
                "подписчиков (Deezer)".to_string(),
                String::new(),
                dz_fans >= 1000,
                dz_top_tracks,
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

    summary_cache().write().await.insert(
        cache_key.clone(),
        ArtistSummary {
            name: artist_name,
            image_url,
            fans_count,
            listeners_label,
            bio,
            albums_count,
        },
    );
    profile_cache().write().await.insert(cache_key, profile.clone());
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
    }
}

/// Ищет первый подходящий альбом по названию и имени исполнителя (для перехода к альбому из меню трека)
pub async fn find_album_for_track(artist: &str, album_name: &str) -> Option<ArtistAlbum> {
    let q = if album_name.trim().is_empty() {
        primary_artist_name(artist)
    } else {
        format!("{} {}", primary_artist_name(artist), album_name.trim())
    };
    let cat = search_public_catalog(&q).await;
    cat.albums.into_iter().next()
}

#[cfg(test)]
mod tests {
    use super::{
        format_count, is_valid_spotify_id, parse_monthly_listeners_from_html,
        parse_spotify_top_tracks, primary_artist_name,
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
        assert_eq!(primary_artist_name("Santiz"), "Santiz");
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
}
