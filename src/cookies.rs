//! Автоматическое извлечение cookie `sp_dc` из браузерных профилей.
//! Firefox хранит cookies открытым текстом, Chromium-браузеры — в SQLite
//! с AES-GCM шифрованием (ключ защищён DPAPI текущего пользователя Windows).

#[cfg(not(any(target_os = "android", target_os = "ios")))]
mod desktop_cookies {
use base64::Engine;

#[cfg(target_os = "windows")]
fn dpapi_unprotect(data: &[u8]) -> Option<Vec<u8>> {
    use windows::Win32::Foundation::LocalFree;
    use windows::Win32::Security::Cryptography::{
        CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };

    unsafe {
        let mut input = CRYPT_INTEGER_BLOB {
            cbData: data.len() as u32,
            pbData: data.as_ptr() as *mut u8,
        };
        let mut output = CRYPT_INTEGER_BLOB {
            cbData: 0,
            pbData: std::ptr::null_mut(),
        };
        CryptUnprotectData(
            &mut input,
            None,
            None,
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
        .ok()?;
        let bytes =
            std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec();
        let _ = LocalFree(windows::Win32::Foundation::HLOCAL(output.pbData as *mut _));
        Some(bytes)
    }
}

#[cfg(not(target_os = "windows"))]
fn dpapi_unprotect(_data: &[u8]) -> Option<Vec<u8>> {
    None
}

fn app_data_dir() -> Option<std::path::PathBuf> {
    dirs::data_dir()
}

fn local_app_data_dir() -> Option<std::path::PathBuf> {
    dirs::data_local_dir()
}

fn config_dir() -> Option<std::path::PathBuf> {
    dirs::config_dir()
}

fn read_sqlite_value(db_path: &std::path::Path, sql: &str) -> Option<String> {
    // Браузер держит базу открытой — работаем с копией во временной папке
    let tmp = std::env::temp_dir().join(format!(
        "spotirust_cookies_{}.sqlite",
        std::process::id()
    ));
    std::fs::copy(db_path, &tmp).ok()?;
    let result = (|| {
        let conn = rusqlite::Connection::open_with_flags(
            &tmp,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
        )
        .ok()?;
        let mut stmt = conn.prepare(sql).ok()?;
        stmt.query_row([], |row| row.get::<_, String>(0)).ok()
    })();
    let _ = std::fs::remove_file(&tmp);
    result
}

fn firefox_sp_dc() -> Option<String> {
    let root = app_data_dir()?.join("Mozilla").join("Firefox").join("Profiles");
    let entries = std::fs::read_dir(&root).ok()?;
    for entry in entries.flatten() {
        let db = entry.path().join("cookies.sqlite");
        if !db.exists() {
            continue;
        }
        if let Some(v) = read_sqlite_value(
            &db,
            "SELECT value FROM moz_cookies WHERE name='sp_dc' AND host LIKE '%spotify.com' \
             ORDER BY lastAccessed DESC LIMIT 1",
        ) {
            let v = v.trim().to_string();
            if !v.is_empty() {
                return Some(v);
            }
        }
    }
    None
}

fn aes_gcm_decrypt(key: &[u8], nonce: &[u8], ciphertext: &[u8]) -> Option<Vec<u8>> {
    use aes_gcm::aead::{Aead, KeyInit};
    use aes_gcm::{Aes256Gcm, Key, Nonce};
    let cipher = Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(key));
    cipher
        .decrypt(Nonce::from_slice(nonce), ciphertext)
        .ok()
}

/// Расшифровка значения encrypted_value из Chromium Cookies.
/// v10/v11 — AES-256-GCM (ключ из Local State через DPAPI), v20 — App-Bound
/// (не расшифровывается извне, пропускаем), старый формат — чистый DPAPI.
fn decrypt_chromium_value(key: &[u8], encrypted: &[u8], host_key: &str) -> Option<String> {
    if encrypted.len() < 4 {
        return None;
    }
    if encrypted.starts_with(b"v20") {
        return None; // App-Bound Encryption — нужен elevation service браузера
    }
    if encrypted.starts_with(b"v10") || encrypted.starts_with(b"v11") {
        if encrypted.len() < 3 + 12 + 16 {
            return None;
        }
        let nonce = &encrypted[3..15];
        let ciphertext = &encrypted[15..];
        let plain = aes_gcm_decrypt(key, nonce, ciphertext)?;
        // Chromium >= 80 добавляет 32-байтный SHA256(host_key) в начало plaintext
        let mut value = String::from_utf8_lossy(&plain).to_string();
        if plain.len() > 32 {
            use sha2::{Digest, Sha256};
            let expected = Sha256::digest(host_key.as_bytes());
            if plain[..32] == expected[..] {
                value = String::from_utf8_lossy(&plain[32..]).to_string();
            }
        }
        return Some(value);
    }
    // Старый формат: весь blob зашифрован DPAPI
    let plain = dpapi_unprotect(encrypted)?;
    Some(String::from_utf8_lossy(&plain).to_string())
}

fn chromium_master_key(user_data: &std::path::Path) -> Option<Vec<u8>> {
    let local_state = std::fs::read(user_data.join("Local State")).ok()?;
    let json: serde_json::Value = serde_json::from_slice(&local_state).ok()?;
    let b64 = json["os_crypt"]["encrypted_key"].as_str()?;
    let raw = base64::engine::general_purpose::STANDARD
        .decode(b64)
        .ok()?;
    let dpapi_blob = raw.strip_prefix(b"DPAPI")?;
    dpapi_unprotect(dpapi_blob)
}

fn chromium_sp_dc(user_data: &std::path::Path) -> Option<String> {
    let key = chromium_master_key(user_data)?;
    let profiles = std::fs::read_dir(user_data).ok()?;
    for profile in profiles.flatten() {
        let pname = profile.file_name().to_string_lossy().to_string();
        if pname != "Default" && !pname.starts_with("Profile ") {
            continue;
        }
        for rel in ["Network/Cookies", "Cookies"] {
            let db = profile.path().join(rel);
            if !db.exists() {
                continue;
            }
            // Берём все sp_dc-кандидаты и расшифровываем по очереди
            let tmp = std::env::temp_dir().join(format!(
                "spotirust_cookies_{}_{}.sqlite",
                std::process::id(),
                rel.replace('/', "_")
            ));
            if std::fs::copy(&db, &tmp).is_err() {
                continue;
            }
            let found = (|| {
                let conn = rusqlite::Connection::open_with_flags(
                    &tmp,
                    rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
                )
                .ok()?;
                let mut stmt = conn
                    .prepare(
                        "SELECT host_key, encrypted_value FROM cookies \
                         WHERE name='sp_dc' AND host_key LIKE '%spotify.com'",
                    )
                    .ok()?;
                let rows = stmt
                    .query_map([], |row| {
                        Ok((
                            row.get::<_, String>(0)?,
                            row.get::<_, Vec<u8>>(1)?,
                        ))
                    })
                    .ok()?;
                for row in rows.flatten() {
                    if let Some(v) = decrypt_chromium_value(&key, &row.1, &row.0) {
                        let v = v.trim().to_string();
                        if !v.is_empty() {
                            return Some(v);
                        }
                    }
                }
                None
            })();
            let _ = std::fs::remove_file(&tmp);
            if found.is_some() {
                return found;
            }
        }
    }
    None
}

/// Пытается автоматически найти `sp_dc` в установленных браузерах.
pub fn find_sp_dc() -> Option<String> {
    if let Some(v) = firefox_sp_dc() {
        return Some(v);
    }
    let browsers: Vec<std::path::PathBuf> = vec![
        local_app_data_dir()
            .map(|d| d.join("Google").join("Chrome").join("User Data")),
        local_app_data_dir()
            .map(|d| d.join("Microsoft").join("Edge").join("User Data")),
        local_app_data_dir()
            .map(|d| d.join("BraveSoftware").join("Brave-Browser").join("User Data")),
        app_data_dir()
            .map(|d| d.join("Opera Software").join("Opera Stable")),
        local_app_data_dir()
            .map(|d| d.join("Vivaldi").join("User Data")),
    ]
    .into_iter()
    .flatten()
    .collect();
    for root in browsers {
        if root.join("Local State").exists() {
            if let Some(v) = chromium_sp_dc(&root) {
                return Some(v);
            }
        }
    }
    // Запасной вариант: профиль Chromium в ~/.config (нестандартные сборки)
    if let Some(cfg) = config_dir() {
        for sub in ["google-chrome", "chromium", "microsoft-edge"] {
            let root = cfg.join(sub);
            if root.join("Local State").exists() {
                if let Some(v) = chromium_sp_dc(&root) {
                    return Some(v);
                }
            }
        }
    }
    None
}

// ============================================================================
// АВТОМАТИЧЕСКОЕ ОТКРЫТИЕ САЙТА SPOTIFY + ПЕРЕХВАТ `sp_dc` ЧЕРЕЗ CDP (Edge/Chrome/Brave)
// ============================================================================

#[cfg(not(target_os = "android"))]
fn find_chromium_browser_exe() -> Option<std::path::PathBuf> {
    let mut candidates: Vec<std::path::PathBuf> = Vec::new();
    #[cfg(target_os = "windows")]
    {
        for env_key in ["ProgramFiles(x86)", "ProgramFiles", "LOCALAPPDATA"] {
            if let Ok(base) = std::env::var(env_key) {
                let b = std::path::PathBuf::from(base);
                candidates.push(b.join("Microsoft").join("Edge").join("Application").join("msedge.exe"));
                candidates.push(b.join("Google").join("Chrome").join("Application").join("chrome.exe"));
                candidates.push(b.join("BraveSoftware").join("Brave-Browser").join("Application").join("brave.exe"));
                candidates.push(b.join("Vivaldi").join("Application").join("vivaldi.exe"));
            }
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        for p in [
            "/usr/bin/google-chrome",
            "/usr/bin/chromium",
            "/usr/bin/chromium-browser",
            "/usr/bin/microsoft-edge",
            "/usr/bin/brave-browser",
        ] {
            candidates.push(std::path::PathBuf::from(p));
        }
    }
    candidates.into_iter().find(|p| p.is_file())
}

#[cfg(not(target_os = "android"))]
async fn ws_write_text_frame(
    stream: &mut tokio::net::TcpStream,
    text: &str,
) -> std::io::Result<()> {
    use rand::RngCore;
    use tokio::io::AsyncWriteExt;

    let payload = text.as_bytes();
    let mut frame = Vec::with_capacity(payload.len() + 14);
    frame.push(0x81); // FIN + text opcode

    let len = payload.len();
    if len < 126 {
        frame.push(0x80 | (len as u8));
    } else if len <= 65535 {
        frame.push(0x80 | 126);
        frame.extend_from_slice(&(len as u16).to_be_bytes());
    } else {
        frame.push(0x80 | 127);
        frame.extend_from_slice(&(len as u64).to_be_bytes());
    }

    let mut mask = [0u8; 4];
    rand::thread_rng().fill_bytes(&mut mask);
    frame.extend_from_slice(&mask);
    for (i, b) in payload.iter().enumerate() {
        frame.push(b ^ mask[i % 4]);
    }
    stream.write_all(&frame).await?;
    stream.flush().await
}

#[cfg(not(target_os = "android"))]
async fn ws_read_text_message(stream: &mut tokio::net::TcpStream) -> std::io::Result<String> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    let mut acc = Vec::new();
    loop {
        let mut hdr = [0u8; 2];
        stream.read_exact(&mut hdr).await?;
        let fin = (hdr[0] & 0x80) != 0;
        let opcode = hdr[0] & 0x0F;
        let masked = (hdr[1] & 0x80) != 0;
        let len_code = hdr[1] & 0x7F;

        let payload_len: usize = if len_code < 126 {
            len_code as usize
        } else if len_code == 126 {
            let mut ext = [0u8; 2];
            stream.read_exact(&mut ext).await?;
            u16::from_be_bytes(ext) as usize
        } else {
            let mut ext = [0u8; 8];
            stream.read_exact(&mut ext).await?;
            let n = u64::from_be_bytes(ext);
            if n > 16 * 1024 * 1024 {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    "WS frame too large",
                ));
            }
            n as usize
        };

