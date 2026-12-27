//! Доступ к медиатеке Spotify бесплатного аккаунта через внутренний API
//! веб-плеера (api-partner.spotify.com/pathfinder), в обход ограничений
//! официального Web API (403 для Development Mode / бесплатных аккаунтов).
//!
//! Сессия строится из cookie `sp_dc` (читается автоматически из браузера
//! или вставляется вручную), дальше всё происходит автоматически:
//! TOTP-токен -> user access token -> client token -> GraphQL-запросы.

use crate::auth::app_config_dir;
use crate::auth::WEB_UA;
use crate::spotify::{Album, Playlist, Track};
use hmac::{Hmac, Mac};
use rand::Rng;
use reqwest::header::{HeaderMap, HeaderValue, ACCEPT, AUTHORIZATION, CONTENT_TYPE, COOKIE, USER_AGENT};
use serde::{Deserialize, Serialize};
use sha1::Sha1;
use std::collections::HashMap;
use std::sync::OnceLock;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::sync::Mutex;

type HmacSha1 = Hmac<Sha1>;

const OPEN_PLAYER: &str = "https://open.spotify.com";
const CLIENTTOKEN_API: &str = "https://clienttoken.spotify.com/v1/clienttoken";
const GQL_URL: &str = "https://api-partner.spotify.com/pathfinder/v2/query";
const HASH_REGISTRY_URLS: &[&str] = &[
    "https://raw.githubusercontent.com/Jigen-Ohtsusuki/spotify-gql-registry/main/hashes.json",
    "https://francescograzioso.github.io/Meld/spotify-gql-hashes.json",
];

/// LIKED_ID — псевдо-плейлист «Liked Songs» (у Spotify это collection, не playlist)
pub const LIKED_ID: &str = "liked";

#[derive(Serialize, Deserialize, Default, Clone, Debug, PartialEq)]
pub struct WebSession {
    pub sp_dc: String,
}

fn web_session_path() -> std::path::PathBuf {
    crate::auth::spotify_dir().join("web_session.json")
}

fn legacy_web_session_path() -> std::path::PathBuf {
    app_config_dir().join("web_session.json")
}

pub fn load_saved_web_session() -> Option<WebSession> {
    let path = web_session_path();
    let legacy = legacy_web_session_path();
    let (data, from_legacy) = match std::fs::read_to_string(&path) {
        Ok(d) => (d, false),
        Err(_) => (std::fs::read_to_string(&legacy).ok()?, true),
    };
    let sess: WebSession = serde_json::from_str(&data).ok()?;
    if sess.sp_dc.trim().is_empty() {
        None
    } else {
        if from_legacy {
            save_web_session(&sess);
            let _ = std::fs::remove_file(&legacy);
        }
        Some(sess)
    }
}

pub fn save_web_session(sess: &WebSession) {
    if let Ok(json) = serde_json::to_string_pretty(sess) {
        let _ = std::fs::write(web_session_path(), json);
    }
}

pub fn clear_web_session() {
    let _ = std::fs::remove_file(web_session_path());
    let _ = std::fs::remove_file(legacy_web_session_path());
    let _ = std::fs::remove_dir_all(crate::auth::spotify_dir().join("browser_profile"));
    let _ = std::fs::remove_dir_all(app_config_dir().join("spotify_browser_profile"));
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn http_client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .user_agent(WEB_UA)
            .connect_timeout(Duration::from_secs(8))
            .timeout(Duration::from_secs(20))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new())
    })
}

// ---------------------------------------------------------------- TOTP

/// Секреты TOTP: {version -> (raw_secret_string)}.
/// Ключ HMAC = байты строки, где каждый char_code XOR (index%33+9),
/// затем все числа склеиваются в одну десятичную строку.
#[derive(Clone)]
struct TotpSecret {
    version: u32,
    /// char codes сырых символов секрета (до XOR)
    codes: Vec<u32>,
}

fn totp_key_bytes(codes: &[u32]) -> Vec<u8> {
    let s: String = codes
        .iter()
        .enumerate()
        .map(|(i, &c)| (c ^ ((i as u32 % 33) + 9)).to_string())
        .collect();
    s.into_bytes()
}

