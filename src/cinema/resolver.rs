//! Модульный резолвер полных видеопотоков для вкладки «Кино» (`src/cinema/resolver.rs`).
//!
//! Принципы работы:
//! - **Полное отсутствие YouTube и подмены трейлерами:** при нажатии «Смотреть» или на серию
//!   плеер никогда не обращается к YouTube и не подменяет полный фильм трейлером.
//! - **Параллельный опрос всех подключённых провайдеров (`futures_util::future::join_all`)**
//!   с таймаутом `12s` на каждый источник (`cinema_provider_url` поддерживает несколько URL
//!   через перенос строки, `;` или `,` — как JSON API, так и iframe-шаблоны).
//! - **Приоритет русскоязычных озвучек** (`translations: Vec<CinemaTranslation>` -> автовыбор RU -> оригинал + авто-RU субтитры `.vtt`).
//! - **Серверный разбор master HLS `.m3u8`** (`#EXT-X-STREAM-INF` + `#EXT-X-MEDIA:TYPE=AUDIO`) с синтезом
//!   H.264+AAC мини-манифестов под каждое разрешение (`2160p`/`1080p`/`720p`/`480p`/`360p`) через `127.0.0.1/stream`.
//! - **Авто-фолбэк на встроенный iframe-плеер** настроенного балансера + переключатель источников над плеером.

use crate::audio_source;
use crate::auth::WEB_UA;
use crate::cinema::CinemaMediaType;
use futures_util::future::join_all;
use reqwest::header::{ACCEPT_ENCODING, REFERER, USER_AGENT};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::{OnceLock, RwLock};
use std::time::Duration;

const PROVIDER_TIMEOUT: Duration = Duration::from_secs(12);
const PROBE_TIMEOUT: Duration = Duration::from_millis(3500);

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

/// Альтернативный источник/зеркало (для автофолбэка при ошибке и меню выбора источников в плеере).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CinemaSourceEntry {
    pub label: String,
    pub url: String,
    pub is_hls: bool,
    pub is_iframe: bool,
    #[serde(default)]
    pub unavailable: bool,
    #[serde(default)]
    pub status_note: String,
    #[serde(default)]
    pub is_russian: bool,
    #[serde(default)]
    pub from_api: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PruneProvidersReport {
    pub kept_lines: Vec<String>,
    pub alive_count: usize,
    pub removed_count: usize,
    pub used_custom_list: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ResolvedCinemaStream {
    pub primary_url: String,
    pub is_hls: bool,
    #[serde(default)]
    pub primary_is_iframe: bool,
    pub source_label: String,
    pub translations: Vec<CinemaTranslation>,
    pub default_translation_idx: usize,
    pub default_subtitle_idx: Option<usize>,
    pub subtitles: Vec<CinemaSubtitleTrack>,
    pub sources: Vec<CinemaSourceEntry>,
    #[serde(default)]
    pub api_warning: Option<String>,
}

#[derive(Deserialize)]
struct KinoboxPlayerItem {
    #[serde(default, rename = "type")]
    player_type: Option<String>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    source: Option<String>,
    #[serde(default)]
    translation: Option<String>,
    #[serde(default)]
    quality: Option<String>,
    #[serde(
        default,
        alias = "iframeUrl",
        alias = "iframe_url",
        alias = "embedUrl",
        alias = "embed_url",
        alias = "url"
    )]
    iframe_url: Option<String>,
}

#[derive(Deserialize)]
struct KinoboxEnvelope {
    #[serde(default)]
    data: Vec<KinoboxPlayerItem>,
    #[serde(default)]
    players: Vec<KinoboxPlayerItem>,
}

#[derive(Deserialize)]
struct ProviderJsonResponse {
    #[serde(default)]
    stream_url: Option<String>,
    #[serde(default)]
    url: Option<String>,
    #[serde(default)]
    iframe_url: Option<String>,
    #[serde(default)]
    embed_url: Option<String>,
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
            unavailable: false,
            status_note: String::new(),
            is_russian: translations.first().map(|t| t.is_russian).unwrap_or(false),
            from_api: true,
        });
    }

    let default_subtitle_idx = if !first_t.is_russian {
        subtitles.iter().position(|s| s.is_russian)
    } else {
        None
    };

    let primary_is_iframe = sources.first().map(|s| s.is_iframe).unwrap_or(false);

    Some(ResolvedCinemaStream {
        primary_url: first_v.url.clone(),
        is_hls: first_v.is_hls,
        primary_is_iframe,
        source_label,
        translations,
        default_translation_idx,
        default_subtitle_idx,
        subtitles,
        sources,
        api_warning: None,
    })
}

fn build_iframe_only_stream(
    embed_url: String,
    source_label: String,
    extra_sources: Vec<CinemaSourceEntry>,
) -> ResolvedCinemaStream {
    let mut sources = vec![CinemaSourceEntry {
        label: source_label.clone(),
        url: embed_url.clone(),
        is_hls: false,
        is_iframe: true,
        unavailable: false,
        status_note: String::new(),
        is_russian: source_label.starts_with("RU • ") || is_russian_balancer_name(&source_label),
        from_api: false,
    }];
    for s in extra_sources {
        if !sources.iter().any(|x| x.url == s.url) {
            sources.push(s);
        }
    }
    ResolvedCinemaStream {
        primary_url: embed_url,
        is_hls: false,
        primary_is_iframe: true,
        source_label,
        translations: Vec::new(),
        default_translation_idx: 0,
        default_subtitle_idx: None,
        subtitles: Vec::new(),
        sources,
        api_warning: None,
    }
}

/// Разбирает строку настройки `cinema_provider_url` на список уникальных записей
/// (поддерживается несколько URL через перенос строки, `;` или `,`, а также опциональные
/// префиксы `api:`, `json:`, `movie:`, `tv:`).
pub(crate) fn parse_provider_urls(raw: &str) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for part in raw.split(|c| c == '\n' || c == '\r' || c == ';' || c == ',') {
        let entry = part.trim();
        let stripped = strip_entry_prefixes(entry).2;
        if (stripped.starts_with("http://") || stripped.starts_with("https://"))
            && seen.insert(entry.to_string())
        {
            out.push(entry.to_string());
        }
    }
    out
}

/// Разбирает опциональные префиксы записи (`movie:`, `tv:`, `api:`, `json:`) и возвращает
/// `(media_filter, force_json_api, clean_url)`.
fn strip_entry_prefixes(raw: &str) -> (Option<CinemaMediaType>, bool, &str) {
    let mut rest = raw.trim();
    let mut media_filter: Option<CinemaMediaType> = None;
    let mut force_json = false;
    loop {
        if let Some(r) = rest.strip_prefix("movie:").or_else(|| rest.strip_prefix("MOVIE:")) {
            media_filter = Some(CinemaMediaType::Movie);
            rest = r.trim();
        } else if let Some(r) = rest.strip_prefix("tv:").or_else(|| rest.strip_prefix("TV:")) {
            media_filter = Some(CinemaMediaType::Tv);
            rest = r.trim();
        } else if let Some(r) = rest
            .strip_prefix("json:")
            .or_else(|| rest.strip_prefix("JSON:"))
            .or_else(|| rest.strip_prefix("api:"))
            .or_else(|| rest.strip_prefix("API:"))
        {
            force_json = true;
            rest = r.trim();
        } else {
            break;
        }
    }
    (media_filter, force_json, rest)
}

fn short_host_label(url: &str, fallback_idx: usize) -> String {
    let without_scheme = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .unwrap_or(url);
    let host = without_scheme
        .split(&['/', '?', '#'][..])
        .next()
        .unwrap_or("")
        .trim_start_matches("www.");
    if host.is_empty() {
        format!("Провайдер {}", fallback_idx + 1)
    } else {
        host.to_string()
    }
}

fn has_url_placeholders(t: &str) -> bool {
    t.contains("{imdb_id}")
        || t.contains("{tmdb_id}")
        || t.contains("{kp_id}")
        || t.contains("{season}")
        || t.contains("{episode}")
        || t.contains("{type}")
        || t.contains("{title}")
        || t.contains("{original_title}")
        || t.contains("{year}")
}

fn looks_like_json_api_url(url: &str, force_json: bool) -> bool {
    if force_json {
        return true;
    }
    if !has_url_placeholders(url) {
        return true;
    }
    let path_part = url.split('?').next().unwrap_or(url).to_ascii_lowercase();
    path_part.contains("/api/") || path_part.ends_with(".json")
}

