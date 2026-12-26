use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use rand::Rng;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const WEB_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/134.0.0.0 Safari/537.36";
pub const REDIRECT_URI: &str = "http://127.0.0.1:8888/callback";
const CALLBACK_ADDR: &str = "127.0.0.1:8888";
const SCOPES: &str = "user-read-private user-library-read playlist-read-private playlist-read-collaborative user-top-read user-read-recently-played";

#[derive(Serialize, Deserialize, Default, Clone, Debug, PartialEq)]
pub struct SpotifySession {
    pub client_id: String,
    pub access_token: String,
    #[serde(default)]
    pub refresh_token: String,
    #[serde(default)]
    pub expires_at: u64,
}

#[derive(Serialize, Deserialize, Default, Clone, Debug, PartialEq)]
pub struct AppConfig {
    #[serde(default)]
    pub spotify_client_id: String,
    #[serde(default)]
    pub update_repo: String,
    #[serde(default = "default_true")]
    pub auto_check_updates: bool,
    #[serde(default = "default_viz_intensity")]
    pub viz_intensity: u32,
}

fn default_true() -> bool {
    true
}

fn default_viz_intensity() -> u32 {
    75
}

pub fn app_config_dir() -> PathBuf {
    let mut dir = dirs::config_dir().unwrap_or_else(|| PathBuf::from("."));
    dir.push("spotirust");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

fn session_path() -> PathBuf {
    let mut dir = app_config_dir();
    dir.push("session_pkce.json");
    dir
}

fn config_path() -> PathBuf {
    let mut dir = app_config_dir();
    dir.push("config.json");
    dir
}

pub fn load_config() -> AppConfig {
    let mut cfg: AppConfig = std::fs::read_to_string(config_path())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or(AppConfig {
            spotify_client_id: String::new(),
            update_repo: crate::updater::DEFAULT_UPDATE_REPO.to_string(),
            auto_check_updates: true,
            viz_intensity: default_viz_intensity(),
        });
    if cfg.update_repo.trim().is_empty() {
        cfg.update_repo = crate::updater::DEFAULT_UPDATE_REPO.to_string();
    }
    cfg.viz_intensity = cfg.viz_intensity.min(100);
    cfg
}

pub fn save_config(cfg: &AppConfig) {
    if let Ok(json) = serde_json::to_string_pretty(cfg) {
        let _ = std::fs::write(config_path(), json);
    }
}

pub fn load_saved_session() -> Option<SpotifySession> {
    let data = std::fs::read_to_string(session_path()).ok()?;
    let sess: SpotifySession = serde_json::from_str(&data).ok()?;
    if sess.access_token.trim().is_empty() && sess.refresh_token.trim().is_empty() {
        None
    } else {
        Some(sess)
    }
}

pub fn save_session(sess: &SpotifySession) {
    if let Ok(json) = serde_json::to_string_pretty(sess) {
        let _ = std::fs::write(session_path(), json);
    }
}

pub fn clear_session() {
    let _ = std::fs::remove_file(session_path());
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

impl SpotifySession {
    pub fn is_expiring_soon(&self) -> bool {
        if self.expires_at == 0 {
            return false;
        }
        now_unix() + 180 >= self.expires_at
    }
}

fn random_url_safe(len: usize) -> String {
    const CHARSET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-._~";
    let mut rng = rand::thread_rng();
    (0..len)
        .map(|_| {
            let idx = rng.gen_range(0..CHARSET.len());
            CHARSET[idx] as char
        })
        .collect()
}

pub fn pkce_challenge(verifier: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(verifier.as_bytes());
    URL_SAFE_NO_PAD.encode(hasher.finalize())
}

fn build_authorize_url(client_id: &str, state: &str, challenge: &str) -> String {
    format!(
        "https://accounts.spotify.com/authorize?response_type=code&client_id={}&scope={}&redirect_uri={}&state={}&code_challenge_method=S256&code_challenge={}",
        urlencoding::encode(client_id),
        urlencoding::encode(SCOPES),
        urlencoding::encode(REDIRECT_URI),
        urlencoding::encode(state),
        urlencoding::encode(challenge),
    )
}

fn extract_query_param(query: &str, key: &str) -> Option<String> {
    for pair in query.split('&') {
        let mut it = pair.splitn(2, '=');
        let k = it.next()?;
        let v = it.next().unwrap_or_default();
        if k == key {
            return urlencoding::decode(v).ok().map(|s| s.into_owned());
        }
    }
    None
}

fn parse_callback_request_line(first_line: &str) -> Option<(Option<String>, Option<String>, Option<String>)> {
    // Example: "GET /callback?code=ABC&state=XYZ HTTP/1.1"
    let path = first_line.split_whitespace().nth(1)?;
    if !path.starts_with("/callback") {
        return None;
    }
    let query = path.split_once('?').map(|(_, q)| q).unwrap_or_default();
    let code = extract_query_param(query, "code");
    let state = extract_query_param(query, "state");
    let error = extract_query_param(query, "error");
    Some((code, state, error))
}

#[derive(Deserialize)]
struct TokenResponse {
    access_token: String,
    expires_in: Option<u64>,
    refresh_token: Option<String>,
}

async fn exchange_code_for_token(
    client_id: &str,
    code: &str,
    verifier: &str,
) -> Result<SpotifySession, String> {
    let client = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(8))
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|e| format!("Ошибка HTTP-клиента: {e}"))?;

    let resp = client
        .post("https://accounts.spotify.com/api/token")
        .form(&[
            ("grant_type", "authorization_code"),
            ("code", code),
            ("redirect_uri", REDIRECT_URI),
            ("client_id", client_id),
            ("code_verifier", verifier),
        ])
        .send()
        .await
        .map_err(|e| format!("Ошибка сети при обмене кода Spotify: {e}"))?;

    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(format!("Spotify отклонил авторизацию ({status}): {body}"));
    }

    let tok: TokenResponse = resp
        .json()
        .await
        .map_err(|e| format!("Ошибка разбора токена Spotify: {e}"))?;

    let sess = SpotifySession {
        client_id: client_id.to_string(),
        access_token: tok.access_token,
        refresh_token: tok.refresh_token.unwrap_or_default(),
        expires_at: now_unix() + tok.expires_in.unwrap_or(3600),
    };
    save_session(&sess);
    Ok(sess)
}