fn totp_code(key: &[u8], epoch_ms: u64) -> String {
    let counter = epoch_ms / 1000 / 30;
    let mut mac = <HmacSha1 as Mac>::new_from_slice(key).expect("hmac key");
    mac.update(&counter.to_be_bytes());
    let digest = mac.finalize().into_bytes();
    let offset = (digest[19] & 0x0f) as usize;
    let binary = u32::from_be_bytes([digest[offset], digest[offset + 1], digest[offset + 2], digest[offset + 3]])
        & 0x7fffffff;
    format!("{:06}", binary % 1_000_000)
}

/// Фолбэк-секреты, когда живой бандл прочитать не удалось.
/// v61 — сырой секрет из web-player bundle (mcp-spotify-free),
/// v12 — таблица DesktopSpotifyToken (BitChord).
fn fallback_totp_secrets() -> Vec<TotpSecret> {
    vec![
        TotpSecret {
            version: 61,
            codes: ",7/*F(\"rLJ2oxaKL^f+E1xvP@N".chars().map(|c| c as u32).collect(),
        },
        TotpSecret {
            version: 12,
            codes: vec![107, 81, 49, 57, 67, 93, 87, 81, 69, 67, 40, 93, 48, 50, 46, 91, 94, 113, 41, 47],
        },
    ]
}

fn unescape_js_string(body: &str) -> String {
    let mut out = String::with_capacity(body.len());
    let mut chars = body.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('t') => out.push('\t'),
            Some('b') => out.push('\u{8}'),
            Some('f') => out.push('\u{c}'),
            Some('v') => out.push('\u{b}'),
            Some('0') => out.push('\0'),
            Some(other) => out.push(other),
            None => break,
        }
    }
    out
}

fn secrets_in_bundle(bundle: &str) -> Vec<TotpSecret> {
    // {secret:'...',version:61} — берём новейшую версию.
    // regex-крейт не поддерживает look-around/backrefs, поэтому парсим вручную.
    let re_start = regex::Regex::new(r#"\{secret:(['"])"#).expect("secret regex");
    let re_tail = regex::Regex::new(r#"^\s*,\s*version:(\d+)\}"#).expect("version regex");
    let bytes = bundle.as_bytes();
    let mut found: Vec<TotpSecret> = Vec::new();

    for cap in re_start.captures_iter(bundle) {
        let quote = cap[1].as_bytes()[0];
        let body_start = cap.get(0).unwrap().end();
        let mut i = body_start;
        let mut body_end = None;
        while i < bytes.len() {
            match bytes[i] {
                b'\\' => i += 2,
                b if b == quote => {
                    body_end = Some(i);
                    break;
                }
                _ => i += 1,
            }
        }
        let Some(end) = body_end else { continue };
        let Some(tail) = re_tail.captures(&bundle[end + 1..]) else {
            continue;
        };
        found.push(TotpSecret {
            version: tail[1].parse().unwrap_or(0),
            codes: unescape_js_string(&bundle[body_start..end])
                .chars()
                .map(|c| c as u32)
                .collect(),
        });
    }

    found.sort_by_key(|s| std::cmp::Reverse(s.version));
    found
}

fn bundle_urls_from_html(html: &str) -> Vec<String> {
    let re = regex::Regex::new(
        r#"https://open\.spotifycdn\.com/cdn/build/web-player/web-player\.[0-9a-f]+\.js"#,
    )
    .expect("bundle regex");
    re.find_iter(html).map(|m| m.as_str().to_string()).collect()
}

async fn fetch_text(client: &reqwest::Client, url: &str) -> Option<String> {
    let resp = client.get(url).send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    resp.text().await.ok()
}

fn totp_cache() -> &'static Mutex<Option<(u64, Vec<TotpSecret>, String)>> {
    static CACHE: OnceLock<Mutex<Option<(u64, Vec<TotpSecret>, String)>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(None))
}

