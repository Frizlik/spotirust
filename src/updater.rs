use regex::Regex;
use std::sync::OnceLock;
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

#[derive(Clone, Debug, PartialEq)]
struct ReleaseAsset {
    name: String,
    download_url: String,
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

fn extract_tag_from_release_url(url: &str) -> Option<String> {
    let (_, after) = url.split_once("/releases/tag/")?;
    let raw_tag = after.split(['?', '#', '/']).next()?.trim();
    if raw_tag.is_empty() {
        return None;
    }
    urlencoding::decode(raw_tag)
        .ok()
        .map(|s| s.into_owned())
        .or_else(|| Some(raw_tag.to_string()))
}

fn parse_expanded_assets(html: &str) -> Vec<ReleaseAsset> {
    static RE_ASSET: OnceLock<Regex> = OnceLock::new();
    let re = RE_ASSET.get_or_init(|| {
        Regex::new(r#"href="(/[^"]+/releases/download/[^"/]+/([^"?#]+))""#).unwrap()
    });
    let mut out = Vec::new();
    for cap in re.captures_iter(html) {
        let path = &cap[1];
        let raw_name = &cap[2];
        let name = urlencoding::decode(raw_name)
            .ok()
            .map(|s| s.into_owned())
            .unwrap_or_else(|| raw_name.to_string());
        let download_url = format!("https://github.com{path}");
        if !out.iter().any(|a: &ReleaseAsset| a.name == name) {
            out.push(ReleaseAsset { name, download_url });
        }
    }
    out
}

fn pick_platform_asset(assets: &[ReleaseAsset]) -> Option<&ReleaseAsset> {
    #[cfg(target_os = "android")]
    {
        assets
            .iter()
            .find(|a| a.name.to_lowercase().ends_with(".apk"))
    }
    #[cfg(target_os = "ios")]
    {
        assets
            .iter()
            .find(|a| a.name.to_lowercase().ends_with(".ipa"))
    }
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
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

/// Проверяет GitHub Releases на наличие новой версии приложения напрямую через github.com
/// (без api.github.com, поэтому не упирается в 403 API rate limit на общих VPN IP!).
pub async fn check_for_updates(repo_raw: &str) -> Result<Option<UpdateInfo>, String> {
    let Some(repo) = normalize_repo(repo_raw) else {
        return Err(
            "Укажи репозиторий обновлений в формате owner/repo (например Frizlik/spotirust)."
                .into(),
        );
    };

    let client = reqwest::Client::builder()
        .user_agent(format!("SpotiRust/{CURRENT_VERSION}"))
        .connect_timeout(Duration::from_secs(8))
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|e| format!("Ошибка HTTP-клиента: {e}"))?;

    let latest_url = format!("https://github.com/{repo}/releases/latest");
    let resp = client
        .get(&latest_url)
        .header("Accept", "text/html,application/xhtml+xml")
        .send()
        .await
        .map_err(|e| format!("Не удалось проверить обновления: {e}"))?;

    if resp.status() == reqwest::StatusCode::NOT_FOUND {
        return Err(format!(
            "Репозиторий {repo} приватный (Private) или не найден. Сделай его Public на GitHub (Settings → Danger Zone → Change visibility)."
        ));
    }
    if !resp.status().is_success() {
        return Err(format!("GitHub Releases вернул {}", resp.status()));
    }

    let final_url = resp.url().as_str().to_string();
    let Some(tag) = extract_tag_from_release_url(&final_url) else {
        return Err(format!(
            "В репозитории {repo} пока нет опубликованных релизов (дождись окончания сборки во вкладке Actions на GitHub)."
        ));
    };

    if !is_newer_version(&tag, CURRENT_VERSION) {
        return Ok(None);
    }

    // Загружаем список файлов релиза напрямую с github.com (без api.github.com)
    let assets_url = format!(
        "https://github.com/{repo}/releases/expanded_assets/{}",
        urlencoding::encode(&tag)
    );
    let assets = match client
        .get(&assets_url)
        .header("Accept", "text/html")
        .send()
        .await
    {
        Ok(r) if r.status().is_success() => r
            .text()
            .await
            .ok()
            .map(|h| parse_expanded_assets(&h))
            .unwrap_or_default(),
        _ => Vec::new(),
    };

    let (download_url, asset_name) = match pick_platform_asset(&assets) {
        Some(a) => (a.download_url.clone(), a.name.clone()),
        None => {
            #[cfg(target_os = "android")]
            let fallback_name = "SpotiRust-Android16-Signed.apk";
            #[cfg(target_os = "ios")]
            let fallback_name = "SpotiRust-iOS.ipa";
            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            let fallback_name = "SpotiRust-Windows-Setup.exe";
            (
                format!(
                    "https://github.com/{repo}/releases/download/{}/{fallback_name}",
                    urlencoding::encode(&tag)
                ),
                fallback_name.to_string(),
            )
        }
    };

    Ok(Some(UpdateInfo {
        version: tag.trim_start_matches('v').trim_start_matches('V').to_string(),
        release_notes: format!("Доступен релиз {tag} на GitHub ({repo})."),
        html_url: final_url,
        download_url,
        asset_name,
    }))
}

/// Скачивает и запускает установщик обновления на Windows (или открывает APK/IPA на Android/iOS)
#[cfg(not(any(target_os = "android", target_os = "ios")))]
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
        return Err(
            "В релизе не найден .exe-установщик — открыта страница релиза в браузере.".into(),
        );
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

#[cfg(any(target_os = "android", target_os = "ios"))]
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
    webbrowser::open(target).map_err(|e| format!("Не удалось открыть ссылку на обновление: {e}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{
        extract_tag_from_release_url, is_newer_version, normalize_repo, parse_expanded_assets,
    };

    #[test]
    fn compares_semver_versions_correctly() {
        assert!(is_newer_version("v1.13.1", "1.13.0"));
        assert!(is_newer_version("1.12.1", "1.12.0"));
        assert!(is_newer_version("2.0.0", "1.99.9"));
        assert!(!is_newer_version("v1.13.0", "1.13.0"));
        assert!(!is_newer_version("1.11.9", "1.12.0"));
    }

    #[test]
    fn normalizes_github_repo_inputs() {
        assert_eq!(
            normalize_repo("https://github.com/Frizlik/spotirust.git"),
            Some("Frizlik/spotirust".into())
        );
        assert_eq!(
            normalize_repo("Frizlik/spotirust/"),
            Some("Frizlik/spotirust".into())
        );
        assert_eq!(normalize_repo("invalid"), None);
    }

    #[test]
    fn extracts_tag_and_assets_without_api_github_com() {
        assert_eq!(
            extract_tag_from_release_url("https://github.com/Frizlik/spotirust/releases/tag/v1.13.1"),
            Some("v1.13.1".into())
        );
        assert_eq!(
            extract_tag_from_release_url("https://github.com/Frizlik/spotirust/releases"),
            None
        );

        let html = r#"<a href="/Frizlik/spotirust/releases/download/v1.20.9/SpotiRust-Windows-Setup.exe">Setup</a><a href="/Frizlik/spotirust/releases/download/v1.20.9/SpotiRust-Android16-Signed.apk">APK</a><a href="/Frizlik/spotirust/releases/download/v1.20.9/SpotiRust-iOS.ipa">IPA</a>"#;
        let assets = parse_expanded_assets(html);
        assert_eq!(assets.len(), 3);
        assert_eq!(assets[0].name, "SpotiRust-Windows-Setup.exe");
        assert_eq!(
            assets[0].download_url,
            "https://github.com/Frizlik/spotirust/releases/download/v1.20.9/SpotiRust-Windows-Setup.exe"
        );
        let picked = super::pick_platform_asset(&assets).expect("platform asset picked");
        assert!(picked.name.ends_with(".exe") || picked.name.ends_with(".apk") || picked.name.ends_with(".ipa"));
    }
}