        let mut mask = [0u8; 4];
        if masked {
            stream.read_exact(&mut mask).await?;
        }
        let mut buf = vec![0u8; payload_len];
        if payload_len > 0 {
            stream.read_exact(&mut buf).await?;
        }
        if masked {
            for (i, b) in buf.iter_mut().enumerate() {
                *b ^= mask[i % 4];
            }
        }

        if opcode == 0x09 {
            // Ping -> отправляем Pong (masked)
            let mut pong = vec![0x8A, 0x80, 0, 0, 0, 0];
            let _ = stream.write_all(&mut pong).await;
            continue;
        }
        if opcode == 0x08 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::UnexpectedEof,
                "WS closed",
            ));
        }
        if opcode == 0x01 || opcode == 0x00 {
            acc.extend_from_slice(&buf);
            if fin {
                return Ok(String::from_utf8_lossy(&acc).into_owned());
            }
        }
    }
}

#[cfg(not(target_os = "android"))]
async fn cdp_rpc_call(
    ws_url: &str,
    method: &str,
) -> Option<serde_json::Value> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    let stripped = ws_url.strip_prefix("ws://")?;
    let (host_port, path) = stripped.split_once('/')?;
    let ws_path = format!("/{path}");

    let mut stream = tokio::time::timeout(
        std::time::Duration::from_secs(3),
        tokio::net::TcpStream::connect(host_port),
    )
    .await
    .ok()?
    .ok()?;

    let key = {
        use rand::RngCore;
        let mut nonce = [0u8; 16];
        rand::thread_rng().fill_bytes(&mut nonce);
        base64::engine::general_purpose::STANDARD.encode(nonce)
    };
    let req = format!(
        "GET {ws_path} HTTP/1.1\r\nHost: {host_port}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: {key}\r\nSec-WebSocket-Version: 13\r\n\r\n"
    );
    stream.write_all(req.as_bytes()).await.ok()?;

    // Читаем HTTP-заголовок 101 Switching Protocols побайтно до \r\n\r\n
    let mut header_bytes = Vec::with_capacity(512);
    let mut byte = [0u8; 1];
    while header_bytes.len() < 8192 {
        let n = tokio::time::timeout(std::time::Duration::from_secs(2), stream.read(&mut byte))
            .await
            .ok()?
            .ok()?;
        if n == 0 {
            return None;
        }
        header_bytes.push(byte[0]);
        if header_bytes.ends_with(b"\r\n\r\n") {
            break;
        }
    }
    let header_str = String::from_utf8_lossy(&header_bytes);
    if !header_str.contains("101") {
        return None;
    }

    let cmd = serde_json::json!({ "id": 1, "method": method }).to_string();
    ws_write_text_frame(&mut stream, &cmd).await.ok()?;

    // Ждём ответ с id == 1 (пропуская возможные CDP-события)
    for _ in 0..8 {
        let txt = tokio::time::timeout(
            std::time::Duration::from_secs(3),
            ws_read_text_message(&mut stream),
        )
        .await
        .ok()?
        .ok()?;
        if let Ok(json) = serde_json::from_str::<serde_json::Value>(&txt) {
            if json["id"].as_u64() == Some(1) {
                return Some(json);
            }
        }
    }
    None
}