/// Читает свежие TOTP-секреты и clientVersion из живого web-player бандла.
/// Кэширует на 12 часов; при ошибке — жёстко зашитые фолбэки.
async fn web_player_info() -> (Vec<TotpSecret>, String) {
    const TTL_MS: u64 = 12 * 60 * 60 * 1000;
    {
        let guard = totp_cache().lock().await;
        if let Some((at, secrets, ver)) = guard.as_ref() {
            if now_ms().saturating_sub(*at) < TTL_MS {
                return (secrets.clone(), ver.clone());
            }
        }
    }

    let client = http_client();
    let mut secrets = Vec::new();
    let mut client_version = String::new();

    if let Some(html) = fetch_text(client, OPEN_PLAYER).await {
        // clientVersion из appServerConfig (base64 JSON)
        if let Some(cap) = regex::Regex::new(
            r#"<script id="appServerConfig" type="text/plain">([^<]+)</script>"#,
        )
        .ok()
        .and_then(|re| re.captures(&html).map(|c| c[1].to_string()))
        {
            use base64::Engine;
            if let Ok(json_bytes) = base64::engine::general_purpose::STANDARD.decode(&cap) {
                if let Ok(v) = serde_json::from_slice::<serde_json::Value>(&json_bytes) {
                    client_version = v["clientVersion"].as_str().unwrap_or("").to_string();
                }
            }
        }
        for url in bundle_urls_from_html(&html).into_iter().take(2) {
            if let Some(bundle) = fetch_text(client, &url).await {
                secrets = secrets_in_bundle(&bundle);
                if !secrets.is_empty() {
                    break;
                }
            }
        }
    }

    if secrets.is_empty() {
        secrets = fallback_totp_secrets();
    }
    if client_version.is_empty() {
        client_version = "1.3.7.2082.g27118464e36a".to_string();
    }

    *totp_cache().lock().await = Some((now_ms(), secrets.clone(), client_version.clone()));
    (secrets, client_version)
}

// ---------------------------------------------------------------- токены

struct AccessToken {
    token: String,
    expires_at_ms: u64,
    client_id: Option<String>,
}

fn token_cache() -> &'static Mutex<Option<(String, AccessToken)>> {
    static CACHE: OnceLock<Mutex<Option<(String, AccessToken)>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(None))
}

fn client_token_cache() -> &'static Mutex<Option<(String, String, u64)>> {
    static CACHE: OnceLock<Mutex<Option<(String, String, u64)>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(None))
}

#[derive(Deserialize)]
struct TokenResponse {
    #[serde(rename = "accessToken")]
    access_token: Option<String>,
    #[serde(rename = "accessTokenExpirationTimestampMs")]
    expires_ms: Option<u64>,
    #[serde(rename = "clientId")]
    client_id: Option<String>,
    #[serde(rename = "isAnonymous")]
    is_anonymous: Option<bool>,
    #[serde(rename = "totpVerExpired")]
    totp_ver_expired: Option<String>,
}

async fn mint_access_token(sp_dc: &str) -> Result<AccessToken, String> {
    let (secrets, _) = web_player_info().await;
    let client = http_client();

    for attempt in 0..2 {
        let secret = secrets.first();
        let Some(secret) = secret else {
            return Err("Не удалось получить TOTP-секрет Spotify.".into());
        };
        let code = totp_code(&totp_key_bytes(&secret.codes), now_ms());
        let url = format!(
            "{OPEN_PLAYER}/api/token?reason=init&productType=web-player&totp={code}&totpServer={code}&totpVer={}",
            secret.version
        );
        let resp = client
            .get(&url)
            .header(COOKIE, format!("sp_dc={sp_dc}"))
            .header("app-platform", "WebPlayer")
            .send()
            .await
            .map_err(|e| format!("Нет связи с open.spotify.com: {e}"))?;

        if resp.status() == reqwest::StatusCode::UNAUTHORIZED {
            return Err(
                "Сессия Spotify истекла (401). Выйди и войди заново — cookie sp_dc нужно обновить."
                    .into(),
            );
        }
        let body: TokenResponse = resp
            .json()
            .await
            .map_err(|e| format!("Ошибка разбора токена Spotify: {e}"))?;

        if body.is_anonymous == Some(true) {
            return Err("sp_dc невалиден или сессия анонимная — войди на open.spotify.com.".into());
        }
        if let Some(tok) = body.access_token {
            if tok.is_empty() {
                continue;
            }
            return Ok(AccessToken {
                token: tok,
                expires_at_ms: body.expires_ms.unwrap_or_else(|| now_ms() + 3_600_000),
                client_id: body.client_id,
            });
        }
        if body.totp_ver_expired.is_some() && attempt == 0 {
            // версия секрета устарела — сбрасываем кэш и читаем бандл заново
            *totp_cache().lock().await = None;
            let (fresh, _) = web_player_info().await;
            let code = totp_code(
                &totp_key_bytes(&fresh.first().ok_or("Нет TOTP-секретов")?.codes),
                now_ms(),
            );
            let secret = fresh.first().ok_or("Нет TOTP-секретов")?;
            let url = format!(
                "{OPEN_PLAYER}/api/token?reason=init&productType=web-player&totp={code}&totpServer={code}&totpVer={}",
                secret.version
            );
            let resp = client
                .get(&url)
                .header(COOKIE, format!("sp_dc={sp_dc}"))
                .header("app-platform", "WebPlayer")
                .send()
                .await
                .map_err(|e| format!("Нет связи с open.spotify.com: {e}"))?;
            let body: TokenResponse = resp
                .json()
                .await
                .map_err(|e| format!("Ошибка разбора токена Spotify: {e}"))?;
            if let Some(tok) = body.access_token {
                return Ok(AccessToken {
                    token: tok,
                    expires_at_ms: body.expires_ms.unwrap_or_else(|| now_ms() + 3_600_000),
                    client_id: body.client_id,
                });
            }
        }
    }
    Err("Spotify не выдал токен (проверь cookie sp_dc и VPN).".into())
}

