//! Модульный резолвер видеопотоков для вкладки «Кино» (`src/cinema/resolver.rs`).
//!
//! Цепочка провайдеров:
//! 1. Пользовательский / self-hosted JSON-провайдер (`cinema_provider_url` в Настройках):
//!    возвращает прямые потоки `.m3u8` / `.mp4` (4K / 1080p / 720p), аудиодорожки/озвучки и субтитры `.vtt`,
//!    каждый из которых проксируется через локальный HTTP-прокси `127.0.0.1/stream` с нужными `Referer`/`User-Agent`
//!    и честным `206 Partial Content`.
//! 2. Официальный HD-трейлер MP4 (через TMDB YouTube key / встроенный видеорезолвер, проксируемый через `127.0.0.1/stream`).
//! 3. Прямая ссылка пользователя (`.m3u8` / `.mp4`) через локальный прокси с `Referer` и `206 Partial Content`.

use crate::audio_source;
use crate::auth::WEB_UA;
use crate::cinema::CinemaMediaType;
use serde::{Deserialize, Serialize};
use std::time::Duration;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CinemaResolveRequest {
    pub tmdb_id: u64,
    pub imdb_id: Option<String>,
    pub title: String,
    pub original_title: String,
    pub year: String,
    pub media_type: CinemaMediaType,
    pub season: Option<u32>,
    pub episode: Option<u32>,
    pub trailer_youtube_key: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CinemaStreamVariant {
    pub label: String,
    pub url: String,
    pub is_hls: bool,
    pub height: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CinemaAudioTrack {
    pub label: String,
    pub lang: String,
    pub url: String,
    pub is_hls: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CinemaSubtitleTrack {
    pub label: String,
    pub lang: String,
    pub url: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ResolvedCinemaStream {
    pub primary_url: String,
    pub is_hls: bool,
    pub source_label: String,
    pub is_trailer: bool,
    pub variants: Vec<CinemaStreamVariant>,
    pub audio_tracks: Vec<CinemaAudioTrack>,
    pub subtitles: Vec<CinemaSubtitleTrack>,
}

#[derive(Deserialize)]
struct ProviderJsonResponse {
    #[serde(default)]
    stream_url: Option<String>,
    #[serde(default)]
    url: Option<String>,
    #[serde(default)]
    source: Option<String>,
    #[serde(default)]
    referer: Option<String>,
    #[serde(default)]
    user_agent: Option<String>,
    #[serde(default)]
    variants: Vec<ProviderVariant>,
    #[serde(default)]
    audio_tracks: Vec<ProviderAudioTrack>,
    #[serde(default)]
    subtitles: Vec<ProviderSubtitle>,
}

#[derive(Deserialize)]
struct ProviderVariant {
    #[serde(default)]
    label: String,
    url: String,
    #[serde(default)]
    is_hls: Option<bool>,
    #[serde(default)]
    height: u32,
}

#[derive(Deserialize)]
struct ProviderAudioTrack {
    #[serde(default)]
    label: String,
    #[serde(default)]
    lang: String,
    url: String,
    #[serde(default)]
    is_hls: Option<bool>,
}

#[derive(Deserialize)]
struct ProviderSubtitle {
    #[serde(default)]
    label: String,
    #[serde(default)]
    lang: String,
    url: String,
}

fn looks_like_hls(url: &str, hint: Option<bool>) -> bool {
    hint.unwrap_or_else(|| url.to_ascii_lowercase().contains(".m3u8"))
}

/// Проксирует прямую ссылку пользователя (`.m3u8` HLS или `.mp4`) через локальный `127.0.0.1/stream`
/// с `206 Partial Content`, CORS-заголовками и опциональным `Referer`.
pub async fn proxy_direct_cinema_url(
    raw_url: &str,
    referer: Option<String>,
) -> Result<ResolvedCinemaStream, String> {
    let trimmed = raw_url.trim();
    if !(trimmed.starts_with("http://") || trimmed.starts_with("https://")) {
        return Err("Укажи корректную ссылку http:// или https:// (.m3u8 или .mp4)".to_string());
    }
    let is_hls = looks_like_hls(trimmed, None);
    let proxied = audio_source::register_cinema_proxy_stream(
        trimmed.to_string(),
        WEB_UA.to_string(),
        referer,
        is_hls,
    )
    .await
    .ok_or_else(|| "Не удалось зарегистрировать поток в локальном прокси".to_string())?;
    let label = if is_hls { "Авто (HLS)" } else { "Прямой MP4" };
    Ok(ResolvedCinemaStream {
        primary_url: proxied.clone(),
        is_hls,
        source_label: format!("Локальный прокси • {label}"),
        is_trailer: false,
        variants: vec![CinemaStreamVariant {
            label: label.to_string(),
            url: proxied,
            is_hls,
            height: 1080,
        }],
        audio_tracks: Vec::new(),
        subtitles: Vec::new(),
    })
}

async fn resolve_via_custom_provider(
    req: &CinemaResolveRequest,
    provider_url: &str,
) -> Option<ResolvedCinemaStream> {
    let base = provider_url.trim();
    if !(base.starts_with("http://") || base.starts_with("https://")) {
        return None;
    }
    let sep = if base.contains('?') { '&' } else { '?' };
    let mut url = format!(
        "{base}{sep}tmdb_id={}&type={}&title={}&year={}",
        req.tmdb_id,
        req.media_type.as_str(),
        urlencoding::encode(&req.title),
        urlencoding::encode(&req.year),
    );
    if let Some(ref imdb) = req.imdb_id {
        url.push_str(&format!("&imdb_id={}", urlencoding::encode(imdb)));
    }
    if let Some(s) = req.season {
        url.push_str(&format!("&season={s}"));
    }
    if let Some(e) = req.episode {
        url.push_str(&format!("&episode={e}"));
    }

    let resp = tokio::time::timeout(
        Duration::from_secs(10),
        crate::http_client::fast_search_client()
            .get(&url)
            .header("User-Agent", WEB_UA)
            .send(),
    )
    .await
    .ok()?
    .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let parsed: ProviderJsonResponse = resp.json().await.ok()?;
    let ua = parsed
        .user_agent
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| WEB_UA.to_string());
    let referer = parsed.referer.filter(|s| !s.trim().is_empty());

    let mut variants = Vec::new();
    for v in parsed.variants {
        if v.url.trim().is_empty() {
            continue;
        }
        let hls = looks_like_hls(&v.url, v.is_hls);
        if let Some(proxied) =
            audio_source::register_cinema_proxy_stream(v.url, ua.clone(), referer.clone(), hls)
                .await
        {
            let label = if v.label.trim().is_empty() {
                if v.height > 0 {
                    format!("{}p", v.height)
                } else if hls {
                    "Авто".to_string()
                } else {
                    "MP4".to_string()
                }
            } else {
                v.label
            };
            variants.push(CinemaStreamVariant {
                label,
                url: proxied,
                is_hls: hls,
                height: v.height,
            });
        }
    }

    let primary_raw = parsed.stream_url.or(parsed.url);
    let (primary_url, is_hls) = if let Some(raw) = primary_raw.filter(|s| !s.trim().is_empty()) {
        let hls = looks_like_hls(&raw, None);
        let proxied =
            audio_source::register_cinema_proxy_stream(raw, ua.clone(), referer.clone(), hls)
                .await?;
        if variants.is_empty() {
            variants.push(CinemaStreamVariant {
                label: if hls { "Авто".to_string() } else { "HD".to_string() },
                url: proxied.clone(),
                is_hls: hls,
                height: 1080,
            });
        }
        (proxied, hls)
    } else if let Some(first) = variants.first() {
        (first.url.clone(), first.is_hls)
    } else {
        return None;
    };

    let mut audio_tracks = Vec::new();
    for a in parsed.audio_tracks {
        if a.url.trim().is_empty() {
            continue;
        }
        let hls = looks_like_hls(&a.url, a.is_hls);
        if let Some(proxied) =
            audio_source::register_cinema_proxy_stream(a.url, ua.clone(), referer.clone(), hls)
                .await
        {
            audio_tracks.push(CinemaAudioTrack {
                label: if a.label.trim().is_empty() {
                    a.lang.clone()
                } else {
                    a.label
                },
                lang: a.lang,
                url: proxied,
                is_hls: hls,
            });
        }
    }

    let mut subtitles = Vec::new();
    for s in parsed.subtitles {
        if s.url.trim().is_empty() {
            continue;
        }
        if let Some(proxied) =
            audio_source::register_cinema_proxy_stream(s.url, ua.clone(), referer.clone(), false)
                .await
        {
            subtitles.push(CinemaSubtitleTrack {
                label: if s.label.trim().is_empty() {
                    s.lang.clone()
                } else {
                    s.label
                },
                lang: s.lang,
                url: proxied,
            });
        }
    }

    Some(ResolvedCinemaStream {
        primary_url,
        is_hls,
        source_label: parsed
            .source
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "Пользовательский провайдер".to_string()),
        is_trailer: false,
        variants,
        audio_tracks,
        subtitles,
    })
}

async fn resolve_official_trailer(req: &CinemaResolveRequest) -> Option<ResolvedCinemaStream> {
    let query_title = if !req.original_title.trim().is_empty() {
        req.original_title.trim()
    } else {
        req.title.trim()
    };
    let search_q = if req.year.is_empty() {
        format!("{query_title} official trailer")
    } else {
        format!("{query_title} {} official trailer", req.year)
    };
    let id_hint = format!(
        "cinema_{}_{}",
        req.media_type.as_str(),
        req.tmdb_id
    );
    let mv = audio_source::resolve_music_video(&id_hint, "Netflix", &search_q, 150_000).await?;
    let stream_url = mv.stream_url.filter(|s| !s.trim().is_empty())?;
    let is_hls = stream_url.to_ascii_lowercase().contains(".m3u8");
    Some(ResolvedCinemaStream {
        primary_url: stream_url.clone(),
        is_hls,
        source_label: format!("Официальный HD-трейлер • {}", mv.channel),
        is_trailer: true,
        variants: vec![CinemaStreamVariant {
            label: "HD Трейлер (MP4)".to_string(),
            url: stream_url,
            is_hls,
            height: 720,
        }],
        audio_tracks: vec![CinemaAudioTrack {
            label: "Оригинал".to_string(),
            lang: "en".to_string(),
            url: String::new(),
            is_hls: false,
        }],
        subtitles: Vec::new(),
    })
}

/// Главная точка входа модульного резолвера:
/// 1) сначала опрашивает настроенный пользователем JSON-провайдер (`cinema_provider_url`);
/// 2) если он не задан или не ответил — возвращает официальный HD-трейлер MP4 через `127.0.0.1/stream`.
pub async fn resolve_cinema_stream(
    req: CinemaResolveRequest,
    custom_provider_url: &str,
) -> Result<ResolvedCinemaStream, String> {
    if !custom_provider_url.trim().is_empty() {
        if let Some(resolved) = resolve_via_custom_provider(&req, custom_provider_url).await {
            return Ok(resolved);
        }
    }
    if let Some(trailer) = resolve_official_trailer(&req).await {
        return Ok(trailer);
    }
    Err("Не удалось получить видеопоток. Укажи свой JSON-провайдер в Настройках или вставь прямую .m3u8/.mp4 ссылку.".to_string())
}

#[cfg(test)]
mod tests {
    use super::looks_like_hls;

    #[test]
    fn detects_hls_urls_and_overrides() {
        assert!(looks_like_hls("https://cdn.example.com/index.m3u8?k=1", None));
        assert!(!looks_like_hls("https://cdn.example.com/video.mp4", None));
        assert!(looks_like_hls("https://cdn.example.com/stream", Some(true)));
    }

    #[test]
    fn hls_manifest_rewriter_proxies_relative_variants_and_segments() {
        let sample = "#EXTM3U\n#EXT-X-VERSION:3\n#EXT-X-STREAM-INF:BANDWIDTH=2800000,RESOLUTION=1920x1080\n1080p/index.m3u8\n#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"a1\",NAME=\"Russian\",URI=\"/audio/ru.m3u8\"\nseg001.ts\n";
        let out = crate::audio_source::rewrite_hls_manifest_text(
            sample,
            "https://cdn.example.com/movies/42/master.m3u8?token=abc",
            |abs, is_m3u8| {
                if is_m3u8 {
                    format!("http://127.0.0.1:9999/stream.m3u8?u={abs}")
                } else {
                    format!("http://127.0.0.1:9999/stream?u={abs}")
                }
            },
        );
        assert!(out.contains("http://127.0.0.1:9999/stream.m3u8?u=https://cdn.example.com/movies/42/1080p/index.m3u8"));
        assert!(out.contains("URI=\"http://127.0.0.1:9999/stream.m3u8?u=https://cdn.example.com/audio/ru.m3u8\""));
        assert!(out.contains("http://127.0.0.1:9999/stream?u=https://cdn.example.com/movies/42/seg001.ts"));
    }
}
