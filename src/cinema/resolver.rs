//! Модульный резолвер видеопотоков для вкладки «Кино» (`src/cinema/resolver.rs`).
//!
//! Возможности:
//! - Жёсткий таймаут `6s` на каждый источник и автоматический переход к следующему рабочему потоку.
//! - Приоритет русскоязычных озвучек (`translations: Vec<CinemaTranslation>` -> автовыбор RU -> оригинал + авто-RU субтитры `.vtt`).
//! - Серверный разбор master HLS `.m3u8` (`#EXT-X-STREAM-INF` + `#EXT-X-MEDIA:TYPE=AUDIO`) с синтезом
//!   аудио+видео мини-манифестов под каждое разрешение (`2160p`/`1080p`/`720p`/`480p`/`360p`) —
//!   работает и с `hls.js` (Windows/Android), и нативно на iOS без потери звука!
//! - Поддержка смены источника/зеркала в 1 клик (`sources: Vec<CinemaSourceEntry>`) и подробный лог `[Cinema] provider=... url=... status=...`.

use crate::audio_source;
use crate::auth::WEB_UA;
use crate::cinema::CinemaMediaType;
use reqwest::header::{ACCEPT_ENCODING, REFERER, USER_AGENT};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::time::Duration;

const PROVIDER_TIMEOUT: Duration = Duration::from_secs(6);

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

/// Альтернативный источник/зеркало (для автофолбэка при ошибке и кнопки «Сменить источник» в плеере).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CinemaSourceEntry {
    pub label: String,
    pub url: String,
    pub is_hls: bool,
    pub is_iframe: bool,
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
    pub sources: Vec<CinemaSourceEntry>,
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
        || lb.contains("coldfilm")
        || lb.contains("newstudio")
        || lb.contains("baibako")
        || lb.contains("tvshows")
        || lb.contains("jaskier")
        || lb.contains("пифагор")
        || lb.contains("мосфильм")
    {
        return true;
    }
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

fn extract_attr_quoted(line: &str, attr_key: &str) -> Option<String> {
    let needle = format!("{attr_key}=\"");
    let pos = line.find(&needle)?;
    let rest = &line[(pos + needle.len())..];
    let end = rest.find('"')?;
    Some(rest[..end].to_string())
}

#[derive(Clone, Debug)]
pub(crate) struct ParsedHlsVariant {
    pub label: String,
    pub height: u32,
    pub bandwidth: u64,
    pub is_h264: bool,
    pub stream_inf_line: String,
    pub url: String,
    pub audio_group_id: Option<String>,
}

/// Разбирает master HLS `.m3u8` на варианты (`#EXT-X-STREAM-INF`) и привязанные аудиогруппы (`#EXT-X-MEDIA:TYPE=AUDIO`),
/// предпочитая H.264 (`avc1`, 100% совместимость с iOS/Windows) при одинаковом разрешении.
pub(crate) fn parse_hls_master_detailed(
    manifest: &str,
    base_url: &str,
) -> (HashMap<String, Vec<String>>, Vec<ParsedHlsVariant>) {
    let mut audio_groups: HashMap<String, Vec<String>> = HashMap::new();
    let mut raw_vars: Vec<ParsedHlsVariant> = Vec::new();
    let mut pending_inf: Option<String> = None;

    for raw_line in manifest.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with("#EXT-X-MEDIA:") && line.contains("TYPE=AUDIO") {
            if let Some(gid) = extract_attr_quoted(line, "GROUP-ID") {
                audio_groups.entry(gid).or_default().push(line.to_string());
            }
            continue;
        }
        if line.starts_with("#EXT-X-STREAM-INF:") {
            pending_inf = Some(line.to_string());
            continue;
        }
        if !line.starts_with('#') {
            if let Some(inf) = pending_inf.take() {
                let mut height = 0u32;
                let mut bw = 0u64;
                if let Some(res_pos) = inf.find("RESOLUTION=") {
                    let tail = &inf[(res_pos + 11)..];
                    let token = tail.split(',').next().unwrap_or("");
                    if let Some((_, h_str)) = token.split_once('x').or_else(|| token.split_once('X')) {
                        height = h_str.trim().parse::<u32>().unwrap_or(0);
                    }
                }
                if let Some(bw_pos) = inf.find("BANDWIDTH=") {
                    let tail = &inf[(bw_pos + 10)..];
                    let token = tail.split(',').next().unwrap_or("");
                    bw = token.trim().parse::<u64>().unwrap_or(0);
                }
                let codecs = extract_attr_quoted(&inf, "CODECS")
                    .unwrap_or_default()
                    .to_ascii_lowercase();
                let is_h264 = codecs.is_empty() || codecs.contains("avc1") || codecs.contains("h264");
                let audio_group_id = extract_attr_quoted(&inf, "AUDIO");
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
                raw_vars.push(ParsedHlsVariant {
                    label,
                    height,
                    bandwidth: bw,
                    is_h264,
                    stream_inf_line: inf,
                    url: abs,
                    audio_group_id,
                });
            }
        }
    }

    // Сортируем: выше разрешение -> H.264 (avc1) в приоритете (особенно критично для iOS!) -> выше битрейт
    raw_vars.sort_by(|a, b| {
        b.height
            .cmp(&a.height)
            .then_with(|| b.is_h264.cmp(&a.is_h264))
            .then_with(|| b.bandwidth.cmp(&a.bandwidth))
    });

    let mut seen_h = HashSet::new();
    let mut deduped = Vec::new();
    for v in raw_vars {
        let key = if v.height > 0 {
            v.height.to_string()
        } else {
            v.label.clone()
        };
        if seen_h.insert(key) {
            deduped.push(v);
        }
    }
    (audio_groups, deduped)
}