/// Возвращает валидный user access token для sp_dc (с кэшем).
async fn access_token(sess: &WebSession) -> Result<AccessToken, String> {
    {
        let guard = token_cache().lock().await;
        if let Some((sp, tok)) = guard.as_ref() {
            if sp == &sess.sp_dc && now_ms() + 30_000 < tok.expires_at_ms {
                return Ok(AccessToken {
                    token: tok.token.clone(),
                    expires_at_ms: tok.expires_at_ms,
                    client_id: tok.client_id.clone(),
                });
            }
        }
    }
    let tok = mint_access_token(&sess.sp_dc).await?;
    *token_cache().lock().await = Some((sess.sp_dc.clone(), AccessToken {
        token: tok.token.clone(),
        expires_at_ms: tok.expires_at_ms,
        client_id: tok.client_id.clone(),
    }));
    Ok(tok)
}

async fn client_token(sess: &WebSession, access: &AccessToken) -> Option<String> {
    let Some(client_id) = access.client_id.clone() else {
        return None;
    };
    {
        let guard = client_token_cache().lock().await;
        if let Some((sp, tok, exp)) = guard.as_ref() {
            if sp == &sess.sp_dc && now_ms() + 30_000 < *exp {
                return Some(tok.clone());
            }
        }
    }
    let (_, client_version) = web_player_info().await;
    let mut rng = rand::thread_rng();
    let device_id: String = (0..32)
        .map(|_| format!("{:x}", rng.gen_range(0..16)))
        .collect();
    let body = serde_json::json!({
        "client_data": {
            "client_version": client_version,
            "client_id": client_id,
            "js_sdk_data": {
                "device_brand": "unknown",
                "device_model": "unknown",
                "os": "windows",
                "os_version": "unknown",
                "device_id": device_id,
                "device_type": "computer",
            }
        }
    });
    let resp = http_client()
        .post(CLIENTTOKEN_API)
        .header(CONTENT_TYPE, "application/json")
        .header(ACCEPT, "application/json")
        .json(&body)
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let json: serde_json::Value = resp.json().await.ok()?;
    let token = json["granted_token"]["token"].as_str()?.to_string();
    let ttl = json["granted_token"]["expires_after_seconds"]
        .as_u64()
        .unwrap_or(3600);
    *client_token_cache().lock().await = Some((
        sess.sp_dc.clone(),
        token.clone(),
        now_ms() + ttl * 1000,
    ));
    Some(token)
}

// ---------------------------------------------------------------- хэши GQL

#[derive(Deserialize)]
struct HashEntry {
    hash: Option<String>,
    previous_hash: Option<String>,
    status: Option<String>,
}

#[derive(Deserialize)]
struct HashRegistry {
    operations: HashMap<String, HashEntry>,
}