/// Подставляет плейсхолдеры `{imdb_id}`, `{tmdb_id}`, `{kp_id}`, `{season}`, `{episode}`, `{type}`,
/// `{title}`, `{original_title}`, `{year}` с обязательным percent-encoding текстовых параметров.
/// Для фильмов (`CinemaMediaType::Movie`) параметры `season` и `episode` не подставляются.
pub(crate) fn expand_url_placeholders(
    template: &str,
    req: &CinemaResolveRequest,
) -> Option<String> {
    let (media_filter, _, t) = strip_entry_prefixes(template);
    if let Some(expected_mt) = media_filter {
        if expected_mt != req.media_type {
            return None;
        }
    }
    if !(t.starts_with("http://") || t.starts_with("https://")) {
        return None;
    }
    if !has_url_placeholders(t) {
        return None;
    }
    let is_movie = req.media_type == CinemaMediaType::Movie;
    // Если шаблон явно требует путь с {season}/{episode}, пропускаем его для фильмов
    let path_part = t.split('?').next().unwrap_or(t);
    if is_movie && (path_part.contains("{season}") || path_part.contains("{episode}")) {
        return None;
    }

    let imdb = req.imdb_id.as_deref().unwrap_or("");
    let kp = req.kp_id.as_deref().unwrap_or("");
    let season_str = if is_movie {
        String::new()
    } else {
        req.season.unwrap_or(1).to_string()
    };
    let episode_str = if is_movie {
        String::new()
    } else {
        req.episode.unwrap_or(1).to_string()
    };

    let mut expanded = t
        .replace("{imdb_id}", &urlencoding::encode(imdb))
        .replace("{tmdb_id}", &req.tmdb_id.to_string())
        .replace("{kp_id}", &urlencoding::encode(kp))
        .replace("{season}", &season_str)
        .replace("{episode}", &episode_str)
        .replace("{type}", req.media_type.as_str())
        .replace("{title}", &urlencoding::encode(&req.title))
        .replace("{original_title}", &urlencoding::encode(&req.original_title))
        .replace("{year}", &urlencoding::encode(&req.year));

    // Очищаем пустые query-параметры (например `season=` / `episode=` для фильмов или пустой `imdb=`)
    if let Some((base_p, query_p)) = expanded.split_once('?') {
        let kept: Vec<&str> = query_p
            .split('&')
            .filter(|kv| {
                if let Some((k, v)) = kv.split_once('=') {
                    if is_movie
                        && (k.eq_ignore_ascii_case("season") || k.eq_ignore_ascii_case("episode"))
                    {
                        return false;
                    }
                    !v.trim().is_empty()
                } else {
                    !kv.trim().is_empty()
                }
            })
            .collect();
        expanded = if kept.is_empty() {
            base_p.to_string()
        } else {
            format!("{base_p}?{}", kept.join("&"))
        };
    }

    Some(expanded)
}

#[cfg(test)]
pub(crate) fn expand_custom_iframe_template(
    template: &str,
    req: &CinemaResolveRequest,
) -> Option<String> {
    expand_url_placeholders(template, req)
}

fn is_russian_balancer_name(name_or_host: &str) -> bool {
    let low = name_or_host.to_ascii_lowercase();
    const RU_KEYS: &[&str] = &[
        "alloha", "collaps", "turbo", "kodik", "hdvb", "ashdi", "vibix", "videocdn", "lumex",
        "voidboost", "bazon", "cdnvideohub", "kinobox", "sspoisk", "allvideo", "svetacdn",
        "mirage", "veove", "hdrezka", "rezka", "lostfilm", "kubik", "rhs", "flim", "uploads",
    ];
    RU_KEYS.iter().any(|k| low.contains(k))
        || name_or_host
            .chars()
            .any(|c| ('\u{0400}'..='\u{04FF}').contains(&c))
}

fn origin_and_referer_for(url: &str) -> Option<(String, String)> {
    let (scheme, rest) = url.split_once("://")?;
    let host = rest.split('/').next()?.trim();
    if host.is_empty() {
        return None;
    }
    let origin = format!("{scheme}://{host}");
    let referer = format!("{origin}/");
    Some((origin, referer))
}

fn append_tv_season_episode(url: &str, req: &CinemaResolveRequest) -> String {
    if req.media_type != CinemaMediaType::Tv {
        return url.to_string();
    }
    let (Some(s), Some(e)) = (req.season, req.episode) else {
        return url.to_string();
    };
    let lower = url.to_ascii_lowercase();
    if lower.contains("season=") || lower.contains("episode=") {
        return url.to_string();
    }
    let sep = if url.contains('?') { '&' } else { '?' };
    format!("{url}{sep}season={s}&episode={e}")
}

fn clean_meta_field(raw: Option<&str>) -> Option<String> {
    let s = raw?.trim();
    if s.is_empty() {
        return None;
    }
    let low = s.to_lowercase();
    if matches!(
        low.as_str(),
        "не указано" | "неизвестно" | "unknown" | "none" | "null" | "-" | "n/a"
    ) {
        return None;
    }
    Some(s.to_string())
}

fn build_api_request_urls(provider_url: &str, req: &CinemaResolveRequest) -> Vec<String> {
    let (_, _, base) = strip_entry_prefixes(provider_url);
    if !has_url_placeholders(base) {
        let sep = if base.contains('?') { '&' } else { '?' };
        let mut built = format!(
            "{base}{sep}tmdb_id={}&type={}&title={}&original_title={}&year={}&lang=ru",
            req.tmdb_id,
            req.media_type.as_str(),
            urlencoding::encode(&req.title),
            urlencoding::encode(&req.original_title),
            urlencoding::encode(&req.year),
        );
        if let Some(ref kp) = req.kp_id {
            if !kp.trim().is_empty() {
                built.push_str(&format!("&kp_id={}", urlencoding::encode(kp.trim())));
            }
        }
        if let Some(ref imdb) = req.imdb_id {
            if !imdb.trim().is_empty() {
                built.push_str(&format!("&imdb_id={}", urlencoding::encode(imdb.trim())));
            }
        }
        if req.media_type == CinemaMediaType::Tv {
            if let Some(s) = req.season {
                built.push_str(&format!("&season={s}"));
            }
            if let Some(e) = req.episode {
                built.push_str(&format!("&episode={e}"));
            }
        }
        return vec![built];
    }

    let has_imdb_ph = base.contains("{imdb_id}");
    let has_title_ph = base.contains("{title}");
    let imdb_val = req.imdb_id.as_deref().map(str::trim).unwrap_or("");
    let orig_val = req.original_title.trim();
    let title_val = req.title.trim();

    let mut urls: Vec<String> = Vec::new();
    let mut push_uniq = |u_opt: Option<String>| {
        if let Some(u) = u_opt {
            if !u.is_empty() && !urls.contains(&u) {
                urls.push(u);
            }
        }
    };

    // Для Kinobox/sspoisk-подобных API с `imdb={imdb_id}&title={title}`:
    // 1) если есть imdb_id -> сначала чистый `?imdb={imdb_id}` (без `title=` и пустых параметров);
    // 2) фолбэк (или основной запрос при отсутствии imdb_id) -> сначала оригинальное название
    //    `?title={original_title}`, затем локализованное `?title={title}`.
    if has_imdb_ph && has_title_ph {
        if !imdb_val.is_empty() {
            let mut imdb_req = req.clone();
            imdb_req.title = String::new();
            imdb_req.original_title = String::new();
            push_uniq(expand_url_placeholders(provider_url, &imdb_req));
        }
        if !orig_val.is_empty() {
            let mut orig_req = req.clone();
            orig_req.imdb_id = None;
            orig_req.kp_id = None;
            orig_req.title = orig_val.to_string();
            push_uniq(expand_url_placeholders(provider_url, &orig_req));
        }
        if !title_val.is_empty() && !title_val.eq_ignore_ascii_case(orig_val) {
            let mut loc_req = req.clone();
            loc_req.imdb_id = None;
            loc_req.kp_id = None;
            loc_req.title = title_val.to_string();
            push_uniq(expand_url_placeholders(provider_url, &loc_req));
        }
        return urls;
    }

    push_uniq(expand_url_placeholders(provider_url, req));
    urls
}