/// Автоматическое обновление access_token по refresh_token (без открытия браузера)
pub async fn refresh_session(sess: &SpotifySession) -> Result<SpotifySession, String> {
    if sess.refresh_token.trim().is_empty() || sess.client_id.trim().is_empty() {
        return Err("Нет refresh_token — войди через Spotify заново.".into());
    }

    let client = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(8))
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|e| format!("Ошибка HTTP-клиента: {e}"))?;

    let resp = client
        .post("https://accounts.spotify.com/api/token")
        .form(&[
            ("grant_type", "refresh_token"),
            ("refresh_token", sess.refresh_token.as_str()),
            ("client_id", sess.client_id.as_str()),
        ])
        .send()
        .await
        .map_err(|e| format!("Ошибка сети при обновлении токена: {e}"))?;

    if !resp.status().is_success() {
        let status = resp.status();
        return Err(format!("Не удалось обновить токен Spotify ({status}). Войди заново."));
    }

    let tok: TokenResponse = resp
        .json()
        .await
        .map_err(|e| format!("Ошибка JSON при обновлении токена: {e}"))?;

    let updated = SpotifySession {
        client_id: sess.client_id.clone(),
        access_token: tok.access_token,
        refresh_token: tok
            .refresh_token
            .filter(|r| !r.is_empty())
            .unwrap_or_else(|| sess.refresh_token.clone()),
        expires_at: now_unix() + tok.expires_in.unwrap_or(3600),
    };
    save_session(&updated);
    Ok(updated)
}

/// Проверяет и при необходимости автоматически обновляет сохранённую PKCE-сессию
pub async fn ensure_valid_session(sess: SpotifySession) -> Result<SpotifySession, String> {
    if sess.is_expiring_soon() || sess.access_token.trim().is_empty() {
        return refresh_session(&sess).await;
    }

    let client = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(6))
        .timeout(Duration::from_secs(10))
        .build()
        .map_err(|e| e.to_string())?;

    match client
        .get("https://api.spotify.com/v1/me")
        .bearer_auth(&sess.access_token)
        .send()
        .await
    {
        Ok(resp) if resp.status().is_success() => Ok(sess),
        Ok(resp) if resp.status() == reqwest::StatusCode::UNAUTHORIZED => {
            refresh_session(&sess).await
        }
        Ok(_) => Ok(sess),
        Err(e) => Err(format!("Нет соединения со Spotify (проверь VPN): {e}")),
    }
}