fn hash_fallbacks() -> HashMap<String, Vec<String>> {
    let mut m = HashMap::new();
    let pairs: &[(&str, &str)] = &[
        ("profileAttributes", "08ffb4730af3746e04a8301396f20875dbbce10c75243803091a9274eacc8ac0"),
        ("libraryV3", "83c39c86ce0bd2f045ba068154ef1bf7a75483951fa1c7f1bf28a77b9540f38c"),
        ("fetchPlaylist", "5c94045b048151be305a86df3e5c339309cbe07082e2f7975dbf14b055b06e6b"),
        ("fetchLibraryTracks", "087278b20b743578a6262c2b0b4bcd20d879c503cc359a2285baf083ef944240"),
        ("searchTracks", "b02683192a98dde7966b5e6655a79eeb62713eab703eda9902c932818dd52751"),
        ("getAlbum", "0b6ce3511e1b02e4a40fa95440f992acbe85080eb308af9194322d708fc1914f"),
    ];
    for (op, h) in pairs {
        m.insert(op.to_string(), vec![h.to_string()]);
    }
    // предыдущие версии на случай ротации
    m.get_mut("libraryV3").unwrap().push("390c78e5b951029bad359785e69b07b536a509c581cbcd0aded5e5067f187455".into());
    m.get_mut("fetchPlaylist").unwrap().push("21ea11a6ac75a5f3e01fd365d29c18e0a4a8b7dc09f89bbb5d73910190c6acaf".into());
    m.get_mut("fetchPlaylist").unwrap().push("9d10e82a075b6d371a5a8161fc8b1b802ca55971d52bb79d127a0251a432c57e".into());
    m
}

type GqlHashMap = HashMap<String, Vec<String>>;

fn hash_cache() -> &'static Mutex<Option<(u64, GqlHashMap)>> {
    static CACHE: OnceLock<Mutex<Option<(u64, GqlHashMap)>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(None))
}

async fn gql_hashes() -> GqlHashMap {
    const TTL_MS: u64 = 6 * 60 * 60 * 1000;
    {
        let guard = hash_cache().lock().await;
        if let Some((at, map)) = guard.as_ref() {
            if now_ms().saturating_sub(*at) < TTL_MS {
                return map.clone();
            }
        }
    }
    let mut map: GqlHashMap = hash_fallbacks();
    for url in HASH_REGISTRY_URLS {
        if let Some(text) = fetch_text(http_client(), url).await {
            if let Ok(reg) = serde_json::from_str::<HashRegistry>(&text) {
                for (op, entry) in reg.operations {
                    if entry.status.as_deref() == Some("verified") {
                        let mut candidates = Vec::new();
                        if let Some(h) = entry.hash {
                            candidates.push(h);
                        }
                        if let Some(prev) = entry.previous_hash {
                            candidates.push(prev);
                        }
                        if !candidates.is_empty() {
                            map.insert(op, candidates);
                        }
                    }
                }
                break;
            }
        }
    }
    *hash_cache().lock().await = Some((now_ms(), map.clone()));
    map
}

// ---------------------------------------------------------------- GraphQL

async fn gql_once(
    _sess: &WebSession,
    access: &AccessToken,
    client_tok: Option<&str>,
    operation: &str,
    variables: serde_json::Value,
    hash: &str,
) -> Result<serde_json::Value, String> {
    let mut headers = HeaderMap::new();
    headers.insert(AUTHORIZATION, HeaderValue::from_str(&format!("Bearer {}", access.token)).map_err(|e| e.to_string())?);
    headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json;charset=UTF-8"));
    headers.insert(ACCEPT, HeaderValue::from_static("application/json"));
    headers.insert("app-platform", HeaderValue::from_static("WebPlayer"));
    headers.insert(USER_AGENT, HeaderValue::from_static(WEB_UA));
    if let Some(ct) = client_tok {
        if let Ok(v) = HeaderValue::from_str(ct) {
            headers.insert("client-token", v);
        }
    }
    let (_, client_version) = web_player_info().await;
    if !client_version.is_empty() {
        if let Ok(v) = HeaderValue::from_str(&client_version) {
            headers.insert("spotify-app-version", v);
        }
    }

    let body = serde_json::json!({
        "variables": variables,
        "operationName": operation,
        "extensions": {"persistedQuery": {"version": 1, "sha256Hash": hash}},
    });

    let resp = http_client()
        .post(GQL_URL)
        .headers(headers)
        .json(&body)
        .send()
        .await
        .map_err(|e| format!("Ошибка сети pathfinder: {e}"))?;

    let status = resp.status();
    let json: serde_json::Value = resp
        .json()
        .await
        .map_err(|e| format!("Ошибка JSON pathfinder: {e}"))?;

    if let Some(errors) = json["errors"].as_array() {
        let msgs: Vec<String> = errors
            .iter()
            .filter_map(|e| e["message"].as_str().map(String::from))
            .collect();
        if !msgs.is_empty() && json["data"].is_null() {
            return Err(format!("Spotify {operation}: {}", msgs.join("; ")));
        }
        if msgs.iter().any(|m| m.contains("PersistedQueryNotFound")) {
            return Err("__PERSISTED_QUERY_NOT_FOUND__".into());
        }
    }
    if !status.is_success() {
        return Err(format!("Spotify {operation} вернул {status}"));
    }
    Ok(json)
}