#[cfg(not(target_os = "android"))]
fn extract_sp_dc_from_cdp_reply(reply: &serde_json::Value) -> Option<String> {
    let cookies = reply["result"]["cookies"].as_array()?;
    for c in cookies {
        let name = c["name"].as_str().unwrap_or_default();
        let domain = c["domain"].as_str().unwrap_or_default();
        let val = c["value"].as_str().unwrap_or_default().trim();
        if name == "sp_dc" && domain.contains("spotify.com") && val.len() >= 20 {
            return Some(val.to_string());
        }
    }
    None
}

/// Открывает официальную страницу входа Spotify в отдельном окне Edge/Chrome/Brave (с CDP),
/// ждёт авторизации пользователя, автоматически забирает `sp_dc` и закрывает окно.
#[cfg(not(target_os = "android"))]
pub async fn capture_sp_dc_via_browser<F>(mut on_status: F) -> Result<String, String>
where
    F: FnMut(String),
{
    let browser_exe = find_chromium_browser_exe().ok_or_else(|| {
        "Не найден Microsoft Edge, Google Chrome или Brave. Установи браузер или вставь sp_dc вручную."
            .to_string()
    })?;

    // Подбираем свободный локальный порт для CDP
    let port = {
        let listener = std::net::TcpListener::bind("127.0.0.1:0")
            .map_err(|e| format!("Не удалось открыть локальный порт для входа: {e}"))?;
        listener
            .local_addr()
            .map_err(|e| format!("Ошибка определения порта: {e}"))?
            .port()
    };

    let profile_dir = crate::auth::spotify_dir().join("browser_profile");
    let _ = std::fs::create_dir_all(&profile_dir);

    let login_url = "https://accounts.spotify.com/login?continue=https%3A%2F%2Fopen.spotify.com%2F";
    let mut cmd = tokio::process::Command::new(&browser_exe);
    cmd.arg(format!("--remote-debugging-port={port}"))
        .arg("--remote-allow-origins=*")
        .arg("--edge-skip-compat-layer-relaunch")
        .arg(format!("--user-data-dir={}", profile_dir.display()))
        .arg("--no-first-run")
        .arg("--no-default-browser-check")
        .arg("--disable-sync")
        .arg("--window-size=520,760")
        .arg(format!("--app={login_url}"));

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Не удалось запустить браузер для входа в Spotify: {e}"))?;

    on_status(
        "Открыл сайт Spotify — войди в свой аккаунт в открывшемся окне, sp_dc подхватится автоматически..."
            .to_string(),
    );

    let client = reqwest::Client::builder()
        .no_proxy()
        .connect_timeout(std::time::Duration::from_secs(2))
        .timeout(std::time::Duration::from_secs(3))
        .build()
        .unwrap_or_else(|_| reqwest::Client::new());

    let ver_url = format!("http://127.0.0.1:{port}/json/version");
    let list_url = format!("http://127.0.0.1:{port}/json/list");
    let start_at = tokio::time::Instant::now();
    let deadline = start_at + std::time::Duration::from_secs(240);
    let mut browser_ws_cached: Option<String> = None;
    let mut cdp_ever_connected = false;
    let mut consecutive_dead_polls: u8 = 0;

    while tokio::time::Instant::now() < deadline {
        // 1. Проверяем живой CDP-порт (Edge на Windows может перезапустить стартовый PID,
        // поэтому о закрытии окна судим по CDP, а не по child.try_wait()!)
        let ver_ok = match client.get(&ver_url).send().await {
            Ok(resp) => match resp.json::<serde_json::Value>().await {
                Ok(json) => {
                    if let Some(ws) = json["webSocketDebuggerUrl"].as_str() {
                        browser_ws_cached = Some(ws.to_string());
                        cdp_ever_connected = true;
                        consecutive_dead_polls = 0;
                        true
                    } else {
                        false
                    }
                }
                Err(_) => false,
            },
            Err(_) => false,
        };

        if !ver_ok {
            if cdp_ever_connected {
                consecutive_dead_polls = consecutive_dead_polls.saturating_add(1);
                if consecutive_dead_polls >= 3 {
                    return Err("Окно входа Spotify закрыто до завершения авторизации.".to_string());
                }
            } else if start_at.elapsed() > std::time::Duration::from_secs(12) {
                if let Ok(Some(_)) = child.try_wait() {
                    return Err("Не удалось подключиться к окну входа Spotify. Закрой открытые окна Edge/Chrome для Spotify и попробуй снова.".to_string());
                }
            }
            tokio::time::sleep(std::time::Duration::from_millis(600)).await;
            continue;
        }

        // 2. Browser-level WebSocket -> Storage.getCookies (видит все HttpOnly cookies Spotify)
        if let Some(ref bws) = browser_ws_cached {
            if let Some(reply) = cdp_rpc_call(bws, "Storage.getCookies").await {
                if let Some(sp_dc) = extract_sp_dc_from_cdp_reply(&reply) {
                    let _ = cdp_rpc_call(bws, "Browser.close").await;
                    let _ = child.kill().await;
                    return Ok(sp_dc);
                }
            }
        }

        // 3. Page-level WebSocket -> Network.getAllCookies + проверка, не закрыл ли пользователь последнюю вкладку
        if let Ok(resp) = client.get(&list_url).send().await {
            if let Ok(arr) = resp.json::<serde_json::Value>().await {
                if let Some(targets) = arr.as_array() {
                    let page_ws_opt = targets
                        .iter()
                        .find(|t| t["type"].as_str() == Some("page"))
                        .and_then(|t| t["webSocketDebuggerUrl"].as_str());
                    if let Some(page_ws) = page_ws_opt {
                        consecutive_dead_polls = 0;
                        if let Some(reply) = cdp_rpc_call(page_ws, "Network.getAllCookies").await {
                            if let Some(sp_dc) = extract_sp_dc_from_cdp_reply(&reply) {
                                if let Some(ref bws) = browser_ws_cached {
                                    let _ = cdp_rpc_call(bws, "Browser.close").await;
                                }
                                let _ = child.kill().await;
                                return Ok(sp_dc);
                            }
                        }
                    } else if cdp_ever_connected {
                        consecutive_dead_polls = consecutive_dead_polls.saturating_add(1);
                        if consecutive_dead_polls >= 3 {
                            if let Some(ref bws) = browser_ws_cached {
                                let _ = cdp_rpc_call(bws, "Browser.close").await;
                            }
                            let _ = child.kill().await;
                            return Err("Окно входа Spotify закрыто до завершения авторизации.".to_string());
                        }
                    }
                }
            }
        }

        tokio::time::sleep(std::time::Duration::from_millis(800)).await;
    }

    if let Some(ref bws) = browser_ws_cached {
        let _ = cdp_rpc_call(bws, "Browser.close").await;
    }
    let _ = child.kill().await;
    Err("Время ожидания входа в Spotify истекло (4 мин). Попробуй ещё раз.".to_string())
}

