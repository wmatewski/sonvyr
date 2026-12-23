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
/// Whether Soloist is installed and has a key, so that it can be started.
pub fn ready() -> bool {
    executable().is_file() && root().join("configured").exists()
}
/// Whether the Soloist process is alive.
pub fn running() -> bool {
    PLAYER
        .lock()
        .unwrap()
        .as_mut()
        .is_some_and(|child| matches!(child.try_wait(), Ok(None)))
}
/// Starts again after the old process has released its data folder.
pub async fn restart() -> Result<(), String> {
    stop();
    tokio::time::sleep(Duration::from_millis(800)).await;
    start().await
}
pub fn status() -> String {
    let mut player = PLAYER.lock().unwrap();
    if let Some(child) = player.as_mut() {
        if matches!(child.try_wait(), Ok(None)) {
            return format!("Soloist działa · {}", settings().device_name);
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
    // A player left over from an earlier run keeps its file locked against being
    // overwritten, but not against being renamed out of the way.
    for entry in std::fs::read_dir(&destination)
        .into_iter()
        .flatten()
        .flatten()
    {
        if entry.path().extension().is_some_and(|x| x == "old") {
            let _ = std::fs::remove_file(entry.path());
        }
    }
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |time| time.as_millis());
    for (name, contents) in files {
        let temporary = destination.join(format!("{name}.download"));
        std::fs::write(&temporary, contents).map_err(|e| e.to_string())?;
        let target = destination.join(name);
        if target.exists() {
            std::fs::rename(&target, destination.join(format!("{name}.{stamp}.old")))
                .map_err(|e| e.to_string())?;
        }
        std::fs::rename(temporary, target).map_err(|e| e.to_string())?;
    }
    let output = command()
        .arg("--version")
        .output()
        .await
        .map_err(|e| e.to_string())?;
    if !output.status.success() {
        return Err("Nie można uruchomić pobranego Soloist.".into());
    }
    let _ = std::fs::write(root().join("version"), env!("CARGO_PKG_VERSION"));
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
/// Soloist is updated together with Sonvyr: whenever the app's version differs
/// from the one that last downloaded it, and when Spotify has retired the build.
pub async fn start() -> Result<(), String> {
    {
        // Starting the app and pressing play can ask at the same moment; only
        // one of them downloads.
        static UPDATE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
        let _update = UPDATE.lock().await;
        let downloaded_by = std::fs::read_to_string(root().join("version")).unwrap_or_default();
        if ready() && !running() && downloaded_by != env!("CARGO_PKG_VERSION") {
            // Offline, the player that is already there still works.
            let _ = install().await;
        }
    }
    match launch().await {
        Err(error) if error == EXPIRED => {
            install().await?;
            launch().await
        }
        result => result,
    }
}

const EXPIRED: &str = "Ta wersja Soloist wygasła.";

async fn launch() -> Result<(), String> {
    let _operation = OPERATIONS.lock().await;
    if status().starts_with("Soloist działa") {
        return Ok(());
    }
    if !executable().exists() || !root().join("configured").exists() {
        return Err(
            "Otwórz Ustawienia → Soloist, zainstaluj Soloist i zapisz własny klucz API.".into(),
        );
    }
    let generation = GENERATION.load(Ordering::SeqCst);
    let preferences = settings();
    let mut soloist = command();
    if !preferences.audio_device.is_empty() {
        soloist.args(["--audio-device", &preferences.audio_device]);
    }
    if preferences.exclusive_audio {
        soloist.arg("--exclusive");
    }
    let volume = (preferences.volume.clamp(0.0, 1.0) * 100.0).round() as u32;
    let mut child = soloist
        .arg("--initial-volume")
        .arg(volume.to_string())
        .arg("--device-name")
        .arg(&preferences.device_name)
        .args(["--integrator-name", "Sonvyr", "--data-dir"])
        .arg(state())
        .arg("--cache-dir")
        .arg(root().join("cache"))
        .args([
            "--cache-size",
            "512",
            "--ws",
            "127.0.0.1:0",
            "--volume-normalization",
            if preferences.normalization {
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
            EXPIRED.into()
        } else {
            "Soloist zakończył działanie. Sprawdź klucz API.".into()
        });
    }
    let mut player = PLAYER.lock().unwrap();
    if GENERATION.load(Ordering::SeqCst) != generation {
        return Err("Uruchamianie Soloist anulowane.".into());
    }
    *player = Some(child);
    Ok(())
}

/// A Windows playback device that Soloist can be pointed at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Output {
    pub id: String,
    pub name: String,
}

impl std::fmt::Display for Output {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.name)
    }
}