/// Парсит массив iframe-плееров вида `[{ "iframeUrl": "...", "type": "..." }]`
/// или объект `{"success": true, "data": [...]}` (реальный формат `sspoisk.ru/kinobox/index.php`)
/// с устойчивой типизированной десериализацией `Option<String>` (терпит `null` в `translation`,
/// `quality` и `iframeUrl`, а также экранированные слеши `https:\/\/...`).
pub(crate) fn parse_iframe_players_array_detailed(
    val: &serde_json::Value,
    fallback_host: &str,
    req: Option<&CinemaResolveRequest>,
    decorate_lang_badge: bool,
) -> Vec<CinemaSourceEntry> {
    let items: Vec<KinoboxPlayerItem> = if let Ok(arr) = serde_json::from_value::<Vec<KinoboxPlayerItem>>(val.clone()) {
        arr
    } else if let Ok(env) = serde_json::from_value::<KinoboxEnvelope>(val.clone()) {
        if !env.data.is_empty() {
            env.data
        } else {
            env.players
        }
    } else {
        let Some(raw_arr) = val
            .as_array()
            .or_else(|| val.get("data").and_then(|v| v.as_array()))
            .or_else(|| val.get("players").and_then(|v| v.as_array()))
        else {
            return Vec::new();
        };
        raw_arr
            .iter()
            .filter_map(|it| serde_json::from_value::<KinoboxPlayerItem>(it.clone()).ok())
            .collect()
    };

    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for (idx, item) in items.into_iter().enumerate() {
        let raw_url = item.iframe_url.as_deref().map(str::trim).unwrap_or("");
        let mut norm_url = if raw_url.starts_with("//") {
            format!("https:{raw_url}")
        } else {
            raw_url.to_string()
        };
        if !(norm_url.starts_with("http://") || norm_url.starts_with("https://")) {
            continue;
        }
        if let Some(r) = req {
            norm_url = append_tv_season_episode(&norm_url, r);
        }
        if !seen.insert(norm_url.clone()) {
            continue;
        }

        let base_type = item
            .player_type
            .or(item.name)
            .or(item.source)
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| format!("{fallback_host} #{}", idx + 1));

        let quality = clean_meta_field(item.quality.as_deref());
        let translation = clean_meta_field(item.translation.as_deref());

        let is_ru = decorate_lang_badge
            || is_russian_balancer_name(&base_type)
            || is_russian_balancer_name(fallback_host)
            || translation
                .as_deref()
                .map(is_russian_balancer_name)
                .unwrap_or(false);

        let details = match (&quality, &translation) {
            (Some(q), Some(t)) => {
                if t.to_lowercase().contains(&q.to_lowercase()) {
                    Some(t.clone())
                } else {
                    Some(format!("{q} • {t}"))
                }
            }
            (Some(q), None) => Some(q.clone()),
            (None, Some(t)) => Some(t.clone()),
            (None, None) => None,
        };

        let label = if decorate_lang_badge {
            let prefix = if is_ru { "RU • " } else { "EN • " };
            match details {
                Some(d) => format!("{prefix}{base_type} ({d})"),
                None => format!("{prefix}{base_type}"),
            }
        } else {
            match details {
                Some(d) => format!("{base_type} ({d})"),
                None => base_type,
            }
        };

        out.push(CinemaSourceEntry {
            label,
            url: norm_url,
            is_hls: false,
            is_iframe: true,
            unavailable: false,
            status_note: String::new(),
            is_russian: is_ru,
            from_api: decorate_lang_badge,
        });
    }
    out
}

/// Обратно совместимая обёртка парсера массива iframe-плееров для unit-тестов.
#[cfg(test)]
pub(crate) fn parse_iframe_players_array(
    val: &serde_json::Value,
    fallback_host: &str,
) -> Vec<CinemaSourceEntry> {
    parse_iframe_players_array_detailed(val, fallback_host, None, false)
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
        Vec::new(),
    )
    .ok_or_else(|| "Не удалось подготовить прямой поток".to_string())
}

async fn fetch_provider_json(
    url: &str,
    host_lbl: &str,
    base_for_log: &str,
) -> Result<serde_json::Value, String> {
    let mut req_builder = crate::http_client::fast_search_client()
        .get(url)
        .header(USER_AGENT, WEB_UA)
        .header(reqwest::header::ACCEPT, "application/json");
    if let Some((origin, referer)) = origin_and_referer_for(url) {
        req_builder = req_builder
            .header(reqwest::header::ORIGIN, origin)
            .header(REFERER, referer);
    }
    let resp = match tokio::time::timeout(PROVIDER_TIMEOUT, req_builder.send()).await {
        Ok(Ok(r)) => r,
        Ok(Err(e)) => {
            eprintln!("[Cinema] provider=CustomJSON url={base_for_log} status=net_err({e})");
            return Err(format!("API {host_lbl}: ошибка сети"));
        }
        Err(_) => {
            eprintln!("[Cinema] provider=CustomJSON url={base_for_log} status=timeout_12s");
            return Err(format!("API {host_lbl}: таймаут (12с)"));
        }
    };
    let sc = resp.status().as_u16();
    if sc != 200 {
        eprintln!("[Cinema] provider=CustomJSON url={base_for_log} status=HTTP_{sc}");
        return Err(format!("API {host_lbl}: HTTP {sc}"));
    }
    let body = match tokio::time::timeout(PROVIDER_TIMEOUT, resp.text()).await {
        Ok(Ok(t)) => t,
        Ok(Err(e)) => {
            eprintln!("[Cinema] provider=CustomJSON url={base_for_log} status=read_err({e})");
            return Err(format!("API {host_lbl}: ошибка чтения ответа"));
        }
        Err(_) => {
            eprintln!("[Cinema] provider=CustomJSON url={base_for_log} status=body_timeout");
            return Err(format!("API {host_lbl}: таймаут чтения ответа"));
        }
    };
    serde_json::from_str::<serde_json::Value>(&body).map_err(|e| {
        eprintln!("[Cinema] provider=CustomJSON url={base_for_log} status=json_err({e})");
        format!("API {host_lbl}: некорректный JSON")
    })
}