fn extract_access_token_from_url(url: &str) -> Option<String> {
    let fragment_or_query = url
        .split_once('#')
        .map(|(_, f)| f)
        .or_else(|| url.split_once('?').map(|(_, q)| q))?;
    for pair in fragment_or_query.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            if k == "access_token" {
                let decoded = urlencoding::decode(v)
                    .map(|c| c.into_owned())
                    .unwrap_or_else(|_| v.to_string());
                let clean = decoded.trim().to_string();
                if clean.len() >= 20 {
                    return Some(clean);
                }
            }
        }
    }
    None
}

/// Открывает официальную страницу OAuth Яндекс Музыки в отдельном окне Edge/Chrome/Brave (с CDP),
/// ждёт авторизации и автоматически перехватывает `access_token` из редиректа.
#[cfg(not(target_os = "android"))]
pub async fn capture_yandex_token_via_browser<F>(mut on_status: F) -> Result<String, String>
where
    F: FnMut(String),
{
    let browser_exe = find_chromium_browser_exe().ok_or_else(|| {
        "Не найден Microsoft Edge, Google Chrome или Brave. Установи браузер или вставь OAuth-токен Яндекса вручную."
            .to_string()
    })?;

    let port = {
        let listener = std::net::TcpListener::bind("127.0.0.1:0")
            .map_err(|e| format!("Не удалось открыть локальный порт для входа: {e}"))?;
        listener
            .local_addr()
            .map_err(|e| format!("Ошибка определения порта: {e}"))?
            .port()
    };

    let profile_dir = crate::auth::yandex_dir().join("browser_profile");
    let _ = std::fs::create_dir_all(&profile_dir);

    let login_url = "https://oauth.yandex.ru/authorize?response_type=token&client_id=23cabbbdc6cd418abb4b39c32c41195d";
    let mut cmd = tokio::process::Command::new(&browser_exe);
    cmd.arg(format!("--remote-debugging-port={port}"))
        .arg("--remote-allow-origins=*")
        .arg("--edge-skip-compat-layer-relaunch")
        .arg(format!("--user-data-dir={}", profile_dir.display()))
        .arg("--no-first-run")
        .arg("--no-default-browser-check")
        .arg("--disable-sync")
        .arg("--window-size=520,760")
        .arg(format!("--app={login_url}"));

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Не удалось запустить браузер для входа в Яндекс Музыку: {e}"))?;

    on_status(
        "Открыл окно входа Яндекса — войди в аккаунт, токен Яндекс Музыки подхватится автоматически..."
            .to_string(),
    );

    let client = reqwest::Client::builder()
        .no_proxy()
        .connect_timeout(std::time::Duration::from_secs(2))
        .timeout(std::time::Duration::from_secs(3))
        .build()
        .unwrap_or_else(|_| reqwest::Client::new());

    let ver_url = format!("http://127.0.0.1:{port}/json/version");
    let list_url = format!("http://127.0.0.1:{port}/json/list");
    let start_at = tokio::time::Instant::now();
    let deadline = start_at + std::time::Duration::from_secs(240);
    let mut browser_ws_cached: Option<String> = None;
    let mut cdp_ever_connected = false;
    let mut consecutive_dead_polls: u8 = 0;

    while tokio::time::Instant::now() < deadline {
        let ver_ok = match client.get(&ver_url).send().await {
            Ok(resp) => match resp.json::<serde_json::Value>().await {
                Ok(json) => {
                    if let Some(ws) = json["webSocketDebuggerUrl"].as_str() {
                        browser_ws_cached = Some(ws.to_string());
                        cdp_ever_connected = true;
                        consecutive_dead_polls = 0;
                        true
                    } else {
                        false
                    }
                }
                Err(_) => false,
            },
            Err(_) => false,
        };

        if !ver_ok {
            if cdp_ever_connected {
                consecutive_dead_polls = consecutive_dead_polls.saturating_add(1);
                if consecutive_dead_polls >= 3 {
                    return Err("Окно входа Яндекс Музыки закрыто до завершения авторизации.".to_string());
                }
            } else if start_at.elapsed() > std::time::Duration::from_secs(12) {
                if let Ok(Some(_)) = child.try_wait() {
                    return Err("Не удалось подключиться к окну входа Яндекс Музыки. Попробуй снова или вставь токен вручную.".to_string());
                }
            }
            tokio::time::sleep(std::time::Duration::from_millis(600)).await;
            continue;
        }

        if let Ok(resp) = client.get(&list_url).send().await {
            if let Ok(arr) = resp.json::<serde_json::Value>().await {
                if let Some(targets) = arr.as_array() {
                    let mut has_page = false;
                    for t in targets {
                        if t["type"].as_str() == Some("page") {
                            has_page = true;
                            if let Some(url) = t["url"].as_str() {
                                if let Some(tok) = extract_access_token_from_url(url) {
                                    if let Some(ref bws) = browser_ws_cached {
                                        let _ = cdp_rpc_call(bws, "Browser.close").await;
                                    }
                                    let _ = child.kill().await;
                                    return Ok(tok);
                                }
                            }
                        }
                    }
                    if !has_page && cdp_ever_connected {
                        consecutive_dead_polls = consecutive_dead_polls.saturating_add(1);
                        if consecutive_dead_polls >= 3 {
                            if let Some(ref bws) = browser_ws_cached {
                                let _ = cdp_rpc_call(bws, "Browser.close").await;
                            }
                            let _ = child.kill().await;
                            return Err("Окно входа Яндекс Музыки закрыто до завершения авторизации.".to_string());
                        }
                    } else if has_page {
                        consecutive_dead_polls = 0;
                    }
                }
            }
        }

        tokio::time::sleep(std::time::Duration::from_millis(700)).await;
    }

    if let Some(ref bws) = browser_ws_cached {
        let _ = cdp_rpc_call(bws, "Browser.close").await;
    }
    let _ = child.kill().await;
    Err("Время ожидания входа в Яндекс Музыку истекло (4 мин). Попробуй ещё раз.".to_string())
}
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub use desktop_cookies::{capture_sp_dc_via_browser, capture_yandex_token_via_browser, find_sp_dc};