#[cfg(test)]
pub(crate) fn parse_hls_master_variants(manifest: &str, base_url: &str) -> Vec<(String, u32, String)> {
    let (_, vars) = parse_hls_master_detailed(manifest, base_url);
    vars.into_iter().map(|v| (v.label, v.height, v.url)).collect()
}

/// Проверяет master HLS `.m3u8` (таймаут 6с), отфильтровывает несовместимые на iOS кодеки (VP9/AV1)
/// и собирает синтетический master + отдельные варианты под каждое разрешение с сохранённым `#EXT-X-MEDIA:TYPE=AUDIO`!
async fn expand_hls_master_variants(
    master_raw_url: &str,
    master_proxied_url: String,
    ua: &str,
    referer: Option<String>,
) -> Option<Vec<CinemaStreamVariant>> {
    let mut req = crate::http_client::stream_client()
        .get(master_raw_url)
        .header(USER_AGENT, ua)
        .header(ACCEPT_ENCODING, "identity");
    if let Some(ref r) = referer {
        if !r.trim().is_empty() {
            req = req.header(REFERER, r.as_str());
        }
    }
    let resp = tokio::time::timeout(PROVIDER_TIMEOUT, req.send())
        .await
        .ok()?
        .ok()?;
    let sc = resp.status().as_u16();
    if sc >= 400 {
        eprintln!("[Cinema] provider=HLS-Master url={master_raw_url} status=HTTP_{sc}");
        return None;
    }
    let final_url = resp.url().as_str().to_string();
    let text = tokio::time::timeout(PROVIDER_TIMEOUT, resp.text())
        .await
        .ok()?
        .ok()?;
    if !text.trim_start().starts_with("#EXTM3U") {
        eprintln!("[Cinema] provider=HLS-Master url={final_url} status=not_m3u8");
        return None;
    }

    if !text.contains("#EXT-X-STREAM-INF") {
        // Уже готовый media-плейлист (одно качество)
        return Some(vec![CinemaStreamVariant {
            label: "Авто".to_string(),
            url: master_proxied_url,
            is_hls: true,
            height: 0,
        }]);
    }

    let (audio_groups, parsed_vars) = parse_hls_master_detailed(&text, &final_url);
    if parsed_vars.is_empty() {
        return Some(vec![CinemaStreamVariant {
            label: "Авто".to_string(),
            url: master_proxied_url,
            is_hls: true,
            height: 0,
        }]);
    }

    // Собираем чистый master `.m3u8` (только H.264 `avc1` если они есть — чтобы на iOS и Windows не было сбоев на VP9!)
    let has_h264 = parsed_vars.iter().any(|v| v.is_h264);
    let usable_vars: Vec<ParsedHlsVariant> = if has_h264 {
        parsed_vars.into_iter().filter(|v| v.is_h264).collect()
    } else {
        parsed_vars
    };

    let mut clean_master = String::from("#EXTM3U\n#EXT-X-INDEPENDENT-SEGMENTS\n");
    let mut emitted_groups = HashSet::new();
    for v in &usable_vars {
        if let Some(ref gid) = v.audio_group_id {
            if emitted_groups.insert(gid.clone()) {
                if let Some(lines) = audio_groups.get(gid) {
                    for l in lines {
                        clean_master.push_str(l);
                        clean_master.push('\n');
                    }
                }
            }
        }
    }
    for v in &usable_vars {
        clean_master.push_str(&v.stream_inf_line);
        clean_master.push('\n');
        clean_master.push_str(&v.url);
        clean_master.push('\n');
    }

    let auto_url = audio_source::register_cinema_synthetic_m3u8(
        &clean_master,
        &final_url,
        ua.to_string(),
        referer.clone(),
    )
    .await
    .unwrap_or(master_proxied_url);

    let mut variants = vec![CinemaStreamVariant {
        label: "Авто".to_string(),
        url: auto_url,
        is_hls: true,
        height: 0,
    }];

    // Для каждого разрешения создаём отдельный мини-master `.m3u8` со связанной аудиогруппой,
    // чтобы выбор 1080p/720p/480p работал и на iOS (без потери звука!), и на прямом переключении!
    for v in usable_vars {
        let sub_url_opt = if let Some(ref gid) = v.audio_group_id {
            if let Some(audio_lines) = audio_groups.get(gid) {
                let mut mini = String::from("#EXTM3U\n#EXT-X-INDEPENDENT-SEGMENTS\n");
                for l in audio_lines {
                    mini.push_str(l);
                    mini.push('\n');
                }
                mini.push_str(&v.stream_inf_line);
                mini.push('\n');
                mini.push_str(&v.url);
                mini.push('\n');
                audio_source::register_cinema_synthetic_m3u8(
                    &mini,
                    &final_url,
                    ua.to_string(),
                    referer.clone(),
                )
                .await
            } else {
                audio_source::register_cinema_proxy_stream(
                    v.url.clone(),
                    ua.to_string(),
                    referer.clone(),
                    true,
                )
                .await
            }
        } else {
            audio_source::register_cinema_proxy_stream(
                v.url.clone(),
                ua.to_string(),
                referer.clone(),
                true,
            )
            .await
        };

        if let Some(sub_proxied) = sub_url_opt {
            variants.push(CinemaStreamVariant {
                label: v.label,
                url: sub_proxied,
                is_hls: true,
                height: v.height,
            });
        }
    }

    eprintln!(
        "[Cinema] provider=HLS-Master url={final_url} status=ok variants={}",
        variants.len()
    );
    Some(variants)
}

