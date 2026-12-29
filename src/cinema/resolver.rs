//! Модульный резолвер видеопотоков для вкладки «Кино» (`src/cinema/resolver.rs`).
//!
//! Возможности:
//! - Приоритет русскоязычных озвучек (`translations: Vec<CinemaTranslation>`, автовыбор RU -> фолбэк оригинал + авто-RU субтитры `.vtt`).
//! - Полная поддержка нескольких качеств на каждую озвучку (`4K` / `2160p` / `1080p Ultra` / `1080p` / `720p` / `480p` / `Авто`),
//!   включая серверный разбор master `.m3u8` (`#EXT-X-STREAM-INF`) для работы селектора качества на iOS.
//! - Поддержка пользовательского JSON-провайдера (`cinema_provider_url` в Настройках с передачей `kp_id`, `imdb_id`, `tmdb_id`,
//!   русского названия и года), прямых `.m3u8`/`.mp4` ссылок и официальных HD-трейлеров со звуком (русский дубляж + оригинал).

use crate::audio_source;
use crate::auth::WEB_UA;
use crate::cinema::CinemaMediaType;
use reqwest::header::{ACCEPT_ENCODING, REFERER, USER_AGENT};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::time::Duration;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CinemaResolveRequest {
    pub tmdb_id: u64,
    pub imdb_id: Option<String>,
    pub kp_id: Option<String>,
    pub title: String,
    pub original_title: String,
    pub year: String,
    pub media_type: CinemaMediaType,
    pub season: Option<u32>,
    pub episode: Option<u32>,
    pub ru_trailer_youtube_key: Option<String>,
    pub en_trailer_youtube_key: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CinemaStreamVariant {
    pub label: String,
    pub url: String,
    pub is_hls: bool,
    pub height: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CinemaTranslation {
    pub id: String,
    pub label: String,
    pub lang: String,
    pub is_russian: bool,
    pub variants: Vec<CinemaStreamVariant>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CinemaSubtitleTrack {
    pub label: String,
    pub lang: String,
    pub url: String,
    pub is_russian: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ResolvedCinemaStream {
    pub primary_url: String,
    pub is_hls: bool,
    pub source_label: String,
    pub is_trailer: bool,
    pub translations: Vec<CinemaTranslation>,
    pub default_translation_idx: usize,
    pub default_subtitle_idx: Option<usize>,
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
    translations: Vec<ProviderTranslation>,
    #[serde(default)]
    variants: Vec<ProviderVariant>,
    #[serde(default)]
    audio_tracks: Vec<ProviderAudioTrack>,
    #[serde(default)]
    subtitles: Vec<ProviderSubtitle>,
}

#[derive(Deserialize)]
struct ProviderTranslation {
    #[serde(default)]
    id: String,
    #[serde(default)]
    label: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    studio: String,
    #[serde(default)]
    lang: String,
    #[serde(default)]
    stream_url: Option<String>,
    #[serde(default)]
    url: Option<String>,
    #[serde(default)]
    is_hls: Option<bool>,
    #[serde(default)]
    variants: Vec<ProviderVariant>,
}

#[derive(Deserialize)]
struct ProviderVariant {
    #[serde(default)]
    label: String,
    #[serde(default)]
    quality: String,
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

pub(crate) fn is_russian_lang_or_label(lang: &str, label: &str) -> bool {
    let l = lang.trim().to_ascii_lowercase();
    if l == "ru" || l.starts_with("ru-") || l.starts_with("ru_") || l == "rus" || l == "russian" {
        return true;
    }
    let lb = label.trim().to_lowercase();
    if lb.contains("рус")
        || lb.contains("дубл")
        || lb.contains("озвуч")
        || lb.contains("закадр")
        || lb.contains("многоголос")
        || lb.contains("lostfilm")
        || lb.contains("rhs")
        || lb.contains("red head sound")
        || lb.contains("hdrezka")
        || lb.contains("кубик")
        || lb.contains("колдфильм")
        || lb.contains("coldfilm")
        || lb.contains("newstudio")
        || lb.contains("baibako")
        || lb.contains("tvshows")
        || lb.contains("jaskier")
        || lb.contains("пифагор")
        || lb.contains("моcфильм")
        || lb.contains("мосфильм")
        || lb.contains("дублир")
    {
        return true;
    }
    // Если в названии студии есть кириллица и это не «Оригинал»/«Английский»
    let has_cyr = lb.chars().any(|c| ('а'..='я').contains(&c) || c == 'ё');
    has_cyr && !lb.contains("оригинал") && !lb.contains("англ") && !lb.contains("english")
}

fn parse_height_from_label(label: &str) -> u32 {
    let l = label.to_ascii_lowercase();
    if l.contains("2160") || l.contains("4k") || l.contains("uhd") {
        2160
    } else if l.contains("1440") || l.contains("2k") {
        1440
    } else if l.contains("1080") {
        1080
    } else if l.contains("720") {
        720
    } else if l.contains("480") {
        480
    } else if l.contains("360") {
        360
    } else if l.contains("240") {
        240
    } else {
        0
    }
}

fn format_quality_label(height: u32, raw_label: &str, is_hls: bool) -> String {
    let clean = raw_label.trim();
    if !clean.is_empty() {
        return clean.to_string();
    }
    if height >= 2160 {
        "2160p (4K)".to_string()
    } else if height > 0 {
        format!("{height}p")
    } else if is_hls {
        "Авто".to_string()
    } else {
        "HD".to_string()
    }
}

/// Разбирает master HLS-манифест `.m3u8` и возвращает `(label, height, absolute_sub_m3u8_url)`
/// для каждого `#EXT-X-STREAM-INF` варианта, чтобы селектор качества работал даже на iOS (без `hls.js`).
pub(crate) fn parse_hls_master_variants(manifest: &str, base_url: &str) -> Vec<(String, u32, String)> {
    let mut out: Vec<(String, u32, u64, String)> = Vec::new();
    let mut pending_res: Option<(u32, u64)> = None;

    for raw_line in manifest.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with("#EXT-X-STREAM-INF:") {
            let mut height = 0u32;
            let mut bw = 0u64;
            if let Some(res_pos) = line.find("RESOLUTION=") {
                let tail = &line[(res_pos + 11)..];
                let token = tail.split(',').next().unwrap_or("");
                if let Some((_, h_str)) = token.split_once('x').or_else(|| token.split_once('X')) {
                    height = h_str.trim().parse::<u32>().unwrap_or(0);
                }
            }
            if let Some(bw_pos) = line.find("BANDWIDTH=") {
                let tail = &line[(bw_pos + 10)..];
                let token = tail.split(',').next().unwrap_or("");
                bw = token.trim().parse::<u64>().unwrap_or(0);
            }
            pending_res = Some((height, bw));
        } else if !line.starts_with('#') {
            if let Some((height, bw)) = pending_res.take() {
                let abs = audio_source::resolve_hls_uri(base_url, line);
                let label = if height >= 2160 {
                    "2160p (4K)".to_string()
                } else if height > 0 {
                    format!("{height}p")
                } else if bw > 0 {
                    format!("{} kbps", bw / 1000)
                } else {
                    "HD".to_string()
                };
                out.push((label, height, bw, abs));
            }
        }
    }

    // Убираем дубликаты одного разрешения, оставляя максимальный битрейт, и сортируем по убыванию качества
    out.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| b.2.cmp(&a.2)));
    let mut seen_h = HashSet::new();
    let mut deduped = Vec::new();
    for (lbl, h, _bw, url) in out {
        let key = if h > 0 { h.to_string() } else { lbl.clone() };
        if seen_h.insert(key) {
            deduped.push((lbl, h, url));
        }
    }
    deduped
}

/// Если передан master HLS `.m3u8`, подтягивает и проксирует все его уровни качества (`2160p`/`1080p`/`720p`/`480p`),
/// ставя `Авто` (master `.m3u8`) первым элементом.
async fn expand_hls_master_variants(
    master_raw_url: &str,
    master_proxied_url: String,
    ua: &str,
    referer: Option<String>,
) -> Vec<CinemaStreamVariant> {
    let mut variants = vec![CinemaStreamVariant {
        label: "Авто".to_string(),
        url: master_proxied_url,
        is_hls: true,
        height: 0,
    }];

    let mut req = crate::http_client::stream_client()
        .get(master_raw_url)
        .header(USER_AGENT, ua)
        .header(ACCEPT_ENCODING, "identity");
    if let Some(ref r) = referer {
        if !r.trim().is_empty() {
            req = req.header(REFERER, r.as_str());
        }
    }
    let Ok(Ok(resp)) = tokio::time::timeout(Duration::from_secs(6), req.send()).await else {
        return variants;
    };
    if !resp.status().is_success() {
        return variants;
    }
    let final_url = resp.url().as_str().to_string();
    let Ok(Ok(text)) = tokio::time::timeout(Duration::from_secs(6), resp.text()).await else {
        return variants;
    };
    if !text.contains("#EXT-X-STREAM-INF") {
        return variants;
    }
    for (lbl, h, abs_sub) in parse_hls_master_variants(&text, &final_url) {
        if let Some(sub_proxied) =
            audio_source::register_cinema_proxy_stream(abs_sub, ua.to_string(), referer.clone(), true)
                .await
        {
            variants.push(CinemaStreamVariant {
                label: lbl,
                url: sub_proxied,
                is_hls: true,
                height: h,
            });
        }
    }
    variants
}

fn sort_variants_best_first(variants: &mut Vec<CinemaStreamVariant>) {
    // «Авто» (height == 0 && is_hls) всегда на 0-м месте, остальные — по убыванию разрешения (4K -> 1080p -> 720p -> 480p)
    variants.sort_by(|a, b| {
        let a_auto = a.is_hls && a.height == 0;
        let b_auto = b.is_hls && b.height == 0;
        match (a_auto, b_auto) {
            (true, false) => std::cmp::Ordering::Less,
            (false, true) => std::cmp::Ordering::Greater,
            _ => b.height.cmp(&a.height),
        }
    });
}

pub(crate) fn finalize_translations_and_subtitles(
    mut translations: Vec<CinemaTranslation>,
    subtitles: Vec<CinemaSubtitleTrack>,
    source_label: String,
    is_trailer: bool,
) -> Option<ResolvedCinemaStream> {
    translations.retain(|t| !t.variants.is_empty());
    if translations.is_empty() {
        return None;
    }
    for t in &mut translations {
        sort_variants_best_first(&mut t.variants);
    }
    // Строгий приоритет русскоязычных озвучек (Дубляж / Русский / Студии) перед оригиналом/английским
    translations.sort_by(|a, b| {
        let a_dub = a.is_russian && a.label.to_lowercase().contains("дубл");
        let b_dub = b.is_russian && b.label.to_lowercase().contains("дубл");
        b.is_russian
            .cmp(&a.is_russian)
            .then_with(|| b_dub.cmp(&a_dub))
    });

    let default_translation_idx = 0usize;
    let first_t = &translations[default_translation_idx];
    let first_v = &first_t.variants[0];

    // Если активная озвучка НЕ русская, автоматически включаем русские субтитры `.vtt`, если они есть
    let default_subtitle_idx = if !first_t.is_russian {
        subtitles.iter().position(|s| s.is_russian)
    } else {
        None
    };

    Some(ResolvedCinemaStream {
        primary_url: first_v.url.clone(),
        is_hls: first_v.is_hls,
        source_label,
        is_trailer,
        translations,
        default_translation_idx,
        default_subtitle_idx,
        subtitles,
    })
}

/// Проксирует прямую ссылку пользователя (`.m3u8` HLS или `.mp4`) через локальный `127.0.0.1/stream`
/// с `206 Partial Content`, CORS-заголовками, опциональным `Referer` и разбором качеств master `.m3u8`.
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
        referer.clone(),
        is_hls,
    )
    .await
    .ok_or_else(|| "Не удалось зарегистрировать поток в локальном прокси".to_string())?;

    let variants = if is_hls {
        expand_hls_master_variants(trimmed, proxied, WEB_UA, referer).await
    } else {
        vec![CinemaStreamVariant {
            label: "Прямой MP4".to_string(),
            url: proxied,
            is_hls: false,
            height: 1080,
        }]
    };
    let trans = vec![CinemaTranslation {
        id: "direct".to_string(),
        label: "Прямой поток".to_string(),
        lang: "ru".to_string(),
        is_russian: true,
        variants,
    }];
    finalize_translations_and_subtitles(
        trans,
        Vec::new(),
        format!(
            "Локальный прокси • {}",
            if is_hls { "HLS" } else { "MP4" }
        ),
        false,
    )
    .ok_or_else(|| "Не удалось подготовить прямой поток".to_string())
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
        "{base}{sep}tmdb_id={}&type={}&title={}&original_title={}&year={}&lang=ru",
        req.tmdb_id,
        req.media_type.as_str(),
        urlencoding::encode(&req.title),
        urlencoding::encode(&req.original_title),
        urlencoding::encode(&req.year),
    );
    if let Some(ref kp) = req.kp_id {
        url.push_str(&format!("&kp_id={}", urlencoding::encode(kp)));
    }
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
            .header(USER_AGENT, WEB_UA)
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

    let mut translations: Vec<CinemaTranslation> = Vec::new();

    // 1. Вложенный список озвучек `translations: [{ label/studio, lang, variants: [...] }]`
    for (ti, t) in parsed.translations.into_iter().enumerate() {
        let label = [t.label, t.name, t.studio]
            .into_iter()
            .find(|s| !s.trim().is_empty())
            .unwrap_or_else(|| format!("Озвучка {}", ti + 1));
        let lang = if t.lang.trim().is_empty() {
            if is_russian_lang_or_label("", &label) {
                "ru".to_string()
            } else {
                "en".to_string()
            }
        } else {
            t.lang
        };
        let is_ru = is_russian_lang_or_label(&lang, &label);
        let mut t_variants: Vec<CinemaStreamVariant> = Vec::new();

        for v in t.variants {
            if v.url.trim().is_empty() {
                continue;
            }
            let hls = looks_like_hls(&v.url, v.is_hls);
            let raw_lbl = if !v.label.trim().is_empty() {
                v.label.clone()
            } else {
                v.quality.clone()
            };
            let h = if v.height > 0 {
                v.height
            } else {
                parse_height_from_label(&raw_lbl)
            };
            if let Some(proxied) = audio_source::register_cinema_proxy_stream(
                v.url.clone(),
                ua.clone(),
                referer.clone(),
                hls,
            )
            .await
            {
                if hls && h == 0 && t_variants.is_empty() {
                    t_variants.extend(
                        expand_hls_master_variants(&v.url, proxied, &ua, referer.clone()).await,
                    );
                } else {
                    t_variants.push(CinemaStreamVariant {
                        label: format_quality_label(h, &raw_lbl, hls),
                        url: proxied,
                        is_hls: hls,
                        height: h,
                    });
                }
            }
        }

        if t_variants.is_empty() {
            if let Some(raw_u) = t.stream_url.or(t.url).filter(|s| !s.trim().is_empty()) {
                let hls = looks_like_hls(&raw_u, t.is_hls);
                if let Some(proxied) = audio_source::register_cinema_proxy_stream(
                    raw_u.clone(),
                    ua.clone(),
                    referer.clone(),
                    hls,
                )
                .await
                {
                    if hls {
                        t_variants =
                            expand_hls_master_variants(&raw_u, proxied, &ua, referer.clone()).await;
                    } else {
                        t_variants.push(CinemaStreamVariant {
                            label: "HD".to_string(),
                            url: proxied,
                            is_hls: false,
                            height: 1080,
                        });
                    }
                }
            }
        }

        if !t_variants.is_empty() {
            translations.push(CinemaTranslation {
                id: if t.id.trim().is_empty() {
                    format!("tr_{ti}")
                } else {
                    t.id
                },
                label,
                lang,
                is_russian: is_ru,
                variants: t_variants,
            });
        }
    }

    // 2. Плоский формат (`variants` / `audio_tracks` / `stream_url` / `url`)
    if translations.is_empty() {
        let mut base_variants: Vec<CinemaStreamVariant> = Vec::new();
        for v in parsed.variants {
            if v.url.trim().is_empty() {
                continue;
            }
            let hls = looks_like_hls(&v.url, v.is_hls);
            let raw_lbl = if !v.label.trim().is_empty() {
                v.label.clone()
            } else {
                v.quality.clone()
            };
            let h = if v.height > 0 {
                v.height
            } else {
                parse_height_from_label(&raw_lbl)
            };
            if let Some(proxied) = audio_source::register_cinema_proxy_stream(
                v.url.clone(),
                ua.clone(),
                referer.clone(),
                hls,
            )
            .await
            {
                if hls && h == 0 && base_variants.is_empty() {
                    base_variants.extend(
                        expand_hls_master_variants(&v.url, proxied, &ua, referer.clone()).await,
                    );
                } else {
                    base_variants.push(CinemaStreamVariant {
                        label: format_quality_label(h, &raw_lbl, hls),
                        url: proxied,
                        is_hls: hls,
                        height: h,
                    });
                }
            }
        }
        if base_variants.is_empty() {
            if let Some(raw_u) = parsed.stream_url.or(parsed.url).filter(|s| !s.trim().is_empty()) {
                let hls = looks_like_hls(&raw_u, None);
                if let Some(proxied) = audio_source::register_cinema_proxy_stream(
                    raw_u.clone(),
                    ua.clone(),
                    referer.clone(),
                    hls,
                )
                .await
                {
                    if hls {
                        base_variants =
                            expand_hls_master_variants(&raw_u, proxied, &ua, referer.clone()).await;
                    } else {
                        base_variants.push(CinemaStreamVariant {
                            label: "HD".to_string(),
                            url: proxied,
                            is_hls: false,
                            height: 1080,
                        });
                    }
                }
            }
        }

        for (ai, a) in parsed.audio_tracks.into_iter().enumerate() {
            if a.url.trim().is_empty() {
                continue;
            }
            let hls = looks_like_hls(&a.url, a.is_hls);
            if let Some(proxied) = audio_source::register_cinema_proxy_stream(
                a.url.clone(),
                ua.clone(),
                referer.clone(),
                hls,
            )
            .await
            {
                let lbl = if a.label.trim().is_empty() {
                    a.lang.clone()
                } else {
                    a.label
                };
                let is_ru = is_russian_lang_or_label(&a.lang, &lbl);
                let vars = if hls {
                    expand_hls_master_variants(&a.url, proxied, &ua, referer.clone()).await
                } else {
                    vec![CinemaStreamVariant {
                        label: "HD".to_string(),
                        url: proxied,
                        is_hls: false,
                        height: 1080,
                    }]
                };
                translations.push(CinemaTranslation {
                    id: format!("aud_{ai}"),
                    label: lbl,
                    lang: a.lang,
                    is_russian: is_ru,
                    variants: vars,
                });
            }
        }

        if translations.is_empty() && !base_variants.is_empty() {
            translations.push(CinemaTranslation {
                id: "default".to_string(),
                label: "Русский".to_string(),
                lang: "ru".to_string(),
                is_russian: true,
                variants: base_variants,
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
            let lbl = if s.label.trim().is_empty() {
                s.lang.clone()
            } else {
                s.label
            };
            let is_ru = is_russian_lang_or_label(&s.lang, &lbl);
            subtitles.push(CinemaSubtitleTrack {
                label: lbl,
                lang: s.lang,
                url: proxied,
                is_russian: is_ru,
            });
        }
    }

    let source_label = parsed
        .source
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "Пользовательский провайдер".to_string());

    finalize_translations_and_subtitles(translations, subtitles, source_label, false)
}