async fn resolve_via_custom_provider(
    req: &CinemaResolveRequest,
    provider_url: &str,
    idx: usize,
) -> (Option<ResolvedCinemaStream>, Option<String>) {
    let (media_filter, force_json, base) = strip_entry_prefixes(provider_url);
    if let Some(expected_mt) = media_filter {
        if expected_mt != req.media_type {
            return (None, None);
        }
    }
    if !(base.starts_with("http://") || base.starts_with("https://")) {
        return (None, None);
    }
    let host_lbl = short_host_label(base, idx);
    let is_json_api = looks_like_json_api_url(base, force_json);

    if !is_json_api {
        let Some(iframe_url) = expand_url_placeholders(provider_url, req) else {
            return (None, None);
        };
        let is_ru = is_russian_balancer_name(&host_lbl) || is_russian_balancer_name(&iframe_url);
        let tagged_lbl = if is_ru {
            format!("RU • {host_lbl}")
        } else {
            format!("EN • {host_lbl}")
        };
        eprintln!("[Cinema] provider=CustomIframe({tagged_lbl}) url={iframe_url} status=ok");
        let mut stream = build_iframe_only_stream(iframe_url, tagged_lbl, Vec::new());
        if let Some(first) = stream.sources.first_mut() {
            first.is_russian = is_ru;
            first.from_api = false;
        }
        return (Some(stream), None);
    }

    let candidate_urls = build_api_request_urls(provider_url, req);
    if candidate_urls.is_empty() {
        return (
            None,
            Some(format!(
                "API {host_lbl}: не удалось сформировать URL (нет imdb_id/title)"
            )),
        );
    }

    let mut active_url = candidate_urls[0].clone();
    let mut raw_json: Option<serde_json::Value> = None;
    let mut array_players: Vec<CinemaSourceEntry> = Vec::new();
    let mut last_err: Option<String> = None;

    for try_url in candidate_urls {
        match fetch_provider_json(&try_url, &host_lbl, base).await {
            Ok(j) => {
                let players =
                    parse_iframe_players_array_detailed(&j, &host_lbl, Some(req), true);
                if !players.is_empty() {
                    array_players = players;
                    active_url = try_url;
                    raw_json = Some(j);
                    break;
                }
                if raw_json.is_none() {
                    raw_json = Some(j);
                }
            }
            Err(err_msg) => {
                last_err = Some(err_msg);
            }
        }
    }

    if !array_players.is_empty() {
        let first = array_players[0].clone();
        let rest = array_players.into_iter().skip(1).collect();
        eprintln!(
            "[Cinema] provider=CustomJSONArray({host_lbl}) url={active_url} status=ok first={}",
            first.label
        );
        let mut stream = build_iframe_only_stream(first.url.clone(), first.label.clone(), rest);
        if let Some(s0) = stream.sources.first_mut() {
            s0.is_russian = first.is_russian;
            s0.from_api = first.from_api;
        }
        return (Some(stream), None);
    }

    let Some(raw_json) = raw_json else {
        return (None, last_err);
    };

    let Ok(parsed) = serde_json::from_value::<ProviderJsonResponse>(raw_json) else {
        let id_hint = req
            .imdb_id
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .map(|id| format!("imdb={id}"))
            .unwrap_or_else(|| format!("title={}", req.title));
        return (
            None,
            Some(
                last_err.unwrap_or_else(|| {
                    format!("API {host_lbl} вернул 0 RU-источников для {id_hint}")
                }),
            ),
        );
    };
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
        .unwrap_or_else(|| host_lbl.clone());
    let iframe_fallback = parsed
        .iframe_url
        .or(parsed.embed_url)
        .map(|s| s.trim().to_string())
        .filter(|s| s.starts_with("http://") || s.starts_with("https://"));

    if translations.is_empty() {
        if let Some(iframe_u) = iframe_fallback {
            eprintln!("[Cinema] provider=CustomJSON({host_lbl}) url={base} status=ok_iframe");
            let mut stream = build_iframe_only_stream(
                iframe_u,
                format!("RU • {source_label}"),
                Vec::new(),
            );
            if let Some(s0) = stream.sources.first_mut() {
                s0.is_russian = true;
                s0.from_api = true;
            }
            return (Some(stream), None);
        }
        let id_hint = req
            .imdb_id
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .map(|id| format!("imdb={id}"))
            .unwrap_or_else(|| format!("title={}", req.title));
        return (
            None,
            Some(
                last_err.unwrap_or_else(|| {
                    format!("API {host_lbl} вернул 0 RU-источников для {id_hint}")
                }),
            ),
        );
    }

    let mut extra_sources = Vec::new();
    if let Some(first_v) = translations.first().and_then(|t| t.variants.first()) {
        extra_sources.push(CinemaSourceEntry {
            label: source_label.clone(),
            url: first_v.url.clone(),
            is_hls: first_v.is_hls,
            is_iframe: false,
            unavailable: false,
            status_note: String::new(),
            is_russian: translations.first().map(|t| t.is_russian).unwrap_or(true),
            from_api: true,
        });
    }
    if let Some(iframe_u) = iframe_fallback {
        extra_sources.push(CinemaSourceEntry {
            label: format!("RU • {source_label} • Iframe"),
            url: iframe_u,
            is_hls: false,
            is_iframe: true,
            unavailable: false,
            status_note: String::new(),
            is_russian: true,
            from_api: true,
        });
    }

    eprintln!(
        "[Cinema] provider=CustomJSON({host_lbl}) url={base} status=ok translations={}",
        translations.len()
    );
    (
        finalize_translations_and_subtitles(translations, subtitles, source_label, extra_sources),
        None,
    )
}

/// Разбирает содержимое файла `default_providers.txt` (по одной строке на провайдер,
/// игнорируя пустые строки и комментарии `#`).
pub(crate) fn parse_default_providers_str(raw: &str) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let stripped = strip_entry_prefixes(trimmed).2;
        if (stripped.starts_with("http://") || stripped.starts_with("https://"))
            && seen.insert(trimmed.to_string())
        {
            out.push(trimmed.to_string());
        }
    }
    out
}

/// Возвращает список дефолтных провайдеров, встроенный на этапе компиляции из `src/cinema/default_providers.txt`.
pub fn default_providers() -> Vec<String> {
    parse_default_providers_str(include_str!("default_providers.txt"))
}

// ---------------------------------------------------------------- удалённый список провайдеров

/// URL списка провайдеров, зашитый на этапе компиляции (`CINEMA_PROVIDERS_URL` в CI).
/// Пользовательский URL из настроек имеет приоритет над ним.
const BUILD_PROVIDERS_URL: Option<&'static str> = option_env!("CINEMA_PROVIDERS_URL");

const PROVIDERS_LIST_TIMEOUT: Duration = Duration::from_secs(5);

#[cfg(not(test))]
fn remote_providers_cache_path() -> std::path::PathBuf {
    crate::cinema::cinema_dir().join("remote_providers.txt")
}

/// В тестах кэш изолирован во временной директории (не зависит от локального remote_providers.txt).
#[cfg(test)]
fn remote_providers_cache_path() -> std::path::PathBuf {
    std::env::temp_dir().join("spotirust_test_isolated_dir").join("remote_providers.txt")
}

fn remote_providers_mem() -> &'static RwLock<Vec<String>> {
    static MEM: OnceLock<RwLock<Vec<String>>> = OnceLock::new();
    MEM.get_or_init(|| RwLock::new(Vec::new()))
}

fn normalize_http_url(raw: &str) -> Option<String> {
    let trimmed = raw
        .trim()
        .trim_matches('"')
        .trim_matches('\'')
        .trim();
    if !trimmed.is_empty() && (trimmed.starts_with("https://") || trimmed.starts_with("http://")) {
        Some(trimmed.to_string())
    } else {
        None
    }
}

/// Чистая функция выбора эффективного URL списка провайдеров (удобна для unit-тестов):
/// 1) пользовательский URL из настроек (если непустой);
/// 2) runtime переменная окружения `CINEMA_PROVIDERS_URL` (если непустая);
/// 3) compile-time `option_env!("CINEMA_PROVIDERS_URL")` (вшитая в CI при сборке).
pub fn providers_list_url_from_sources(
    user_url: &str,
    runtime_env: Option<&str>,
    build_env: Option<&str>,
) -> Option<String> {
    if let Some(u) = normalize_http_url(user_url) {
        return Some(u);
    }
    if let Some(u) = runtime_env.and_then(normalize_http_url) {
        return Some(u);
    }
    build_env.and_then(normalize_http_url)
}

/// Эффективный URL удалённого списка провайдеров: пользовательский из настроек,
/// иначе runtime `CINEMA_PROVIDERS_URL`, иначе дефолтный `CINEMA_PROVIDERS_URL`, зашитый при сборке.
pub fn providers_list_url(user_url: &str) -> Option<String> {
    let runtime_env = std::env::var("CINEMA_PROVIDERS_URL").ok();
    providers_list_url_from_sources(user_url, runtime_env.as_deref(), BUILD_PROVIDERS_URL)
}

/// Последний успешно загруженный удалённый список провайдеров
/// (сначала память, затем кэш-файл рядом с конфигом — одинаково на Windows и iOS).
pub fn cached_remote_providers() -> Vec<String> {
    if let Ok(g) = remote_providers_mem().read() {
        if !g.is_empty() {
            return g.clone();
        }
    }
    let Ok(raw) = std::fs::read_to_string(remote_providers_cache_path()) else {
        return Vec::new();
    };
    let list = parse_default_providers_str(&raw);
    if !list.is_empty() {
        if let Ok(mut g) = remote_providers_mem().write() {
            *g = list.clone();
        }
    }
    list
}

/// Добавляет cache-buster `?_ts=<unix_ts>` (или `&_ts=<unix_ts>`), чтобы CDN
/// (`gist.githubusercontent.com`) не отдавал устаревшую кэшированную версию списка провайдеров.
pub fn append_cache_buster(url: &str, ts: u64) -> String {
    let sep = if url.contains('?') { '&' } else { '?' };
    format!("{url}{sep}_ts={ts}")
}

/// Асинхронно загружает список провайдеров по URL (таймаут 5с) с cache-buster `?_ts=...`,
/// парсит его общим построчным парсером (сохраняя `api:`, `movie:`, `tv:`) и кэширует на диск.
pub async fn refresh_remote_providers(user_url: &str) -> Result<usize, String> {
    let url = providers_list_url(user_url).ok_or_else(|| {
        "URL списка провайдеров не задан: укажи его в настройках или собери приложение с CINEMA_PROVIDERS_URL".to_string()
    })?;
    let fetch_url = append_cache_buster(&url, crate::cinema::now_unix_secs());
    let resp = tokio::time::timeout(
        PROVIDERS_LIST_TIMEOUT,
        crate::http_client::fast_search_client()
            .get(&fetch_url)
            .header(USER_AGENT, WEB_UA)
            .header(reqwest::header::CACHE_CONTROL, "no-cache")
            .header(reqwest::header::PRAGMA, "no-cache")
            .send(),
    )
    .await
    .map_err(|_| "Таймаут загрузки списка провайдеров (5с)".to_string())?
    .map_err(|e| format!("Не удалось загрузить список провайдеров: {e}"))?;
    let status = resp.status().as_u16();
    if status >= 400 {
        return Err(format!("Сервер списка провайдеров ответил HTTP {status}"));
    }
    let text = resp
        .text()
        .await
        .map_err(|e| format!("Не удалось прочитать ответ сервера: {e}"))?;
    let list = parse_default_providers_str(&text);
    if list.is_empty() {
        return Err("Удалённый список провайдеров пуст или не содержит URL".to_string());
    }
    let _ = std::fs::write(remote_providers_cache_path(), &text);
    if let Ok(mut g) = remote_providers_mem().write() {
        *g = list.clone();
    }
    Ok(list.len())
}