/// Active playback devices, read from the Windows audio registry.
pub fn audio_outputs() -> Vec<Output> {
    let mut query = std::process::Command::new("reg");
    query.args([
        "query",
        r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\MMDevices\Audio\Render",
        "/s",
    ]);
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut query, 0x08000000);
    query.output().map_or_else(
        |_| Vec::new(),
        |out| parse_outputs(&String::from_utf8_lossy(&out.stdout)),
    )
}

fn parse_outputs(listing: &str) -> Vec<Output> {
    #[derive(Default)]
    struct Device {
        active: bool,
        kind: String,
        maker: String,
    }
    let mut devices = std::collections::BTreeMap::<String, Device>::new();
    let mut key = "";
    for line in listing.lines() {
        if line.starts_with("HKEY") {
            key = line;
            continue;
        }
        let Some(rest) = key.split_once(r"\Audio\Render\").map(|(_, rest)| rest) else {
            continue;
        };
        let (guid, section) = rest.split_once('\\').unwrap_or((rest, ""));
        let mut fields = line.split_whitespace();
        let (Some(name), Some(_type)) = (fields.next(), fields.next()) else {
            continue;
        };
        let value = fields.collect::<Vec<_>>().join(" ");
        let device = devices.entry(guid.to_string()).or_default();
        match (section, name) {
            ("", "DeviceState") => {
                device.active = u32::from_str_radix(value.trim_start_matches("0x"), 16)
                    .is_ok_and(|state| state & 0xF == 1);
            }
            ("Properties", "{a45c254e-df1c-4efd-8020-67d146a850e0},2") => device.kind = value,
            ("Properties", "{b3f8fa53-0004-438e-9003-51a46e139bfc},6") => device.maker = value,
            _ => {}
        }
    }
    devices
        .into_iter()
        .filter(|(_, device)| device.active && !device.kind.is_empty())
        .map(|(guid, device)| Output {
            id: format!("{{0.0.0.00000000}}.{guid}"),
            name: if device.maker.is_empty() {
                device.kind
            } else {
                format!("{} ({})", device.kind, device.maker)
            },
        })
        .collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn lists_only_active_outputs() {
        let listing = r"HKEY_LOCAL_MACHINE\S\MMDevices\Audio\Render\{a}
    DeviceState    REG_DWORD    0x1
HKEY_LOCAL_MACHINE\S\MMDevices\Audio\Render\{a}\Properties
    {a45c254e-df1c-4efd-8020-67d146a850e0},2    REG_SZ    Speakers
    {b3f8fa53-0004-438e-9003-51a46e139bfc},6    REG_SZ    Realtek(R) Audio
HKEY_LOCAL_MACHINE\S\MMDevices\Audio\Render\{b}
    DeviceState    REG_DWORD    0x4
HKEY_LOCAL_MACHINE\S\MMDevices\Audio\Render\{b}\Properties
    {a45c254e-df1c-4efd-8020-67d146a850e0},2    REG_SZ    Headphones";
        let outputs = super::parse_outputs(listing);
        assert_eq!(outputs.len(), 1);
        assert_eq!(outputs[0].id, "{0.0.0.00000000}.{a}");
        assert_eq!(outputs[0].name, "Speakers (Realtek(R) Audio)");
    }

    #[tokio::test]
    async fn rejects_invalid_keys_before_launching() {
        for key in ["", "contains space", "line\nbreak", "żółw"] {
            assert!(super::save_key(key.into()).await.is_err());
        }
        assert!(super::save_key("a".repeat(4097)).await.is_err());
    }
}
