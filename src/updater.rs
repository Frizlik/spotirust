use serde::Deserialize;
use std::time::Duration;

pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const DEFAULT_UPDATE_REPO: &str = "Frizlik/spotirust";

#[derive(Clone, Debug, PartialEq)]
pub struct UpdateInfo {
    pub version: String,
    pub release_notes: String,
    pub html_url: String,
    pub download_url: String,
    pub asset_name: String,
}

#[derive(Deserialize)]
struct GithubRelease {
    tag_name: String,
    #[serde(default)]
    body: Option<String>,
    html_url: String,
    #[serde(default)]
    assets: Vec<GithubAsset>,
}

#[derive(Deserialize)]
struct GithubAsset {
    name: String,
    browser_download_url: String,
}

fn parse_semver(raw: &str) -> Option<(u64, u64, u64)> {
    let clean = raw.trim().trim_start_matches('v').trim_start_matches('V');
    let core = clean.split('-').next().unwrap_or(clean);
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    let patch = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    Some((major, minor, patch))
}

pub fn is_newer_version(remote: &str, current: &str) -> bool {
    match (parse_semver(remote), parse_semver(current)) {
        (Some(r), Some(c)) => r > c,
        _ => false,
    }
}

fn normalize_repo(raw: &str) -> Option<String> {
    let mut s = raw.trim().trim_end_matches('/').to_string();
    for prefix in [
        "https://github.com/",
        "http://github.com/",
        "github.com/",
    ] {
        if let Some(rest) = s.strip_prefix(prefix) {
            s = rest.to_string();
        }
    }
    let s = s.trim_end_matches(".git").trim_matches('/');
    let mut parts = s.split('/');
    let owner = parts.next()?;
    let repo = parts.next()?;
    if owner.is_empty() || repo.is_empty() {
        return None;
    }
    Some(format!("{owner}/{repo}"))
}

fn pick_platform_asset(assets: &[GithubAsset]) -> Option<&GithubAsset> {
    #[cfg(target_os = "android")]
    {
        assets
            .iter()
            .find(|a| a.name.to_lowercase().ends_with(".apk"))
    }
    #[cfg(not(target_os = "android"))]
    {
        assets
            .iter()
            .find(|a| {
                let n = a.name.to_lowercase();
                n.ends_with(".exe") && n.contains("setup")
            })
            .or_else(|| assets.iter().find(|a| a.name.to_lowercase().ends_with(".exe")))
    }
}

/// Проверяет GitHub Releases на наличие новой версии приложения
pub async fn check_for_updates(repo_raw: &str) -> Result<Option<UpdateInfo>, String> {
    let Some(repo) = normalize_repo(repo_raw) else {
        return Err("Укажи репозиторий обновлений в формате owner/repo (например user/spotirust).".into());
    };

    let client = reqwest::Client::builder()
        .user_agent(format!("SpotiRust/{CURRENT_VERSION}"))
        .connect_timeout(Duration::from_secs(6))
        .timeout(Duration::from_secs(12))
        .build()
        .map_err(|e| format!("Ошибка HTTP-клиента: {e}"))?;

    let url = format!("https://api.github.com/repos/{repo}/releases/latest");
    let resp = client
        .get(&url)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|e| format!("Не удалось проверить обновления: {e}"))?;

    if resp.status() == reqwest::StatusCode::NOT_FOUND {
        let repo_url = format!("https://api.github.com/repos/{repo}");
        if let Ok(r_resp) = client
            .get(&repo_url)
            .header("Accept", "application/vnd.github+json")
            .send()
            .await
        {
            if r_resp.status() == reqwest::StatusCode::NOT_FOUND {
                return Err(format!(
                    "Репозиторий {repo} приватный (Private) или не найден. Сделай его Public на GitHub (Settings → Danger Zone → Change visibility), чтобы лаунчер мог скачивать обновления."
                ));
            }
            if r_resp.status().is_success() {
                return Err(format!(
                    "В репозитории {repo} пока нет опубликованных релизов (дождись окончания сборки во вкладке Actions на GitHub)."
                ));
            }
        }
        return Ok(None);
    }
    if !resp.status().is_success() {
        return Err(format!("GitHub Releases вернул {}", resp.status()));
    }

    let rel: GithubRelease = resp
        .json()
        .await
        .map_err(|e| format!("Ошибка разбора релиза: {e}"))?;

    if !is_newer_version(&rel.tag_name, CURRENT_VERSION) {
        return Ok(None);
    }

    let (download_url, asset_name) = match pick_platform_asset(&rel.assets) {
        Some(a) => (a.browser_download_url.clone(), a.name.clone()),
        None => (rel.html_url.clone(), String::new()),
    };

    Ok(Some(UpdateInfo {
        version: rel.tag_name.trim_start_matches('v').to_string(),
        release_notes: rel.body.unwrap_or_default(),
        html_url: rel.html_url,
        download_url,
        asset_name,
    }))
}

