use crate::backend::{REPOSITORY, data_dir};
use semver::Version;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{process::Command, time::Duration};

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    assets: Vec<Asset>,
}
#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
    digest: Option<String>,
}

fn http() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .user_agent("Sonvyr-Updater")
        .timeout(Duration::from_secs(180))
        .build()
        .map_err(|e| e.to_string())
}
async fn release() -> Result<Option<Release>, String> {
    let response = http()?
        .get(format!(
            "https://api.github.com/repos/{REPOSITORY}/releases/latest"
        ))
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if response.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(None);
    }
    response
        .error_for_status()
        .map_err(|e| e.to_string())?
        .json()
        .await
        .map(Some)
        .map_err(|e| e.to_string())
}
fn newer(tag: &str) -> Result<bool, String> {
    let remote = Version::parse(tag.trim_start_matches('v')).map_err(|e| e.to_string())?;
    let current = Version::parse(env!("CARGO_PKG_VERSION")).map_err(|e| e.to_string())?;
    Ok(remote > current)
}
pub async fn check() -> Result<Option<String>, String> {
    let Some(r) = release().await? else {
        return Ok(None);
    };
    if newer(&r.tag_name)? {
        Ok(Some(r.tag_name))
    } else {
        Ok(None)
    }
}
pub async fn install() -> Result<(), String> {
    let r = release().await?.ok_or("No published release found")?;
    if !newer(&r.tag_name)? {
        return Err("No newer release available.".into());
    }
    let a = r
        .assets
        .into_iter()
        .find(|a| a.name == "Sonvyr-Setup.exe")
        .ok_or("Installer asset is missing")?;
    let prefix = format!("https://github.com/{REPOSITORY}/releases/download/");
    if !a.browser_download_url.starts_with(&prefix) {
        return Err("Unexpected download location".into());
    }
    let expected = a
        .digest
        .as_deref()
        .and_then(|d| d.strip_prefix("sha256:"))
        .ok_or("GitHub did not provide a SHA-256 digest for this installer.")?
        .to_owned();
    let response = http()?
        .get(&a.browser_download_url)
        .send()
        .await
        .map_err(|e| e.to_string())?
        .error_for_status()
        .map_err(|e| e.to_string())?;
    if response.content_length().unwrap_or(0) > 200_000_000 {
        return Err("Installer is too large".into());
    }
    let bytes = response.bytes().await.map_err(|e| e.to_string())?;
    if bytes.len() > 200_000_000 {
        return Err("Installer is too large".into());
    }
    let digest: String = Sha256::digest(&bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    if digest != expected.to_ascii_lowercase() {
        return Err("Installer checksum mismatch".into());
    }
    let dir = data_dir().join("updates");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let installer = dir.join(format!("Sonvyr-{}.exe", r.tag_name.trim_start_matches('v')));
    std::fs::write(&installer, bytes).map_err(|e| e.to_string())?;
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        let script = dir.join("apply-update.ps1");
        std::fs::write(&script, "param([int]$ParentId,[string]$Installer)\nWait-Process -Id $ParentId -ErrorAction SilentlyContinue\nStart-Process -FilePath $Installer -ArgumentList '/S','/UPDATE' -Wait\n").map_err(|e| e.to_string())?;
        Command::new("powershell.exe")
            .creation_flags(0x08000000)
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-ExecutionPolicy",
                "Bypass",
                "-File",
            ])
            .arg(script)
            .arg(std::process::id().to_string())
            .arg(installer)
            .spawn()
            .map_err(|e| e.to_string())?;
        Ok(())
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = Command::new(installer);
        Err("Updates are supported on Windows only.".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn versions() {
        assert!(newer("v99.0.0").unwrap());
        assert!(!newer(env!("CARGO_PKG_VERSION")).unwrap());
        assert!(newer("../../bad").is_err());
    }
}