async fn build_variants_for_yt_video(vid: &str) -> Vec<CinemaStreamVariant> {
    let raw_streams = audio_source::resolve_cinema_video_with_audio(vid).await;
    let mut variants: Vec<CinemaStreamVariant> = Vec::new();
    let mut seen_h = HashSet::new();

    for (label, h, raw_url, ua, is_hls) in raw_streams {
        let Some(proxied) =
            audio_source::register_cinema_proxy_stream(raw_url.clone(), ua.clone(), None, is_hls)
                .await
        else {
            continue;
        };
        if is_hls {
            let expanded = expand_hls_master_variants(&raw_url, proxied, &ua, None).await;
            for v in expanded {
                if v.height == 0 || seen_h.insert(v.height) {
                    variants.push(v);
                }
            }
        } else if h == 0 || seen_h.insert(h) {
            variants.push(CinemaStreamVariant {
                label,
                url: proxied,
                is_hls: false,
                height: h,
            });
        }
    }
    sort_variants_best_first(&mut variants);
    variants
}

/// Встроенный официальный фолбэк: ищет русскоязычный дублированный трейлер + оригинальный трейлер
/// со звуком и несколькими разрешениями (HLS + 720p/360p MP4).
async fn resolve_official_trailers_ru_first(
    req: &CinemaResolveRequest,
) -> Option<ResolvedCinemaStream> {
    let ru_title = req.title.trim();
    let orig_title = if !req.original_title.trim().is_empty() {
        req.original_title.trim()
    } else {
        ru_title
    };

    let ru_vid_fut = async {
        if let Some(ref k) = req.ru_trailer_youtube_key {
            if k.len() == 11 {
                return Some((k.clone(), "Дубляж (трейлер)".to_string()));
            }
        }
        let q = if req.year.is_empty() {
            format!("{ru_title} русский трейлер дубляж")
        } else {
            format!("{ru_title} {} русский трейлер", req.year)
        };
        audio_source::search_cinema_youtube_id(&q, ru_title)
            .await
            .map(|(id, _, ch)| {
                let lbl = if ch.is_empty() {
                    "Русский дубляж (трейлер)".to_string()
                } else {
                    format!("Русский • {ch}")
                };
                (id, lbl)
            })
    };

    let en_vid_fut = async {
        if let Some(ref k) = req.en_trailer_youtube_key {
            if k.len() == 11 {
                return Some((k.clone(), "Оригинал (трейлер)".to_string()));
            }
        }
        let q = if req.year.is_empty() {
            format!("{orig_title} official trailer")
        } else {
            format!("{orig_title} {} official trailer", req.year)
        };
        audio_source::search_cinema_youtube_id(&q, orig_title)
            .await
            .map(|(id, _, _)| (id, "Оригинал (трейлер)".to_string()))
    };

    let (ru_found, en_found) = tokio::join!(ru_vid_fut, en_vid_fut);

    let mut translations: Vec<CinemaTranslation> = Vec::new();
    let mut ru_id_used: Option<String> = None;

    if let Some((ru_vid, ru_lbl)) = ru_found {
        let vars = build_variants_for_yt_video(&ru_vid).await;
        if !vars.is_empty() {
            ru_id_used = Some(ru_vid);
            translations.push(CinemaTranslation {
                id: "ru_trailer".to_string(),
                label: ru_lbl,
                lang: "ru".to_string(),
                is_russian: true,
                variants: vars,
            });
        }
    }

    if let Some((en_vid, en_lbl)) = en_found {
        if ru_id_used.as_deref() != Some(en_vid.as_str()) {
            let vars = build_variants_for_yt_video(&en_vid).await;
            if !vars.is_empty() {
                translations.push(CinemaTranslation {
                    id: "en_trailer".to_string(),
                    label: en_lbl,
                    lang: "en".to_string(),
                    is_russian: false,
                    variants: vars,
                });
            }
        }
    }

    finalize_translations_and_subtitles(
        translations,
        Vec::new(),
        "Официальный HD-трейлер (RU / Оригинал)".to_string(),
        true,
    )
}