/// Собирает итоговый список провайдеров: ручной `cinema_provider_url` ->
/// кэшированный удалённый список -> встроенный `default_providers.txt`.
fn effective_provider_urls(custom_provider_urls: &str) -> Vec<String> {
    let mut urls = parse_provider_urls(custom_provider_urls);
    if urls.is_empty() {
        urls = cached_remote_providers();
    }
    if urls.is_empty() {
        urls = default_providers();
    }
    urls
}

/// Быстрая проверка доступности одного источника (таймаут 3.5с):
/// домен не отвечает / таймаут / HTTP 403/404/5xx / пустой ответ => `Err(reason)`.
async fn probe_single_url(url: &str) -> Result<(), String> {
    let trimmed = url.trim();
    if trimmed.is_empty() {
        return Err("пустой URL".to_string());
    }
    if trimmed.starts_with("http://127.0.0.1:") && trimmed.contains("/stream") {
        // Локальный прокси-поток уже проверен на этапе резолва прямого потока.
        return Ok(());
    }
    let resp = tokio::time::timeout(
        PROBE_TIMEOUT,
        crate::http_client::fast_search_client()
            .get(trimmed)
            .header(USER_AGENT, WEB_UA)
            .header(reqwest::header::ACCEPT, "text/html,application/xhtml+xml,application/json,*/*;q=0.8")
            .send(),
    )
    .await
    .map_err(|_| "таймаут".to_string())?
    .map_err(|_| "не отвечает".to_string())?;

    let status = resp.status().as_u16();
    if status >= 400 {
        return Err(format!("HTTP {status}"));
    }

    // Проверяем, что сервер реально отдал непустое тело ответа (читаем только первый чанк).
    let mut resp = resp;
    let first_chunk = tokio::time::timeout(Duration::from_millis(2000), resp.chunk())
        .await
        .map_err(|_| "таймаут ответа".to_string())?
        .map_err(|_| "ошибка чтения".to_string())?;

    match first_chunk {
        Some(bytes) if !bytes.is_empty() => {
            if bytes.iter().all(|b| b.is_ascii_whitespace()) {
                let next_chunk = tokio::time::timeout(Duration::from_millis(1000), resp.chunk())
                    .await
                    .ok()
                    .and_then(|r| r.ok())
                    .flatten();
                if next_chunk.map(|b| b.iter().all(|c| c.is_ascii_whitespace())).unwrap_or(true) {
                    return Err("пустой ответ".to_string());
                }
            }
            Ok(())
        }
        _ => Err("пустой ответ".to_string()),
    }
}

/// Параллельно проверяет доступность не-API источников (таймаут 3.5с каждый).
/// ВАЖНО: источники, уже полученные от `api:` (`from_api == true`, например ALLOHA/COLLAPS/TURBO/KODIK),
/// НЕ проверяются жёстким серверным HTTP-запросом (балансеры часто отдают 403 без браузерного Referer/cookies),
/// а сразу идут первыми в списке как доступные!
pub async fn probe_and_rank_sources(sources: Vec<CinemaSourceEntry>) -> Vec<CinemaSourceEntry> {
    if sources.is_empty() {
        return sources;
    }

    let mut api_sources: Vec<CinemaSourceEntry> = Vec::new();
    let mut to_probe: Vec<CinemaSourceEntry> = Vec::new();
    for mut src in sources {
        if src.from_api {
            src.unavailable = false;
            src.status_note.clear();
            api_sources.push(src);
        } else {
            to_probe.push(src);
        }
    }

    let futs = to_probe.iter().map(|s| probe_single_url(&s.url));
    let results = join_all(futs).await;

    let mut alive_ru_other: Vec<CinemaSourceEntry> = Vec::new();
    let mut alive_en: Vec<CinemaSourceEntry> = Vec::new();
    let mut dead_ru: Vec<CinemaSourceEntry> = Vec::new();
    let mut dead_en: Vec<CinemaSourceEntry> = Vec::new();

    for (mut src, res) in to_probe.into_iter().zip(results.into_iter()) {
        match res {
            Ok(()) => {
                src.unavailable = false;
                src.status_note.clear();
                if src.is_russian {
                    alive_ru_other.push(src);
                } else {
                    alive_en.push(src);
                }
            }
            Err(reason) => {
                eprintln!(
                    "[Cinema] probe dead label={} url={} reason={reason}",
                    src.label, src.url
                );
                src.unavailable = true;
                src.status_note = reason;
                if src.is_russian {
                    dead_ru.push(src);
                } else {
                    dead_en.push(src);
                }
            }
        }
    }

    let mut out = Vec::with_capacity(
        api_sources.len() + alive_ru_other.len() + alive_en.len() + dead_ru.len() + dead_en.len(),
    );
    out.extend(api_sources);
    out.extend(alive_ru_other);
    out.extend(alive_en);
    out.extend(dead_ru);
    out.extend(dead_en);
    out
}

fn test_movie_request() -> CinemaResolveRequest {
    CinemaResolveRequest {
        tmdb_id: 550,
        imdb_id: Some("tt0137523".to_string()),
        kp_id: Some("361".to_string()),
        title: "Бойцовский клуб".to_string(),
        original_title: "Fight Club".to_string(),
        year: "1999".to_string(),
        media_type: CinemaMediaType::Movie,
        season: None,
        episode: None,
    }
}

fn test_tv_request() -> CinemaResolveRequest {
    CinemaResolveRequest {
        tmdb_id: 1396,
        imdb_id: Some("tt0903747".to_string()),
        kp_id: Some("404900".to_string()),
        title: "Во все тяжкие".to_string(),
        original_title: "Breaking Bad".to_string(),
        year: "2008".to_string(),
        media_type: CinemaMediaType::Tv,
        season: Some(1),
        episode: Some(1),
    }
}

async fn probe_provider_line(line: &str, _idx: usize) -> bool {
    let (media_filter, force_json, base) = strip_entry_prefixes(line);
    if !(base.starts_with("http://") || base.starts_with("https://")) {
        return false;
    }
    // Строки `api:` / `json:` НИКОГДА не удаляются проверкой доступности: агрегаторы
    // работают дольше 3.5с и возвращают RU-балансеры, которые требуют браузерный iframe.
    if looks_like_json_api_url(base, force_json) {
        return true;
    }
    let req = match media_filter {
        Some(CinemaMediaType::Tv) => test_tv_request(),
        _ => {
            if base.contains("{season}") || base.contains("{{season}}") {
                test_tv_request()
            } else {
                test_movie_request()
            }
        }
    };
    let Some(expanded) = expand_url_placeholders(line, &req) else {
        return false;
    };
    probe_single_url(&expanded).await.is_ok()
}

/// Прогоняет текущий список провайдеров на тестовых тайтлах (фильм + сериал) параллельно (таймаут 3.5с),
/// удаляет нерабочие URL и при работе с кэшем удалённого списка сразу сохраняет очищенный список.
pub async fn prune_dead_providers(
    custom_provider_urls: &str,
    providers_url: &str,
) -> Result<PruneProvidersReport, String> {
    let custom = parse_provider_urls(custom_provider_urls);
    let (lines, used_custom_list) = if !custom.is_empty() {
        (custom, true)
    } else {
        let mut cached = cached_remote_providers();
        if cached.is_empty() && providers_list_url(providers_url).is_some() {
            let _ = refresh_remote_providers(providers_url).await;
            cached = cached_remote_providers();
        }
        if cached.is_empty() {
            return Err("Список провайдеров пуст — сначала обнови список или добавь URL вручную.".to_string());
        }
        (cached, false)
    };

    let total = lines.len();
    let futs = lines
        .iter()
        .enumerate()
        .map(|(i, line)| probe_provider_line(line, i));
    let flags = join_all(futs).await;

    let kept_lines: Vec<String> = lines
        .into_iter()
        .zip(flags.into_iter())
        .filter_map(|(line, ok)| if ok { Some(line) } else { None })
        .collect();
    let alive_count = kept_lines.len();
    let removed_count = total.saturating_sub(alive_count);

    if !used_custom_list && alive_count > 0 {
        let cleaned_text = kept_lines.join("\n");
        let _ = std::fs::write(remote_providers_cache_path(), &cleaned_text);
        if let Ok(mut g) = remote_providers_mem().write() {
            *g = kept_lines.clone();
        }
    }

    Ok(PruneProvidersReport {
        kept_lines,
        alive_count,
        removed_count,
        used_custom_list,
    })
}