fn sort_variants_best_first(variants: &mut Vec<CinemaStreamVariant>) {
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
    mut sources: Vec<CinemaSourceEntry>,
) -> Option<ResolvedCinemaStream> {
    translations.retain(|t| !t.variants.is_empty());
    if translations.is_empty() {
        return None;
    }
    for t in &mut translations {
        sort_variants_best_first(&mut t.variants);
    }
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

    if sources.is_empty() {
        sources.push(CinemaSourceEntry {
            label: source_label.clone(),
            url: first_v.url.clone(),
            is_hls: first_v.is_hls,
            is_iframe: false,
        });
    }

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
        sources,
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
        expand_hls_master_variants(trimmed, proxied.clone(), WEB_UA, referer)
            .await
            .unwrap_or_else(|| {
                vec![CinemaStreamVariant {
                    label: "Авто".to_string(),
                    url: proxied,
                    is_hls: true,
                    height: 0,
                }]
            })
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
    eprintln!("[Cinema] provider=DirectURL url={trimmed} status=ok is_hls={is_hls}");
    finalize_translations_and_subtitles(
        trans,
        Vec::new(),
        format!(
            "Локальный прокси • {}",
            if is_hls { "HLS" } else { "MP4" }
        ),
        false,
        Vec::new(),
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

    let resp = match tokio::time::timeout(
        PROVIDER_TIMEOUT,
        crate::http_client::fast_search_client()
            .get(&url)
            .header(USER_AGENT, WEB_UA)
            .send(),
    )
    .await
    {
        Ok(Ok(r)) => r,
        Ok(Err(e)) => {
            eprintln!("[Cinema] provider=CustomJSON url={base} status=net_err({e})");
            return None;
        }
        Err(_) => {
            eprintln!("[Cinema] provider=CustomJSON url={base} status=timeout_6s");
            return None;
        }
    };
    let sc = resp.status().as_u16();
    if sc >= 400 {
        eprintln!("[Cinema] provider=CustomJSON url={base} status=HTTP_{sc}");
        return None;
    }
    let parsed: ProviderJsonResponse = resp.json().await.ok()?;
    let ua = parsed
        .user_agent
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| WEB_UA.to_string());
    let referer = parsed.referer.filter(|s| !s.trim().is_empty());

    let mut translations: Vec<CinemaTranslation> = Vec::new();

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
                    if let Some(exp) =
                        expand_hls_master_variants(&v.url, proxied, &ua, referer.clone()).await
                    {
                        t_variants.extend(exp);
                    }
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
                        if let Some(exp) =
                            expand_hls_master_variants(&raw_u, proxied, &ua, referer.clone()).await
                        {
                            t_variants = exp;
                        }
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
                    if let Some(exp) =
                        expand_hls_master_variants(&v.url, proxied, &ua, referer.clone()).await
                    {
                        base_variants.extend(exp);
                    }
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
                        if let Some(exp) =
                            expand_hls_master_variants(&raw_u, proxied, &ua, referer.clone()).await
                        {
                            base_variants = exp;
                        }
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
                    expand_hls_master_variants(&a.url, proxied, &ua, referer.clone())
                        .await
                        .unwrap_or_default()
                } else {
                    vec![CinemaStreamVariant {
                        label: "HD".to_string(),
                        url: proxied,
                        is_hls: false,
                        height: 1080,
                    }]
                };
                if !vars.is_empty() {
                    translations.push(CinemaTranslation {
                        id: format!("aud_{ai}"),
                        label: lbl,
                        lang: a.lang,
                        is_russian: is_ru,
                        variants: vars,
                    });
                }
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

    eprintln!(
        "[Cinema] provider=CustomJSON url={base} status=ok translations={}",
        translations.len()
    );
    finalize_translations_and_subtitles(translations, subtitles, source_label, false, Vec::new())
}