async fn gql(
    sess: &WebSession,
    operation: &str,
    variables: serde_json::Value,
) -> Result<serde_json::Value, String> {
    let mut retried_auth = false;
    let mut retried_hash = false;

    loop {
        let access = access_token(sess).await?;
        let ct = client_token(sess, &access).await;
        let hashes = gql_hashes().await;
        let candidates = hashes
            .get(operation)
            .cloned()
            .unwrap_or_else(|| hash_fallbacks().get(operation).cloned().unwrap_or_default());

        let mut last_err = String::new();
        let mut not_found = false;
        let mut unauthorized = false;
        for hash in &candidates {
            match gql_once(sess, &access, ct.as_deref(), operation, variables.clone(), hash).await {
                Ok(json) => return Ok(json),
                Err(e) if e == "__PERSISTED_QUERY_NOT_FOUND__" => {
                    // хэш устарел — пробуем previous_hash, потом обновим реестр
                    not_found = true;
                    last_err = e;
                }
                Err(e) if e.contains("401") || e.contains("Unauthorized") => {
                    unauthorized = true;
                    last_err = e;
                    break;
                }
                Err(e) => {
                    last_err = e;
                }
            }
        }

        if not_found && !retried_hash {
            retried_hash = true;
            *hash_cache().lock().await = None;
            continue;
        }
        if unauthorized && !retried_auth {
            retried_auth = true;
            *token_cache().lock().await = None;
            continue;
        }
        if last_err == "__PERSISTED_QUERY_NOT_FOUND__" {
            last_err = format!("Хэш запроса {operation} устарел — обнови реестр хэшей.");
        }
        return Err(if last_err.is_empty() {
            format!("Операция {operation} не поддерживается")
        } else {
            last_err
        });
    }
}

// ---------------------------------------------------------------- парсинг

fn largest_image(sources: &serde_json::Value) -> String {
    sources
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|s| {
                    let url = s["url"].as_str()?;
                    let w = s["width"].as_u64().unwrap_or(0);
                    Some((w, url))
                })
                .max_by_key(|(w, _)| *w)
                .map(|(_, u)| u.to_string())
        })
        .flatten()
        .unwrap_or_default()
}

fn uri_id(uri: &str) -> String {
    uri.rsplit(':').next().unwrap_or(uri).to_string()
}

fn track_from_data(data: &serde_json::Value) -> Option<Track> {
    let title = data["name"].as_str()?.trim().to_string();
    if title.is_empty() {
        return None;
    }
    let uri = data["uri"]
        .as_str()
        .or_else(|| data["_uri"].as_str())
        .unwrap_or_default()
        .to_string();
    let artist = data["artists"]["items"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|a| a["profile"]["name"].as_str())
                .collect::<Vec<_>>()
                .join(", ")
        })
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Unknown".to_string());
    let artist_id = data["artists"]["items"]
        .as_array()
        .and_then(|arr| arr.first())
        .and_then(|a| a["uri"].as_str())
        .map(uri_id)
        .unwrap_or_default();
    let album = &data["albumOfTrack"];
    let album_id = album["uri"].as_str().map(uri_id).unwrap_or_default();
    let album_name = album["name"].as_str().unwrap_or_default().to_string();
    let cover_url = largest_image(&album["coverArt"]["sources"]);
    let duration_ms = data["trackDuration"]["totalMilliseconds"]
        .as_u64()
        .or_else(|| data["duration"]["totalMilliseconds"].as_u64())
        .unwrap_or(0);
    Some(Track {
        id: if uri.is_empty() { String::new() } else { uri_id(&uri) },
        title,
        artist,
        artist_id,
        album_id,
        album_name,
        cover_url,
        duration_ms,
    })
}

// ---------------------------------------------------------------- API

/// Проверяет sp_dc: минтит токен и запрашивает профиль. Используется при логине.
pub async fn verify_session(sess: &WebSession) -> Result<String, String> {
    let json = gql(sess, "profileAttributes", serde_json::json!({})).await?;
    let profile = &json["data"]["me"]["profile"];
    Ok(profile["name"]
        .as_str()
        .or_else(|| profile["username"].as_str())
        .unwrap_or("Spotify")
        .to_string())
}