/// Главная точка входа модульного резолвера:
/// 1) опрашивает настроенный в Настройках JSON-провайдер (`cinema_provider_url`) с приоритетом русской озвучки;
/// 2) если провайдер не задан или не ответил — возвращает официальный HD-трейлер (русский дубляж в приоритете + оригинал)
///    со звуком и выбором качества через `127.0.0.1/stream`.
pub async fn resolve_cinema_stream(
    req: CinemaResolveRequest,
    custom_provider_url: &str,
) -> Result<ResolvedCinemaStream, String> {
    if !custom_provider_url.trim().is_empty() {
        if let Some(resolved) = resolve_via_custom_provider(&req, custom_provider_url).await {
            return Ok(resolved);
        }
    }
    if let Some(trailer) = resolve_official_trailers_ru_first(&req).await {
        return Ok(trailer);
    }
    Err("Не удалось получить видеопоток. Укажи свой JSON-провайдер в Настройках или вставь прямую .m3u8/.mp4 ссылку.".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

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

    #[test]
    fn parses_hls_master_variants_sorted_high_to_low() {
        let sample = "#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=800000,RESOLUTION=854x480\n480/index.m3u8\n#EXT-X-STREAM-INF:BANDWIDTH=4500000,RESOLUTION=1920x1080\n1080/index.m3u8\n#EXT-X-STREAM-INF:BANDWIDTH=2100000,RESOLUTION=1280x720\n720/index.m3u8\n#EXT-X-STREAM-INF:BANDWIDTH=12000000,RESOLUTION=3840x2160\n2160/index.m3u8\n";
        let vars = parse_hls_master_variants(sample, "https://cdn.example.com/v/master.m3u8");
        assert_eq!(vars.len(), 4);
        assert_eq!(vars[0].0, "2160p (4K)");
        assert_eq!(vars[0].1, 2160);
        assert_eq!(vars[1].0, "1080p");
        assert_eq!(vars[2].0, "720p");
        assert_eq!(vars[3].0, "480p");
    }

    #[test]
    fn prioritizes_russian_dub_and_enables_ru_subs_for_english_fallback() {
        let en = CinemaTranslation {
            id: "en".into(),
            label: "Оригинал".into(),
            lang: "en".into(),
            is_russian: false,
            variants: vec![CinemaStreamVariant {
                label: "1080p".into(),
                url: "http://127.0.0.1/en.mp4".into(),
                is_hls: false,
                height: 1080,
            }],
        };
        let ru_mvo = CinemaTranslation {
            id: "mvo".into(),
            label: "LostFilm".into(),
            lang: "ru".into(),
            is_russian: true,
            variants: vec![CinemaStreamVariant {
                label: "720p".into(),
                url: "http://127.0.0.1/mvo.mp4".into(),
                is_hls: false,
                height: 720,
            }],
        };
        let ru_dub = CinemaTranslation {
            id: "dub".into(),
            label: "Дубляж".into(),
            lang: "ru".into(),
            is_russian: true,
            variants: vec![
                CinemaStreamVariant {
                    label: "480p".into(),
                    url: "http://127.0.0.1/480.mp4".into(),
                    is_hls: false,
                    height: 480,
                },
                CinemaStreamVariant {
                    label: "1080p Ultra".into(),
                    url: "http://127.0.0.1/1080.mp4".into(),
                    is_hls: false,
                    height: 1080,
                },
            ],
        };
        let subs = vec![
            CinemaSubtitleTrack {
                label: "English".into(),
                lang: "en".into(),
                url: "http://127.0.0.1/en.vtt".into(),
                is_russian: false,
            },
            CinemaSubtitleTrack {
                label: "Русские".into(),
                lang: "ru".into(),
                url: "http://127.0.0.1/ru.vtt".into(),
                is_russian: true,
            },
        ];

        // Когда есть русская озвучка — Дубляж первый, 1080p Ultra первый, субтитры не форсируются
        let res = finalize_translations_and_subtitles(
            vec![en.clone(), ru_mvo, ru_dub],
            subs.clone(),
            "test".into(),
            false,
        )
        .unwrap();
        assert_eq!(res.translations[0].label, "Дубляж");
        assert_eq!(res.translations[0].variants[0].label, "1080p Ultra");
        assert_eq!(res.default_subtitle_idx, None);

        // Когда есть только англоязычный поток — автоматически выбираются русские субтитры
        let res_en = finalize_translations_and_subtitles(vec![en], subs, "test".into(), false).unwrap();
        assert_eq!(res_en.translations[0].label, "Оригинал");
        assert_eq!(res_en.default_subtitle_idx, Some(1));
    }
}
