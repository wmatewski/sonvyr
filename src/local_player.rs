use crate::backend::{data_dir, settings};
use std::{
    io::{Cursor, Read},
    path::PathBuf,
    process::Stdio,
    sync::{
        Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};
use tokio::{
    io::AsyncWriteExt,
    process::{Child, Command},
};

const DOWNLOAD: &str = "https://soloist-builds.spotifycdn.com/soloist_release_windows_x86_64.zip";
static GENERATION: AtomicU64 = AtomicU64::new(0);
static PLAYER: Mutex<Option<Child>> = Mutex::new(None);
static OPERATIONS: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

fn root() -> PathBuf {
    data_dir().join("soloist")
}
fn executable() -> PathBuf {
    root().join("bin/soloist.exe")
}
fn state() -> PathBuf {
    root().join("data")
}
pub fn endpoint() -> Option<String> {
    let address = std::fs::read_to_string(state().join("ws.addr")).ok()?;
    let port = std::fs::read_to_string(state().join("ws.port"))
        .ok()?
        .trim()
        .parse::<u16>()
        .ok()?;
    // The local API must stay on loopback; never follow an arbitrary file URL.
    if port == 0 || !matches!(address.trim(), "127.0.0.1" | "::1") {
        return None;
    }
    Some(format!(
        "ws://{}:{port}",
        if address.trim() == "::1" {
            "[::1]"
        } else {
            "127.0.0.1"
        }
    ))
}
fn command() -> Command {
    let mut command = Command::new(executable());
    #[cfg(windows)]
    command.creation_flags(0x08000000);
    command
        .kill_on_drop(true)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    command
}
pub fn stop() {
    GENERATION.fetch_add(1, Ordering::SeqCst);
    if let Some(mut child) = PLAYER.lock().unwrap().take() {
        let _ = child.start_kill();
    }
}
pub fn status() -> String {
    let mut player = PLAYER.lock().unwrap();
    if let Some(child) = player.as_mut() {
        if matches!(child.try_wait(), Ok(None)) {
            return "Soloist działa · Sonvyr Desktop".into();
        }
        player.take();
    }
    if !executable().is_file() {
        "Soloist nie jest zainstalowany".into()
    } else if !root().join("configured").exists() {
        "Soloist zainstalowany · zapisz klucz API".into()
    } else {
        "Soloist gotowy do uruchomienia".into()
    }
}
pub async fn install() -> Result<(), String> {
    let _operation = OPERATIONS.lock().await;
    if !cfg!(all(target_os = "windows", target_arch = "x86_64")) {
        return Err("Soloist wymaga Windows x86_64.".into());
    }
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(180))
        .build()
        .map_err(|e| e.to_string())?;
    let mut response = client
        .get(DOWNLOAD)
        .send()
        .await
        .map_err(|e| e.to_string())?
        .error_for_status()
        .map_err(|e| e.to_string())?;
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|e| e.to_string())? {
        if bytes.len() + chunk.len() > 150 * 1024 * 1024 {
            return Err("Archiwum Soloist jest zbyt duże.".into());
        }
        bytes.extend_from_slice(&chunk);
    }
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|e| e.to_string())?;
    let destination = root().join("bin");
    std::fs::create_dir_all(&destination).map_err(|e| e.to_string())?;
    // Extract only known top-level files. Never trust paths from a downloaded archive.
    let mut files = Vec::new();
    for name in ["soloist.exe", "CHANGELOG.md", "THIRD_PARTY_LICENSES.txt"] {
        let mut file = archive.by_name(name).map_err(|e| e.to_string())?;
        if file.size() > 200 * 1024 * 1024 {
            return Err("Nieprawidłowy rozmiar pliku Soloist.".into());
        }
        let mut contents = Vec::new();
        file.read_to_end(&mut contents).map_err(|e| e.to_string())?;
        files.push((name, contents));
    }
    stop();
    tokio::time::sleep(Duration::from_millis(500)).await;
    for (name, contents) in files {
        let temporary = destination.join(format!("{name}.download"));
        std::fs::write(&temporary, contents).map_err(|e| e.to_string())?;
        std::fs::rename(temporary, destination.join(name)).map_err(|e| e.to_string())?;
    }
    let output = command()
        .arg("--version")
        .output()
        .await
        .map_err(|e| e.to_string())?;
    if !output.status.success() {
        return Err("Nie można uruchomić pobranego Soloist.".into());
    }
    Ok(())
}
pub async fn save_key(key: String) -> Result<(), String> {
    let _operation = OPERATIONS.lock().await;
    let key = key.trim();
    if key.is_empty() || key.len() > 4096 || !key.bytes().all(|b| (33..=126).contains(&b)) {
        return Err("Klucz musi zawierać 1–4096 znaków ASCII bez spacji.".into());
    }
    if !executable().is_file() {
        return Err("Najpierw zainstaluj Soloist.".into());
    }
    stop();
    tokio::time::sleep(Duration::from_millis(500)).await;
    std::fs::create_dir_all(state()).map_err(|e| e.to_string())?;
    let mut child = command()
        .arg("setup-api-key")
        .arg("--data-dir")
        .arg(state())
        .stdin(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    let mut input = child.stdin.take().ok_or("Nie można zapisać klucza.")?;
    input
        .write_all(format!("{key}\n").as_bytes())
        .await
        .map_err(|e| e.to_string())?;
    drop(input);
    let result = tokio::time::timeout(Duration::from_secs(15), child.wait())
        .await
        .map_err(|_| "Przekroczono czas zapisu klucza.")?
        .map_err(|e| e.to_string())?;
    if !result.success() {
        return Err("Soloist nie zapisał klucza API.".into());
    }
    std::fs::write(root().join("configured"), b"1").map_err(|e| e.to_string())?;
    Ok(())
}
pub async fn start() -> Result<(), String> {
    let _operation = OPERATIONS.lock().await;
    if status().starts_with("Soloist działa") {
        return Ok(());
    }
    if !executable().exists() || !root().join("configured").exists() {
        return Err(
            "Otwórz Ustawienia → Odtwarzanie, zainstaluj Soloist i zapisz własny klucz API.".into(),
        );
    }
    let generation = GENERATION.load(Ordering::SeqCst);
    let mut child = command()
        .args([
            "--device-name",
            "Sonvyr Desktop",
            "--integrator-name",
            "Sonvyr",
            "--data-dir",
        ])
        .arg(state())
        .arg("--cache-dir")
        .arg(root().join("cache"))
        .args([
            "--cache-size",
            "512",
            "--ws",
            "127.0.0.1:0",
            "--volume-normalization",
            if settings().normalization {
                "normal"
            } else {
                "off"
            },
        ])
        .spawn()
        .map_err(|e| e.to_string())?;
    tokio::time::sleep(Duration::from_secs(2)).await;
    if let Some(code) = child.try_wait().map_err(|e| e.to_string())? {
        return Err(if code.code() == Some(10) {
            "Wersja Soloist wygasła. Pobierz aktualizację w ustawieniach.".into()
        } else {
            "Soloist zakończył działanie. Sprawdź klucz API i zaktualizuj Soloist.".into()
        });
    }
    let mut player = PLAYER.lock().unwrap();
    if GENERATION.load(Ordering::SeqCst) != generation {
        return Err("Uruchamianie Soloist anulowane.".into());
    }
    *player = Some(child);
    Ok(())
}

#[cfg(test)]
mod tests {
    #[tokio::test]
    async fn rejects_invalid_keys_before_launching() {
        for key in ["", "contains space", "line\nbreak", "żółw"] {
            assert!(super::save_key(key.into()).await.is_err());
        }
        assert!(super::save_key("a".repeat(4097)).await.is_err());
    }
}