/// Скачивает и запускает установщик обновления на Windows (или открывает APK на Android)
#[cfg(not(target_os = "android"))]
pub async fn download_and_install_update<F>(
    info: &UpdateInfo,
    mut on_progress: F,
) -> Result<(), String>
where
    F: FnMut(u64, Option<u64>),
{
    use std::io::Write;

    if !info.asset_name.to_lowercase().ends_with(".exe") {
        let _ = webbrowser::open(&info.html_url);
        return Err("В релизе не найден .exe-установщик — открыта страница релиза в браузере.".into());
    }

    let client = reqwest::Client::builder()
        .user_agent(format!("SpotiRust/{CURRENT_VERSION}"))
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(300))
        .build()
        .map_err(|e| format!("Ошибка HTTP-клиента: {e}"))?;

    let mut resp = client
        .get(&info.download_url)
        .send()
        .await
        .map_err(|e| format!("Ошибка скачивания обновления: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("Не удалось скачать установщик ({})", resp.status()));
    }

    let total = resp.content_length();
    let safe_ver: String = info
        .version
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '.' || *c == '-' || *c == '_')
        .collect();
    let installer_path = std::env::temp_dir().join(format!("SpotiRust-Setup-{safe_ver}.exe"));

    let mut file = std::fs::File::create(&installer_path)
        .map_err(|e| format!("Не удалось создать файл обновления: {e}"))?;

    let mut downloaded: u64 = 0;
    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| format!("Обрыв загрузки обновления: {e}"))?
    {
        file.write_all(&chunk)
            .map_err(|e| format!("Ошибка записи установщика: {e}"))?;
        downloaded += chunk.len() as u64;
        on_progress(downloaded, total);
    }
    file.flush().map_err(|e| e.to_string())?;
    drop(file);

    std::process::Command::new(&installer_path)
        .spawn()
        .map_err(|e| format!("Не удалось запустить установщик обновления: {e}"))?;

    // Небольшая пауза и выход, чтобы NSIS спокойно заменил spotirust.exe
    tokio::time::sleep(Duration::from_millis(400)).await;
    std::process::exit(0);
}

#[cfg(target_os = "android")]
pub async fn download_and_install_update<F>(
    info: &UpdateInfo,
    _on_progress: F,
) -> Result<(), String>
where
    F: FnMut(u64, Option<u64>),
{
    let target = if !info.download_url.is_empty() {
        &info.download_url
    } else {
        &info.html_url
    };
    webbrowser::open(target).map_err(|e| format!("Не удалось открыть ссылку на APK: {e}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{is_newer_version, normalize_repo};

    #[test]
    fn compares_semver_versions_correctly() {
        assert!(is_newer_version("v1.13.0", "1.12.0"));
        assert!(is_newer_version("1.12.1", "1.12.0"));
        assert!(is_newer_version("2.0.0", "1.99.9"));
        assert!(!is_newer_version("v1.12.0", "1.12.0"));
        assert!(!is_newer_version("1.11.9", "1.12.0"));
    }

    #[test]
    fn normalizes_github_repo_inputs() {
        assert_eq!(
            normalize_repo("https://github.com/user/spotirust.git"),
            Some("user/spotirust".into())
        );
        assert_eq!(
            normalize_repo("user/spotirust/"),
            Some("user/spotirust".into())
        );
        assert_eq!(normalize_repo("invalid"), None);
    }
}