/// Главная точка входа модульного резолвера (с поддержкой флага `ru_only` — скрытия
/// англоязычных `movie:`/`tv:` фолбэков).
pub async fn resolve_cinema_stream_ex(
    req: CinemaResolveRequest,
    custom_provider_urls: &str,
    providers_url: &str,
    ru_only: bool,
) -> Result<ResolvedCinemaStream, String> {
    let mut urls = effective_provider_urls(custom_provider_urls);
    if urls.is_empty() && providers_list_url(providers_url).is_some() {
        // Кэш пуст — разово пробуем скачать удалённый список (5с таймаут).
        let _ = refresh_remote_providers(providers_url).await;
        urls = effective_provider_urls(custom_provider_urls);
    }
    if urls.is_empty() {
        urls = default_providers();
    }
    if urls.is_empty() {
        return Err("Провайдер видеопотоков не настроен. Открой «Провайдер / Настройки» и укажи URL JSON-провайдера, iframe-шаблон или URL удалённого списка провайдеров.".to_string());
    }

    let has_api_entry = urls.iter().any(|u| {
        let (_, force_json, base) = strip_entry_prefixes(u);
        looks_like_json_api_url(base, force_json)
    });

    let futs = urls
        .iter()
        .enumerate()
        .map(|(i, u)| resolve_via_custom_provider(&req, u, i));
    let raw_outcomes = join_all(futs).await;
    let mut results: Vec<ResolvedCinemaStream> = Vec::new();
    let mut api_diagnostics: Vec<String> = Vec::new();
    for (stream_opt, diag_opt) in raw_outcomes {
        if let Some(s) = stream_opt {
            results.push(s);
        }
        if let Some(d) = diag_opt {
            if !api_diagnostics.contains(&d) {
                api_diagnostics.push(d);
            }
        }
    }

    if results.is_empty() {
        if !api_diagnostics.is_empty() {
            return Err(format!(
                "Источники не найдены ({}). Попробуй «Обновить сейчас» или проверь настройки «Кино».",
                api_diagnostics.join("; ")
            ));
        }
        if !has_api_entry && ru_only {
            return Err("В списке провайдеров нет api: источников — нажми «Обновить сейчас» в «Провайдер / Настройки».".to_string());
        }
        return Err("Полное видео не найдено на балансерах. Попробуй сменить источник или проверить URL провайдеров в «Провайдер / Настройки».".to_string());
    }

    // Приоритет отдаём прямому `.m3u8`/`.mp4` потоку; среди iframe-источников RU (`api:`) всегда
    // идут в начале списка перед зарубежными резервами (`movie:`/`tv:`).
    let best_idx = results
        .iter()
        .position(|r| !r.primary_is_iframe)
        .or_else(|| {
            results
                .iter()
                .position(|r| r.sources.iter().any(|s| s.from_api && s.is_russian))
        })
        .or_else(|| {
            results
                .iter()
                .position(|r| r.sources.iter().any(|s| s.is_russian))
        })
        .unwrap_or(0);
    let mut primary = results[best_idx].clone();
    for (idx, other) in results.into_iter().enumerate() {
        if idx == best_idx {
            continue;
        }
        for src in other.sources {
            if !primary.sources.iter().any(|s| s.url == src.url) {
                primary.sources.push(src);
            }
        }
    }

    let has_ru_sources = primary.sources.iter().any(|s| s.is_russian);

    if ru_only {
        primary.sources.retain(|s| s.is_russian);
        if primary.sources.is_empty() {
            if !has_api_entry {
                return Err("В списке провайдеров нет api: источников — нажми «Обновить сейчас» в «Провайдер / Настройки».".to_string());
            }
            if !api_diagnostics.is_empty() {
                return Err(format!(
                    "{}. Отключи «Только русская озвучка» для зарубежных резервов.",
                    api_diagnostics.join("; ")
                ));
            }
            let id_hint = req
                .imdb_id
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .map(|id| format!("imdb={id}"))
                .unwrap_or_else(|| format!("title={}", req.title));
            return Err(format!(
                "API вернул 0 RU-источников для {id_hint}. Отключи «Только русская озвучка», чтобы показать зарубежные источники."
            ));
        }
    }

    primary.sources = probe_and_rank_sources(primary.sources).await;
    if let Some(first) = primary.sources.first().cloned() {
        primary.primary_url = first.url;
        primary.is_hls = first.is_hls;
        primary.primary_is_iframe = first.is_iframe;
        primary.source_label = first.label;
    }

    if !has_ru_sources {
        if !has_api_entry {
            primary.api_warning = Some(
                "В списке провайдеров нет api: источников — нажми «Обновить сейчас»".to_string(),
            );
        } else if !api_diagnostics.is_empty() {
            primary.api_warning = Some(api_diagnostics.join("; "));
        }
    }

    Ok(primary)
}