#[cfg(any(target_os = "android", target_os = "ios"))]
pub fn find_sp_dc() -> Option<String> {
    None
}

#[cfg(target_os = "ios")]
mod ios_cookies {
    use std::ffi::{CStr, CString};
    use std::os::raw::{c_char, c_int};

    extern "C" {
        fn spotirust_ios_auth_capture(
            url_utf8: *const c_char,
            mode: c_int,
            timeout_secs: c_int,
        ) -> *mut c_char;
        fn spotirust_ios_free_str(ptr: *mut c_char);
    }

    async fn run_ios_webview_capture(
        url: &'static str,
        mode: i32,
        timeout_secs: i32,
        cancelled_msg: &'static str,
    ) -> Result<String, String> {
        let res = tokio::task::spawn_blocking(move || -> Option<String> {
            let c_url = CString::new(url).ok()?;
            unsafe {
                let raw = spotirust_ios_auth_capture(
                    c_url.as_ptr(),
                    mode as c_int,
                    timeout_secs as c_int,
                );
                if raw.is_null() {
                    return None;
                }
                let out = CStr::from_ptr(raw).to_string_lossy().trim().to_string();
                spotirust_ios_free_str(raw);
                if out.is_empty() {
                    None
                } else {
                    Some(out)
                }
            }
        })
        .await
        .map_err(|e| format!("Ошибка встроенного окна входа iOS: {e}"))?;

        res.ok_or_else(|| cancelled_msg.to_string())
    }

