//! Автоматическое извлечение cookie `sp_dc` из браузерных профилей.
//! Firefox хранит cookies открытым текстом, Chromium-браузеры — в SQLite
//! с AES-GCM шифрованием (ключ защищён DPAPI текущего пользователя Windows).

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