async fn build_variants_for_yt_video(
    vid: &str,
) -> (Vec<CinemaStreamVariant>, Vec<CinemaSourceEntry>) {
    let raw_streams = audio_source::resolve_cinema_video_with_audio(vid).await;
    let mut variants: Vec<CinemaStreamVariant> = Vec::new();
    let mut sources: Vec<CinemaSourceEntry> = Vec::new();
    let mut seen_h = HashSet::new();

    for (prov_name, label, h, raw_url, ua, is_hls) in raw_streams {
        let Some(proxied) =
            audio_source::register_cinema_proxy_stream(raw_url.clone(), ua.clone(), None, is_hls)
                .await
        else {
            continue;
        };
        if is_hls {
            if let Some(expanded) = expand_hls_master_variants(&raw_url, proxied, &ua, None).await {
                if let Some(first) = expanded.first() {
                    sources.push(CinemaSourceEntry {
                        label: format!("{prov_name} • HLS"),
                        url: first.url.clone(),
                        is_hls: true,
                        is_iframe: false,
                    });
                }
                for v in expanded {
                    if v.height == 0 || seen_h.insert(v.height) {
                        variants.push(v);
                    }
                }
            }
        } else {
            sources.push(CinemaSourceEntry {
                label: format!("{prov_name} • MP4 {label}"),
                url: proxied.clone(),
                is_hls: false,
                is_iframe: false,
            });
            if h == 0 || seen_h.insert(h) {
                variants.push(CinemaStreamVariant {
                    label,
                    url: proxied,
                    is_hls: false,
                    height: h,
                });
            }
        }
    }
    sort_variants_best_first(&mut variants);
    (variants, sources)
}