/// Официальный Spotify OAuth 2.0 PKCE вход:
/// 1. Поднимает локальный callback-сервер на http://127.0.0.1:8888/callback
/// 2. Открывает официальную страницу входа accounts.spotify.com/authorize
/// 3. Получает authorization code и обменивает на access_token + refresh_token
pub async fn login_with_pkce<F>(raw_client_id: &str, mut on_status: F) -> Result<SpotifySession, String>
where
    F: FnMut(String),
{
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    let client_id = raw_client_id.trim().trim_matches('"').trim_matches('\'');
    if client_id.len() < 16 {
        return Err("Вставь свой Spotify Client ID (32 символа из developer.spotify.com/dashboard).".into());
    }

    let mut cfg = load_config();
    cfg.spotify_client_id = client_id.to_string();
    save_config(&cfg);

    let listener = TcpListener::bind(CALLBACK_ADDR).await.map_err(|e| {
        format!("Не удалось открыть локальный порт 8888 ({e}). Закрой другие программы на порту 8888 и повтори.")
    })?;

    let verifier = random_url_safe(64);
    let challenge = pkce_challenge(&verifier);
    let expected_state = random_url_safe(24);
    let auth_url = build_authorize_url(client_id, &expected_state, &challenge);

    on_status("Открываю официальный вход Spotify в браузере — нажми «Разрешить»...".into());
    if let Err(e) = webbrowser::open(&auth_url) {
        return Err(format!("Не удалось открыть браузер: {e}"));
    }

    let deadline = tokio::time::Instant::now() + Duration::from_secs(180);

    while tokio::time::Instant::now() < deadline {
        let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
        let accept_res = tokio::time::timeout(remaining.min(Duration::from_secs(2)), listener.accept()).await;
        let Ok(Ok((mut stream, _))) = accept_res else {
            continue;
        };

        let mut buf = [0u8; 4096];
        let Ok(n) = stream.read(&mut buf).await else {
            continue;
        };
        if n == 0 {
            continue;
        }
        let req_text = String::from_utf8_lossy(&buf[..n]);
        let first_line = req_text.lines().next().unwrap_or_default();

        let Some((code_opt, state_opt, err_opt)) = parse_callback_request_line(first_line) else {
            let _ = stream
                .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                .await;
            continue;
        };

        if let Some(err) = err_opt {
            let html = format!(
                "<!doctype html><html><meta charset='utf-8'><body style='background:#121212;color:#fff;font-family:sans-serif;text-align:center;padding:48px;'><h2>Авторизация отменена</h2><p>{err}</p></body></html>"
            );
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                html.len(),
                html
            );
            let _ = stream.write_all(resp.as_bytes()).await;
            return Err(format!("Spotify отклонил вход: {err}"));
        }

        if state_opt.as_deref() != Some(expected_state.as_str()) {
            let _ = stream
                .write_all(b"HTTP/1.1 400 Bad Request\r\nContent-Length: 13\r\nConnection: close\r\n\r\nInvalid state")
                .await;
            return Err("Несовпадение параметра state (попробуй войти снова).".into());
        }

        let Some(code) = code_opt else {
            let _ = stream
                .write_all(b"HTTP/1.1 400 Bad Request\r\nContent-Length: 12\r\nConnection: close\r\n\r\nMissing code")
                .await;
            return Err("Spotify не вернул код авторизации.".into());
        };

        let html = "<!doctype html><html><meta charset='utf-8'><body style='background:#121212;color:#1DB954;font-family:sans-serif;text-align:center;padding:56px;'><h1>Вход в SpotiRust выполнен!</h1><p style='color:#fff'>Можешь закрыть эту вкладку и вернуться в приложение.</p><script>setTimeout(()=>window.close(),1200);</script></body></html>";
        let resp = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            html.len(),
            html
        );
        let _ = stream.write_all(resp.as_bytes()).await;
        let _ = stream.shutdown().await;

        on_status("Код получен — обмениваю на официальный токен Spotify...".into());
        return exchange_code_for_token(client_id, &code, &verifier).await;
    }

    Err("Время ожидания входа истекло (3 минуты). Попробуй ещё раз.".into())
}

pub fn open_developer_dashboard() {
    let _ = webbrowser::open("https://developer.spotify.com/dashboard");
}

#[cfg(test)]
mod tests {
    use super::{parse_callback_request_line, pkce_challenge};

    #[test]
    fn pkce_challenge_matches_rfc7636_vector() {
        // RFC 7636 Appendix B test vector
        let verifier = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
        assert_eq!(
            pkce_challenge(verifier),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
    }

    #[test]
    fn parses_callback_code_and_state() {
        let parsed = parse_callback_request_line("GET /callback?code=abc123&state=xyz HTTP/1.1");
        assert_eq!(
            parsed,
            Some((Some("abc123".into()), Some("xyz".into()), None))
        );
        assert_eq!(parse_callback_request_line("GET /favicon.ico HTTP/1.1"), None);
    }
}