/// Автоматический вход в Spotify:
/// 1. Сначала пробует быстро прочитать уже существующий валидный `sp_dc` из браузеров (0 мс).
/// 2. Если не нашёл или кука устарела — сам открывает сайт Spotify в отдельном окне Edge/Chrome/Brave,
///    перехватывает `sp_dc` через CDP сразу после входа, проверяет и сохраняет сессию.
pub async fn connect_auto_with_status<F>(mut on_status: F) -> Result<(WebSession, String), String>
where
    F: FnMut(String),
{
    if let Some(existing_sp_dc) = crate::cookies::find_sp_dc() {
        let sess = WebSession {
            sp_dc: existing_sp_dc,
        };
        if let Ok(name) = verify_session(&sess).await {
            save_web_session(&sess);
            return Ok((sess, name));
        }
    }

    let sp_dc = crate::cookies::capture_sp_dc_via_browser(&mut on_status).await?;
    on_status("Получил sp_dc! Проверяю сессию Spotify...".to_string());
    let sess = WebSession { sp_dc };
    let name = verify_session(&sess).await?;
    save_web_session(&sess);
    Ok((sess, name))
}

#[allow(dead_code)]
pub async fn connect_auto() -> Result<(WebSession, String), String> {
    connect_auto_with_status(|_| {}).await
}

pub async fn connect_with_sp_dc(raw: &str) -> Result<(WebSession, String), String> {
    let cleaned = raw
        .trim()
        .trim_start_matches("sp_dc=")
        .trim_matches('"')
        .trim_matches('\'')
        .to_string();
    if cleaned.len() < 20 {
        return Err("Похоже, это не sp_dc. Скопируй значение cookie sp_dc со страницы open.spotify.com.".into());
    }
    let sess = WebSession { sp_dc: cleaned };
    let name = verify_session(&sess).await?;
    save_web_session(&sess);
    Ok((sess, name))
}

pub async fn profile_name(sess: &WebSession) -> Option<String> {
    verify_session(sess).await.ok()
}

pub async fn user_playlists(sess: &WebSession) -> Result<Vec<Playlist>, String> {
    let mut out = Vec::new();
    let mut offset = 0u64;
    loop {
        let json = gql(
            sess,
            "libraryV3",
            serde_json::json!({
                "filters": ["Playlists"],
                "order": null,
                "textFilter": "",
                "features": ["LIKED_SONGS", "YOUR_EPISODES_V2", "PRERELEASES", "EVENTS"],
                "limit": 50,
                "offset": offset,
                "flatten": true,
                "expandedFolders": [],
                "folderUri": null,
                "includeFoldersWhenFlattening": false,
            }),
        )
        .await?;
        let library = &json["data"]["me"]["libraryV3"];
        let items = library["items"].as_array().cloned().unwrap_or_default();
        let total = library["totalCount"].as_u64().unwrap_or(items.len() as u64);
        for entry in &items {
            let wrapper = &entry["item"];
            let typename = wrapper["__typename"].as_str().unwrap_or_default().to_lowercase();
            if !typename.contains("playlist") {
                continue;
            }
            let data = &wrapper["data"];
            if data["__typename"].as_str() != Some("Playlist") {
                continue;
            }
            let uri = wrapper["_uri"].as_str().unwrap_or_default();
            let name = data["name"].as_str().unwrap_or_default().to_string();
            if uri.is_empty() || name.trim().is_empty() {
                continue;
            }
            out.push(Playlist {
                id: uri_id(uri),
                name,
                owner: data["ownerV2"]["data"]["name"]
                    .as_str()
                    .unwrap_or("Spotify")
                    .to_string(),
                cover_url: largest_image(&data["images"]["items"][0]["sources"]),
                tracks_total: data["content"]["totalCount"].as_u64().unwrap_or(0),
            });
        }
        offset += items.len() as u64;
        if items.len() < 50 || offset >= total {
            break;
        }
    }
    Ok(out)
}