/// Встроенный официальный фолбэк: ищет русский дублированный трейлер + оригинальный трейлер
/// через проверенный `VISIONOS` (HLS master 1080p/720p/480p/360p с AAC аудио) + `ANDROID_VR` (прямой MP4).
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
        tokio::time::timeout(
            PROVIDER_TIMEOUT,
            audio_source::search_cinema_youtube_id(&q, ru_title),
        )
        .await
        .ok()
        .flatten()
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
        tokio::time::timeout(
            PROVIDER_TIMEOUT,
            audio_source::search_cinema_youtube_id(&q, orig_title),
        )
        .await
        .ok()
        .flatten()
        .map(|(id, _, _)| (id, "Оригинал (трейлер)".to_string()))
    };

    let (ru_found, en_found) = tokio::join!(ru_vid_fut, en_vid_fut);

    let mut translations: Vec<CinemaTranslation> = Vec::new();
    let mut all_sources: Vec<CinemaSourceEntry> = Vec::new();
    let mut ru_id_used: Option<String> = None;

    if let Some((ru_vid, ru_lbl)) = ru_found {
        let (vars, srcs) = build_variants_for_yt_video(&ru_vid).await;
        if !vars.is_empty() {
            ru_id_used = Some(ru_vid);
            all_sources.extend(srcs);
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
            let (vars, srcs) = build_variants_for_yt_video(&en_vid).await;
            if !vars.is_empty() {
                if all_sources.is_empty() {
                    all_sources.extend(srcs);
                }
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
        "Официальный HD-трейлер (VISIONOS HLS / MP4)".to_string(),
        true,
        all_sources,
    )
}

/// Главная точка входа модульного резолвера (жёсткий таймаут `6s` на каждый источник):
/// 1) опрашивает пользовательский JSON-провайдер (`cinema_provider_url`);
/// 2) при недоступности переходит к официальному HD-трейлеру (`VISIONOS` HLS 1080p/720p/480p + `ANDROID_VR` MP4 со звуком).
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
    Err("Не удалось получить воспроизводимый видеопоток за 6 сек. Попробуй сменить источник или вставь прямую .m3u8/.mp4 ссылку.".to_string())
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
    fn parses_hls_master_variants_sorted_high_to_low_preferring_h264() {
        let sample = "#EXTM3U\n#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"234\",NAME=\"Default\",URI=\"audio/index.m3u8\"\n#EXT-X-STREAM-INF:BANDWIDTH=800000,CODECS=\"avc1.4D401E,mp4a.40.2\",RESOLUTION=854x480,AUDIO=\"234\"\n480/index.m3u8\n#EXT-X-STREAM-INF:BANDWIDTH=5500000,CODECS=\"vp09.00.40.08,mp4a.40.2\",RESOLUTION=1920x1080,AUDIO=\"234\"\n1080_vp9/index.m3u8\n#EXT-X-STREAM-INF:BANDWIDTH=4500000,CODECS=\"avc1.640028,mp4a.40.2\",RESOLUTION=1920x1080,AUDIO=\"234\"\n1080_avc/index.m3u8\n#EXT-X-STREAM-INF:BANDWIDTH=2100000,CODECS=\"avc1.4D401F,mp4a.40.2\",RESOLUTION=1280x720,AUDIO=\"234\"\n720/index.m3u8\n";
        let (groups, vars) = parse_hls_master_detailed(sample, "https://cdn.example.com/v/master.m3u8");
        assert!(groups.contains_key("234"));
        assert_eq!(vars.len(), 3);
        assert_eq!(vars[0].label, "1080p");
        assert!(vars[0].is_h264);
        assert!(vars[0].url.ends_with("1080_avc/index.m3u8"));
        assert_eq!(vars[1].label, "720p");
        assert_eq!(vars[2].label, "480p");

        let legacy = parse_hls_master_variants(sample, "https://cdn.example.com/v/master.m3u8");
        assert_eq!(legacy.len(), 3);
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

        let res = finalize_translations_and_subtitles(
            vec![en.clone(), ru_mvo, ru_dub],
            subs.clone(),
            "test".into(),
            false,
            Vec::new(),
        )
        .unwrap();
        assert_eq!(res.translations[0].label, "Дубляж");
        assert_eq!(res.translations[0].variants[0].label, "1080p Ultra");
        assert_eq!(res.default_subtitle_idx, None);

        let res_en = finalize_translations_and_subtitles(
            vec![en],
            subs,
            "test".into(),
            false,
            Vec::new(),
        )
        .unwrap();
        assert_eq!(res_en.translations[0].label, "Оригинал");
        assert_eq!(res_en.default_subtitle_idx, Some(1));
    }

    #[tokio::test]
    #[ignore = "live end-to-end test: keyless Cinemeta + VISIONOS HLS + local 127.0.0.1 proxy segment bytes"]
    async fn live_cinema_end_to_end_proxy_playback() {
        let cat = crate::cinema::tmdb::fetch_netflix_catalog("", "RU", true)
            .await
            .expect("keyless Cinemeta catalog should load");
        assert!(
            !cat.trending.is_empty() && !cat.popular_movies.is_empty() && !cat.popular_tv.is_empty(),
            "catalog shelves must be non-empty"
        );
        eprintln!(
            "[LIVE TEST] Cinemeta loaded: trending={}, movies={}, tv={}, new={}",
            cat.trending.len(),
            cat.popular_movies.len(),
            cat.popular_tv.len(),
            cat.new_releases.len()
        );

        let req = CinemaResolveRequest {
            tmdb_id: 603,
            imdb_id: Some("tt0133093".into()),
            kp_id: None,
            title: "Матрица".into(),
            original_title: "The Matrix".into(),
            year: "1999".into(),
            media_type: CinemaMediaType::Movie,
            season: None,
            episode: None,
            ru_trailer_youtube_key: None,
            en_trailer_youtube_key: Some("vKQi3bBA1y8".into()),
        };
        let resolved = resolve_cinema_stream(req, "")
            .await
            .expect("resolver should return playable stream");
        assert!(!resolved.translations.is_empty());
        assert!(!resolved.sources.is_empty());
        eprintln!(
            "[LIVE TEST] Resolved primary={} is_hls={} translations={} sources={}",
            resolved.primary_url,
            resolved.is_hls,
            resolved.translations.len(),
            resolved.sources.len()
        );
        for t in &resolved.translations {
            eprintln!(
                "  translation='{}' ru={} variants={:?}",
                t.label,
                t.is_russian,
                t.variants.iter().map(|v| &v.label).collect::<Vec<_>>()
            );
        }

        // Проверяем реальный HTTP-ответ локального прокси 127.0.0.1!
        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        let resp = client.get(&resolved.primary_url).send().await.unwrap();
        assert_eq!(resp.status().as_u16(), 200, "primary proxy URL must return 200 OK");
        assert_eq!(
            resp.headers()
                .get("access-control-allow-origin")
                .and_then(|v| v.to_str().ok()),
            Some("*")
        );
        let body = resp.text().await.unwrap();
        if resolved.is_hls {
            assert!(body.starts_with("#EXTM3U"), "HLS proxy must serve valid #EXTM3U");
            let sub_m3u8 = body
                .lines()
                .find(|l| l.starts_with("http://127.0.0.1:"))
                .expect("master playlist must rewrite sub-playlists to 127.0.0.1");
            let sub_resp = client.get(sub_m3u8).send().await.unwrap();
            assert_eq!(sub_resp.status().as_u16(), 200, "sub-playlist must return 200 OK");
            let sub_body = sub_resp.text().await.unwrap();
            assert!(sub_body.starts_with("#EXTM3U"), "sub-playlist must be valid #EXTM3U");
            let seg_url = sub_body
                .lines()
                .find(|l| l.starts_with("http://127.0.0.1:"))
                .expect("media playlist must rewrite segments to 127.0.0.1");
            let seg_resp = client.get(seg_url).send().await.unwrap();
            assert!(
                seg_resp.status().as_u16() == 200 || seg_resp.status().as_u16() == 206,
                "HLS segment via proxy must succeed, got {}",
                seg_resp.status()
            );
            let seg_bytes = seg_resp.bytes().await.unwrap();
            assert!(seg_bytes.len() > 1024, "HLS segment must contain real media bytes");
            eprintln!("[LIVE TEST] Verified HLS segment via 127.0.0.1: {} bytes!", seg_bytes.len());
        }
    }
}