    /// Открывает встроенный iOS WKWebView со страницей входа Spotify
    /// и автоматически перехватывает HttpOnly cookie `sp_dc`.
    pub async fn capture_sp_dc_via_browser<F>(mut on_status: F) -> Result<String, String>
    where
        F: FnMut(String),
    {
        on_status(
            "Открыл встроенное окно входа Spotify — войди в аккаунт, sp_dc подхватится автоматически..."
                .to_string(),
        );
        run_ios_webview_capture(
            "https://accounts.spotify.com/login?continue=https%3A%2F%2Fopen.spotify.com%2F",
            0,
            240,
            "Окно входа Spotify закрыто до завершения авторизации.",
        )
        .await
    }

    /// Открывает встроенный iOS WKWebView со страницей OAuth Яндекса
    /// и автоматически перехватывает `access_token` из редиректа.
    pub async fn capture_yandex_token_via_browser<F>(mut on_status: F) -> Result<String, String>
    where
        F: FnMut(String),
    {
        on_status(
            "Открыл встроенное окно входа Яндекса — войди в аккаунт, токен подхватится автоматически..."
                .to_string(),
        );
        run_ios_webview_capture(
            "https://oauth.yandex.ru/authorize?response_type=token&client_id=23cabbbdc6cd418abb4b39c32c41195d",
            1,
            240,
            "Окно входа Яндекс Музыки закрыто до завершения авторизации.",
        )
        .await
    }
}

#[cfg(target_os = "ios")]
pub use ios_cookies::{capture_sp_dc_via_browser, capture_yandex_token_via_browser};

#[cfg(target_os = "android")]
pub async fn capture_sp_dc_via_browser<F>(_on_status: F) -> Result<String, String>
where
    F: FnMut(String),
{
    Err("Автоматическое окно браузера на Android пока не поддерживается — вставь cookie sp_dc вручную."
        .to_string())
}

#[cfg(target_os = "android")]
pub async fn capture_yandex_token_via_browser<F>(_on_status: F) -> Result<String, String>
where
    F: FnMut(String),
{
    Err("Автоматическое окно браузера на Android пока не поддерживается — вставь OAuth-токен Яндекс Музыки вручную."
        .to_string())
}