/// Главная точка входа модульного резолвера (параллельный опрос всех подключённых провайдеров,
/// таймаут `12s`, параллельная проверка доступности источников 3.5с, приоритет RU озвучек).
#[allow(dead_code)]
pub async fn resolve_cinema_stream(
    req: CinemaResolveRequest,
    custom_provider_urls: &str,
    providers_url: &str,
) -> Result<ResolvedCinemaStream, String> {
    resolve_cinema_stream_ex(req, custom_provider_urls, providers_url, false).await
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
            Vec::new(),
        )
        .unwrap();
        assert_eq!(res_en.translations[0].label, "Оригинал");
        assert_eq!(res_en.default_subtitle_idx, Some(1));
    }

    #[test]
    fn parses_multiple_provider_urls_and_expands_iframe_templates() {
        let parsed = parse_provider_urls(
            "https://p1.example.org/api ; https://p2.example.org/embed/{imdb_id}\nhttps://p1.example.org/api",
        );
        assert_eq!(
            parsed,
            vec![
                "https://p1.example.org/api",
                "https://p2.example.org/embed/{imdb_id}"
            ]
        );

        let req = CinemaResolveRequest {
            tmdb_id: 66732,
            imdb_id: Some("tt4574334".into()),
            kp_id: Some("915196".into()),
            title: "Stranger Things".into(),
            original_title: "Stranger Things".into(),
            year: "2016".into(),
            media_type: CinemaMediaType::Tv,
            season: Some(1),
            episode: Some(2),
        };
        let url = expand_custom_iframe_template(
            "https://player.example.org/embed/{type}/{imdb_id}?s={season}&e={episode}&y={year}",
            &req,
        )
        .unwrap();
        assert_eq!(
            url,
            "https://player.example.org/embed/tv/tt4574334?s=1&e=2&y=2016"
        );
        assert!(expand_custom_iframe_template("https://api.example.org/resolve", &req).is_none());

        // Для фильмов `season` и `episode` строго исключаются, а кириллица percent-кодируется!
        let movie_req = CinemaResolveRequest {
            tmdb_id: 603,
            imdb_id: Some("tt0133093".into()),
            kp_id: None,
            title: "Матрица".into(),
            original_title: "The Matrix".into(),
            year: "1999".into(),
            media_type: CinemaMediaType::Movie,
            season: Some(1),
            episode: Some(1),
        };
        let encoded_api = expand_url_placeholders(
            "https://example.org/api/players?imdb={imdb_id}&title={title}&season={season}&episode={episode}",
            &movie_req,
        )
        .unwrap();
        assert_eq!(
            encoded_api,
            "https://example.org/api/players?imdb=tt0133093&title=%D0%9C%D0%B0%D1%82%D1%80%D0%B8%D1%86%D0%B0"
        );
        assert!(expand_url_placeholders(
            "https://example.org/embed/tv/{tmdb_id}/{season}/{episode}",
            &movie_req
        )
        .is_none());
        assert_eq!(
            expand_url_placeholders("movie:https://example.org/embed/movie/{tmdb_id}", &movie_req)
                .as_deref(),
            Some("https://example.org/embed/movie/603")
        );
        assert!(expand_url_placeholders("tv:https://example.org/embed/tv/{tmdb_id}", &movie_req).is_none());
    }

    #[test]
    fn parses_json_array_of_iframe_players_skipping_empty_urls() {
        let payload = serde_json::json!([
            { "type": "ProviderA", "iframeUrl": "https://a.example.org/embed/1" },
            { "type": "EmptyOne", "iframeUrl": "" },
            { "type": "ProviderB", "iframeUrl": "//b.example.org/embed/2" },
            { "type": "NullOne", "iframeUrl": null }
        ]);
        let entries = parse_iframe_players_array(&payload, "fallback.org");
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].label, "ProviderA");
        assert_eq!(entries[0].url, "https://a.example.org/embed/1");
        assert!(entries[0].is_iframe);
        assert_eq!(entries[1].label, "ProviderB");
        assert_eq!(entries[1].url, "https://b.example.org/embed/2");
    }

    #[test]
    fn parses_compile_time_default_providers_skipping_comments_and_blanks() {
        assert!(default_providers().is_empty());
        let sample = "\n# comment line\n  # indented comment\nhttps://api.example.org/players?imdb={imdb_id}\nmovie:https://embed.example.org/m/{tmdb_id}\ntv:https://embed.example.org/t/{tmdb_id}/{season}/{episode}\nhttps://api.example.org/players?imdb={imdb_id}\nnot-a-url\n";
        let list = parse_default_providers_str(sample);
        assert_eq!(
            list,
            vec![
                "https://api.example.org/players?imdb={imdb_id}",
                "movie:https://embed.example.org/m/{tmdb_id}",
                "tv:https://embed.example.org/t/{tmdb_id}/{season}/{episode}",
            ]
        );
    }

    #[tokio::test]
    async fn never_falls_back_to_youtube_and_resolves_parallel_iframe_templates() {
        let req = CinemaResolveRequest {
            tmdb_id: 66732,
            imdb_id: Some("tt4574334".into()),
            kp_id: None,
            title: "Stranger Things".into(),
            original_title: "Stranger Things".into(),
            year: "2016".into(),
            media_type: CinemaMediaType::Tv,
            season: Some(1),
            episode: Some(1),
        };
        // Без настроенных провайдеров не подменяет фильм трейлером
        let err = resolve_cinema_stream(req.clone(), "", "").await.unwrap_err();
        assert!(err.contains("Провайдер"));

        // При нескольких iframe-шаблонах возвращает все источники для переключения над плеером
        let res = resolve_cinema_stream(
            req,
            "https://mirror1.example.org/embed/{imdb_id}?s={season}&e={episode};https://mirror2.example.org/player/{tmdb_id}",
            "",
        )
        .await
        .unwrap();
        assert!(res.primary_is_iframe);
        assert_eq!(res.sources.len(), 2);
        assert_eq!(
            res.primary_url,
            "https://mirror1.example.org/embed/tt4574334?s=1&e=1"
        );
        assert_eq!(
            res.sources[1].url,
            "https://mirror2.example.org/player/66732"
        );
    }

    #[tokio::test]
    async fn failing_api_source_does_not_drop_template_entries() {
        let req = CinemaResolveRequest {
            tmdb_id: 603,
            imdb_id: Some("tt0133093".into()),
            kp_id: None,
            title: "The Matrix".into(),
            original_title: "The Matrix".into(),
            year: "1999".into(),
            media_type: CinemaMediaType::Movie,
            season: None,
            episode: None,
        };
        let res = resolve_cinema_stream(
            req,
            "api:http://127.0.0.1:1/players?imdb={imdb_id}\nmovie:https://m1.example.org/e/{tmdb_id}\ntv:https://t1.example.org/e/{tmdb_id}/{season}/{episode}\nmovie:https://m2.example.org/e/{imdb_id}",
            "",
        )
        .await
        .unwrap();
        assert_eq!(res.sources.len(), 2);
        assert_eq!(res.primary_url, "https://m1.example.org/e/603");
    }

    #[test]
    fn providers_list_url_falls_back_from_empty_config_to_runtime_and_build_env() {
        assert_eq!(
            providers_list_url_from_sources(
                "  https://user.example.com/list.txt  ",
                Some("https://runtime.example.com/list.txt"),
                Some("https://build.example.com/list.txt"),
            )
            .as_deref(),
            Some("https://user.example.com/list.txt")
        );
        assert_eq!(
            providers_list_url_from_sources(
                "   ",
                Some("https://runtime.example.com/list.txt"),
                Some("https://build.example.com/list.txt"),
            )
            .as_deref(),
            Some("https://runtime.example.com/list.txt")
        );
        assert_eq!(
            providers_list_url_from_sources(
                "",
                Some("   "),
                Some(" \"https://build.example.com/list.txt\" "),
            )
            .as_deref(),
            Some("https://build.example.com/list.txt")
        );
        assert_eq!(providers_list_url_from_sources("", None, Some("   ")), None);
    }

    #[tokio::test]
    async fn probe_and_rank_moves_dead_sources_below_alive_ones() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpListener;

        async fn spawn_one_shot(response: &'static str) -> String {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let port = listener.local_addr().unwrap().port();
            tokio::spawn(async move {
                if let Ok((mut sock, _)) = listener.accept().await {
                    let mut buf = [0u8; 1024];
                    let _ = sock.read(&mut buf).await;
                    let _ = sock.write_all(response.as_bytes()).await;
                    let _ = sock.shutdown().await;
                }
            });
            format!("http://127.0.0.1:{port}/embed")
        }

        let dead_404 = spawn_one_shot("HTTP/1.1 404 Not Found\r\nContent-Length: 9\r\nConnection: close\r\n\r\nNot Found").await;
        let dead_empty = spawn_one_shot("HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").await;
        let alive_ok = spawn_one_shot("HTTP/1.1 200 OK\r\nContent-Length: 19\r\nConnection: close\r\n\r\n<html>player</html>").await;

        let sources = vec![
            CinemaSourceEntry {
                label: "dead404".into(),
                url: dead_404,
                is_hls: false,
                is_iframe: true,
                unavailable: false,
                status_note: String::new(),
                is_russian: false,
                from_api: false,
            },
            CinemaSourceEntry {
                label: "empty200".into(),
                url: dead_empty,
                is_hls: false,
                is_iframe: true,
                unavailable: false,
                status_note: String::new(),
                is_russian: false,
                from_api: false,
            },
            CinemaSourceEntry {
                label: "alive200".into(),
                url: alive_ok,
                is_hls: false,
                is_iframe: true,
                unavailable: false,
                status_note: String::new(),
                is_russian: false,
                from_api: false,
            },
        ];

        let ranked = probe_and_rank_sources(sources).await;
        assert_eq!(ranked.len(), 3);
        assert_eq!(ranked[0].label, "alive200");
        assert!(!ranked[0].unavailable);
        assert!(ranked[1].unavailable);
        assert!(ranked[2].unavailable);
    }

    #[test]
    fn parses_sspoisk_kinobox_format_with_ru_labels_and_tv_episode_params() {
        let payload = serde_json::json!({
            "success": true,
            "data": [
                {
                    "type": "ALLOHA",
                    "translation": "Дубляж",
                    "quality": "BDRip",
                    "iframeUrl": "https://alloha.example.org/embed/abc123"
                },
                {
                    "type": "COLLAPS",
                    "translation": "Не указано",
                    "quality": "FHD 1080p",
                    "iframeUrl": "https://collaps.example.org/watch?id=42"
                },
                {
                    "type": "TURBO",
                    "translation": "",
                    "quality": null,
                    "iframeUrl": "//turbo.example.org/frame/7"
                },
                {
                    "type": "KODIK",
                    "translation": "LostFilm",
                    "quality": "720p",
                    "iframeUrl": null
                }
            ]
        });
        let tv_req = CinemaResolveRequest {
            tmdb_id: 66732,
            imdb_id: Some("tt4574334".into()),
            kp_id: None,
            title: "Очень странные дела".into(),
            original_title: "Stranger Things".into(),
            year: "2016".into(),
            media_type: CinemaMediaType::Tv,
            season: Some(2),
            episode: Some(5),
        };
        let entries = parse_iframe_players_array_detailed(&payload, "sspoisk.ru", Some(&tv_req), true);
        assert_eq!(entries.len(), 3);
        assert_eq!(entries[0].label, "RU • ALLOHA (BDRip • Дубляж)");
        assert_eq!(entries[0].url, "https://alloha.example.org/embed/abc123?season=2&episode=5");
        assert!(entries[0].is_russian);
        assert!(entries[0].from_api);
        assert_eq!(entries[1].label, "RU • COLLAPS (FHD 1080p)");
        assert_eq!(entries[1].url, "https://collaps.example.org/watch?id=42&season=2&episode=5");
        assert_eq!(entries[2].label, "RU • TURBO");
        assert_eq!(entries[2].url, "https://turbo.example.org/frame/7?season=2&episode=5");
    }

    #[test]
    fn builds_sspoisk_primary_imdb_url_and_title_fallback_cleanly() {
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
        };
        let urls = build_api_request_urls(
            "api:https://sspoisk.ru/kinobox/index.php?kinopoisk={kp_id}&imdb={imdb_id}&title={title}",
            &req,
        );
        assert_eq!(
            urls,
            vec![
                "https://sspoisk.ru/kinobox/index.php?imdb=tt0133093",
                "https://sspoisk.ru/kinobox/index.php?title=The%20Matrix",
                "https://sspoisk.ru/kinobox/index.php?title=%D0%9C%D0%B0%D1%82%D1%80%D0%B8%D1%86%D0%B0",
            ]
        );

        let mut no_imdb = req;
        no_imdb.imdb_id = None;
        let urls2 = build_api_request_urls(
            "api:https://sspoisk.ru/kinobox/index.php?kinopoisk={kp_id}&imdb={imdb_id}&title={title}",
            &no_imdb,
        );
        assert_eq!(
            urls2,
            vec![
                "https://sspoisk.ru/kinobox/index.php?title=The%20Matrix",
                "https://sspoisk.ru/kinobox/index.php?title=%D0%9C%D0%B0%D1%82%D1%80%D0%B8%D1%86%D0%B0",
            ]
        );
    }

    #[test]
    fn parses_real_sspoisk_raw_json_with_nulls_and_escaped_slashes() {
        let raw_json = r#"{"success":true,"data":[{"type":"ALLOHA","translation":"LostFilm","quality":"BDRip","iframeUrl":"https:\/\/alloha.example.org\/embed\/tt0903747"},{"type":"COLLAPS","translation":null,"quality":"FHD 1080p","iframeUrl":"https:\/\/collaps.example.org\/watch?id=1396"},{"type":"TURBO","translation":"Не указано","quality":null,"iframeUrl":"\/\/turbo.example.org\/v\/55"},{"type":"KODIK","translation":"Кубик в Кубе","quality":"720p","iframeUrl":null}]}"#;
        let val: serde_json::Value = serde_json::from_str(raw_json).unwrap();
        let bb_req = CinemaResolveRequest {
            tmdb_id: 1396,
            imdb_id: Some("tt0903747".into()),
            kp_id: None,
            title: "Во все тяжкие".into(),
            original_title: "Breaking Bad".into(),
            year: "2008".into(),
            media_type: CinemaMediaType::Tv,
            season: Some(1),
            episode: Some(1),
        };
        let entries =
            parse_iframe_players_array_detailed(&val, "sspoisk.ru", Some(&bb_req), true);
        assert_eq!(entries.len(), 3);
        assert_eq!(entries[0].label, "RU • ALLOHA (BDRip • LostFilm)");
        assert_eq!(
            entries[0].url,
            "https://alloha.example.org/embed/tt0903747?season=1&episode=1"
        );
        assert!(entries[0].is_russian && entries[0].from_api);
        assert_eq!(entries[1].label, "RU • COLLAPS (FHD 1080p)");
        assert_eq!(
            entries[1].url,
            "https://collaps.example.org/watch?id=1396&season=1&episode=1"
        );
        assert!(entries[1].is_russian && entries[1].from_api);
        assert_eq!(entries[2].label, "RU • TURBO");
        assert_eq!(
            entries[2].url,
            "https://turbo.example.org/v/55?season=1&episode=1"
        );
        assert!(entries[2].is_russian && entries[2].from_api);
    }

    #[test]
    fn appends_cache_buster_cleanly_for_gist_urls() {
        assert_eq!(
            append_cache_buster("https://gist.githubusercontent.com/u/id/raw/p.txt", 1700000000),
            "https://gist.githubusercontent.com/u/id/raw/p.txt?_ts=1700000000"
        );
        assert_eq!(
            append_cache_buster("https://example.com/list.txt?v=1", 1700000000),
            "https://example.com/list.txt?v=1&_ts=1700000000"
        );
    }

    #[tokio::test]
    async fn api_ru_sources_are_never_killed_by_probe_and_stay_first() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpListener;

        async fn spawn_one_shot(response: &'static str) -> String {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let port = listener.local_addr().unwrap().port();
            tokio::spawn(async move {
                if let Ok((mut sock, _)) = listener.accept().await {
                    let mut buf = [0u8; 1024];
                    let _ = sock.read(&mut buf).await;
                    let _ = sock.write_all(response.as_bytes()).await;
                    let _ = sock.shutdown().await;
                }
            });
            format!("http://127.0.0.1:{port}/embed")
        }

        // Имитируем RU-балансер из api:, который на серверный GET отвечает 403, но в iframe работает
        let api_ru_403 = spawn_one_shot(
            "HTTP/1.1 403 Forbidden\r\nContent-Length: 9\r\nConnection: close\r\n\r\nForbidden",
        )
        .await;
        let en_ok = spawn_one_shot(
            "HTTP/1.1 200 OK\r\nContent-Length: 19\r\nConnection: close\r\n\r\n<html>player</html>",
        )
        .await;

        let sources = vec![
            CinemaSourceEntry {
                label: "EN • vidsrc.me".into(),
                url: en_ok,
                is_hls: false,
                is_iframe: true,
                unavailable: false,
                status_note: String::new(),
                is_russian: false,
                from_api: false,
            },
            CinemaSourceEntry {
                label: "RU • ALLOHA (BDRip)".into(),
                url: api_ru_403,
                is_hls: false,
                is_iframe: true,
                unavailable: false,
                status_note: String::new(),
                is_russian: true,
                from_api: true,
            },
        ];

        let ranked = probe_and_rank_sources(sources).await;
        assert_eq!(ranked.len(), 2);
        assert_eq!(ranked[0].label, "RU • ALLOHA (BDRip)");
        assert!(!ranked[0].unavailable);
        assert_eq!(ranked[1].label, "EN • vidsrc.me");
        assert!(!ranked[1].unavailable);
    }
    #[tokio::test]
    #[ignore = "live test: keyless Cinemeta catalog filters unreleased items and loads Stranger Things / Squid Game episodes"]
    async fn live_cinema_catalog_and_series_details() {
        let cat = crate::cinema::tmdb::fetch_netflix_catalog("", "RU", true)
            .await
            .expect("keyless Cinemeta catalog should load");
        assert!(
            !cat.trending.is_empty() && !cat.popular_movies.is_empty() && !cat.popular_tv.is_empty(),
            "catalog shelves must be non-empty"
        );
        assert!(cat.trending.iter().all(|i| !i.is_unreleased()));
        assert!(cat.new_releases.iter().all(|i| !i.is_unreleased()));

        for (imdb, title) in [("tt4574334", "Stranger Things"), ("tt10919420", "Squid Game")] {
            let stub = crate::cinema::CinemaItem {
                id: 0,
                media_type: CinemaMediaType::Tv,
                title: title.to_string(),
                original_title: title.to_string(),
                overview: String::new(),
                poster_url: String::new(),
                backdrop_url: String::new(),
                year: String::new(),
                release_date: String::new(),
                rating: 0.0,
                genres: Vec::new(),
                imdb_id: Some(imdb.to_string()),
                catalog_source: "cinemeta".to_string(),
            };
            let detail = crate::cinema::tmdb::fetch_detail("", &stub)
                .await
                .expect("Cinemeta detail should load");
            assert!(!detail.seasons.is_empty(), "{title} must have seasons");
            assert!(!detail.initial_episodes.is_empty(), "{title} must have episodes");
            eprintln!(
                "[LIVE SERIES] {title} ({imdb}): seasons={} eps_s1={}",
                detail.seasons.len(),
                detail.initial_episodes.len()
            );
        }
    }
}