async fn liked_tracks_page(sess: &WebSession, offset: u64, limit: u64) -> Result<(Vec<Track>, u64), String> {
    let json = gql(
        sess,
        "fetchLibraryTracks",
        serde_json::json!({"offset": offset, "limit": limit}),
    )
    .await?;
    let tracks = &json["data"]["me"]["library"]["tracks"];
    let mut out = Vec::new();
    if let Some(items) = tracks["items"].as_array() {
        for entry in items {
            let wrapper = &entry["track"];
            let data = &wrapper["data"];
            if data.is_null() {
                continue;
            }
            if let Some(t) = track_from_data(data) {
                out.push(t);
            }
        }
    }
    Ok((out, tracks["totalCount"].as_u64().unwrap_or(0)))
}

pub async fn liked_tracks<F>(sess: &WebSession, mut on_progress: F) -> Result<Vec<Track>, String>
where
    F: FnMut(usize, u64),
{
    let mut all = Vec::new();
    let mut offset = 0u64;
    let mut total: u64;
    loop {
        let (page, t) = liked_tracks_page(sess, offset, 100).await?;
        total = t;
        let n = page.len();
        all.extend(page);
        on_progress(all.len(), total);
        offset += n as u64;
        if n < 100 || (total > 0 && all.len() as u64 >= total) {
            break;
        }
    }
    Ok(all)
}

async fn playlist_tracks_page(
    sess: &WebSession,
    playlist_id: &str,
    offset: u64,
    limit: u64,
) -> Result<(Vec<Track>, u64), String> {
    if playlist_id == LIKED_ID {
        return liked_tracks_page(sess, offset, limit).await;
    }
    let json = gql(
        sess,
        "fetchPlaylist",
        serde_json::json!({
            "uri": format!("spotify:playlist:{playlist_id}"),
            "offset": offset,
            "limit": limit,
            "enableWatchFeedEntrypoint": false,
        }),
    )
    .await?;
    let content = &json["data"]["playlistV2"]["content"];
    let mut out = Vec::new();
    if let Some(items) = content["items"].as_array() {
        for entry in items {
            let data = &entry["itemV2"]["data"];
            if data.is_null() {
                continue;
            }
            if let Some(t) = track_from_data(data) {
                out.push(t);
            }
        }
    }
    Ok((out, content["totalCount"].as_u64().unwrap_or(0)))
}

pub async fn playlist_tracks<F>(
    sess: &WebSession,
    playlist_id: &str,
    mut on_progress: F,
) -> Result<Vec<Track>, String>
where
    F: FnMut(usize, u64),
{
    let mut all = Vec::new();
    let mut offset = 0u64;
    let mut total: u64;
    loop {
        let (page, t) = playlist_tracks_page(sess, playlist_id, offset, 100).await?;
        total = t;
        let n = page.len();
        all.extend(page);
        on_progress(all.len(), total);
        offset += n as u64;
        if n < 100 || (total > 0 && all.len() as u64 >= total) {
            break;
        }
    }
    Ok(all)
}

pub async fn search_tracks(sess: &WebSession, query: &str) -> Result<Vec<Track>, String> {
    let json = gql(
        sess,
        "searchTracks",
        serde_json::json!({
            "searchTerm": query,
            "offset": 0,
            "limit": 30,
            "numberOfTopResults": 5,
            "includeAudiobooks": false,
            "includePreReleases": false,
            "includeAuthors": false,
        }),
    )
    .await?;
    let mut out = Vec::new();
    if let Some(items) = json["data"]["searchV2"]["tracksV2"]["items"].as_array() {
        for entry in items {
            let data = &entry["item"]["data"];
            if let Some(t) = track_from_data(data) {
                out.push(t);
            }
        }
    }
    Ok(out)
}

/// «Радио» для трека: ищем по артисту через каталог.
pub async fn radio_for_track(sess: &WebSession, track: &Track) -> Result<Vec<Track>, String> {
    search_tracks(sess, &track.artist).await
}

/// «Новые релизы» и «миксы» через pathfinder недоступны — возвращаем пусто,
/// UI просто не показывает секции.
pub async fn new_releases(_sess: &WebSession) -> Result<Vec<Album>, String> {
    Ok(Vec::new())
}

pub async fn made_for_you(_sess: &WebSession) -> Vec<Playlist> {
    Vec::new()
}

pub async fn album_tracks(
    _sess: &WebSession,
    _album_id: &str,
    _album_name: &str,
    _album_cover: &str,
) -> Result<Vec<Track>, String> {
    Err("Треки альбомов недоступны через бесплатный API — открой плейлист или используй поиск.".into())
}
