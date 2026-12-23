use crate::session_store;
#[cfg(not(test))]
use directories::ProjectDirs;
use rspotify::{
    AuthCodePkceSpotify, Credentials, OAuth,
    clients::{BaseClient, OAuthClient},
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{path::PathBuf, time::Duration};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
};
use url::Url;

pub const REDIRECT: &str = "http://127.0.0.1:8898/callback";
pub const REPOSITORY: &str = "wmatewski/sonvyr";
pub const CLIENT_ID: &str = "6b5ff9a0dd954d31a14fc75e83de6eb3";
/// The error of a request that only signing in again can fix.
pub const SIGNED_OUT: &str = "Sesja Spotify wygasła. Zaloguj się ponownie.";

/// Whether Spotify refused to renew the session, as opposed to being unreachable.
fn refused(error: &str) -> bool {
    error.contains("status code 400") || error.contains("status code 401")
}

static REFRESH_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub compact: bool,
    pub local_fallback: bool,
    pub accent: String,
    pub normalization: bool,
    pub check_updates: bool,
    pub animations: bool,
    pub theme: String,
    pub device_name: String,
    pub autostart_player: bool,
    /// WASAPI endpoint for Soloist; empty follows the Windows default.
    pub audio_device: String,
    pub exclusive_audio: bool,
    /// Revision of the visual design the preferences were saved with.
    pub design: u32,
    /// Show the last played track, paused, after a restart.
    pub resume_last: bool,
    pub show_panel: bool,
    /// Player volume from 0 to 1, as it was when the app was last used.
    pub volume: f32,
}

pub const DEVICE_NAME: &str = "Sonvyr Desktop";
const DESIGN: u32 = 4;

impl Default for Settings {
    fn default() -> Self {
        Self {
            compact: false,
            local_fallback: true,
            accent: "green".into(),
            normalization: false,
            check_updates: true,
            animations: true,
            theme: "dark".into(),
            device_name: DEVICE_NAME.into(),
            autostart_player: true,
            audio_device: String::new(),
            exclusive_audio: false,
            design: DESIGN,
            resume_last: true,
            show_panel: true,
            volume: 0.5,
        }
    }
}

/// Tests sign out and save preferences, so they get a throwaway folder instead
/// of the user's session and settings.
#[cfg(test)]
pub fn data_dir() -> PathBuf {
    std::env::temp_dir().join(format!("sonvyr-tests-{}", std::process::id()))
}

#[cfg(not(test))]
pub fn data_dir() -> PathBuf {
    ProjectDirs::from("io", "Sonvyr", "Sonvyr")
        .map(|p| p.data_local_dir().to_path_buf())
        .unwrap_or_else(|| std::env::temp_dir().join("Sonvyr"))
}

pub fn settings() -> Settings {
    std::fs::read(data_dir().join("settings.json"))
        .ok()
        .and_then(|b| parse_settings(&b))
        .unwrap_or_default()
}

fn parse_settings(bytes: &[u8]) -> Option<Settings> {
    let saved: Value = serde_json::from_slice(bytes).ok()?;
    let design = saved["design"].as_u64().unwrap_or(1);
    let mut settings: Settings = serde_json::from_value(saved).ok()?;
    if design < 2 {
        // The old mint palette belonged to the first design.
        settings.accent = "lavender".into();
    }
    if design < 3 {
        settings.theme = "dark".into();
    }
    if design < u64::from(DESIGN) {
        // The player now starts with the app unless switched off again.
        settings.autostart_player = true;
        settings.design = DESIGN;
    }
    Some(settings)
}

pub fn save_settings(settings: &Settings) -> Result<(), String> {
    std::fs::create_dir_all(data_dir()).map_err(|e| e.to_string())?;
    let b = serde_json::to_vec_pretty(settings).map_err(|e| e.to_string())?;
    std::fs::write(data_dir().join("settings.json"), b).map_err(|e| e.to_string())
}

pub async fn login(id: String) -> Result<AuthCodePkceSpotify, String> {
    if id.trim().is_empty() {
        return Err("Enter a Spotify Client ID in Settings first.".into());
    }
    let listener = TcpListener::bind("127.0.0.1:8898")
        .await
        .map_err(|e| format!("Cannot open login callback: {e}"))?;
    let oauth = OAuth {
        redirect_uri: REDIRECT.into(),
        scopes: [
            "user-read-private",
            "user-library-read",
            "user-library-modify",
            "playlist-read-private",
            "playlist-read-collaborative",
            "playlist-modify-private",
            "playlist-modify-public",
            "user-read-playback-state",
            "user-modify-playback-state",
            "user-read-currently-playing",
            "user-read-recently-played",
            // Lets the same sign-in read Spotify's own playlists.
            crate::private::SCOPE,
        ]
        .into_iter()
        .map(String::from)
        .collect(),
        state: format!("{:032x}", rand::random::<u128>()),
        ..Default::default()
    };
    let config = rspotify::Config {
        token_cached: false,
        ..Default::default()
    };
    let mut client =
        AuthCodePkceSpotify::with_config(Credentials::new(id.trim(), ""), oauth, config);
    let auth_url = client.get_authorize_url(None).map_err(|e| e.to_string())?;
    webbrowser::open(&auth_url).map_err(|e| format!("Cannot open browser: {e}"))?;
    let (result, mut stream) = tokio::time::timeout(Duration::from_secs(180), async {
        loop {
            let (mut stream, _) = listener.accept().await.map_err(|e| e.to_string())?;
            let mut buf = [0u8; 8192];
            let n = tokio::time::timeout(Duration::from_secs(5), stream.read(&mut buf))
                .await
                .map_err(|_| "Callback timed out".to_string())?
                .map_err(|e| e.to_string())?;
            let line = String::from_utf8_lossy(&buf[..n]);
            let path = line.split_whitespace().nth(1).unwrap_or("");
            let url =
                Url::parse(&format!("http://127.0.0.1:8898{path}")).map_err(|e| e.to_string())?;
            if url.path() != "/callback" {
                continue;
            }
            let q: std::collections::HashMap<_, _> = url.query_pairs().into_owned().collect();
            if q.get("state") != Some(&client.oauth.state) {
                continue;
            }
            return Ok::<_, String>((
                q.get("code").cloned().filter(|_| !q.contains_key("error")),
                stream,
            ));
        }
    })
    .await
    .map_err(|_| "Login timed out.".to_string())??;
    let token_result = match result {
        Some(code) => client
            .request_token(&code)
            .await
            .map_err(|e| format!("Spotify authorization failed: {e}")),
        None => Err("Logowanie zostało anulowane w Spotify.".into()),
    };
    let html = callback_page(token_result.is_ok());
    let response = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nCache-Control: no-store\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        html.len(),
        html
    );
    let _ = stream.write_all(response.as_bytes()).await;
    token_result?;
    session_store::activate();
    if let Ok(guard) = client.get_token().lock().await
        && let Some(token) = guard.as_ref()
    {
        let _ = session_store::save(token);
    }
    Ok(client)
}

/// The page the browser shows after Spotify hands the sign-in back.
fn callback_page(success: bool) -> String {
    let (title, description, color, mark) = if success {
        (
            "Konto połączone",
            "Twoja muzyka, playlisty i kolejka czekają już w Sonvyr.",
            "#8cf5cb",
            "M28 47l12 12 25-26",
        )
    } else {
        (
            "Nie udało się zalogować",
            "Wróć do Sonvyr i spróbuj jeszcze raz.",
            "#ffacb7",
            "M32 32l28 28M60 32L32 60",
        )
    };
    include_str!("../assets/callback.html")
        .replace("{{title}}", title)
        .replace("{{description}}", description)
        .replace("{{color}}", color)
        .replace("{{mark}}", mark)
}

pub async fn restore(id: String) -> Option<AuthCodePkceSpotify> {
    if id.trim().is_empty() {
        return None;
    }
    let token = session_store::load()?;
    let oauth = OAuth {
        redirect_uri: REDIRECT.into(),
        ..Default::default()
    };
    let config = rspotify::Config {
        token_cached: false,
        ..Default::default()
    };
    let client = AuthCodePkceSpotify::from_token_with_config(
        token,
        Credentials::new(id.trim(), ""),
        oauth,
        config,
    );
    // Keep the saved session on failure: being offline must not sign the user out.
    if let Err(error) = client.auto_reauth().await {
        if refused(&error.to_string()) {
            session_store::clear();
        }
        return None;
    }
    session_store::activate();
    if let Ok(guard) = client.get_token().lock().await
        && let Some(token) = guard.as_ref()
    {
        let _ = session_store::save(token);
    }
    Some(client)
}

pub async fn api(
    client: &AuthCodePkceSpotify,
    method: reqwest::Method,
    path: &str,
    body: Option<Value>,
) -> Result<Value, String> {
    if !path.starts_with('/') || path.starts_with("//") {
        return Err("Invalid API path".into());
    }
    let token = {
        let _refresh = REFRESH_LOCK.lock().await;
        client.auto_reauth().await.map_err(|e| {
            let error = e.to_string();
            if refused(&error) {
                SIGNED_OUT.to_string()
            } else {
                format!("Nie można połączyć się ze Spotify: {error}")
            }
        })?;
        let guard = client.get_token();
        let guard = guard.lock().await.map_err(|_| "Token lock failed")?;
        let token = guard.as_ref().ok_or(SIGNED_OUT)?;
        let _ = session_store::save(token);
        token.access_token.clone()
    };
    static HTTP: std::sync::OnceLock<reqwest::Client> = std::sync::OnceLock::new();
    let http = HTTP.get_or_init(|| {
        reqwest::Client::builder()
            .timeout(Duration::from_secs(25))
            .build()
            .expect("HTTP client")
    });
    let expects_json = method == reqwest::Method::GET;
    let mut request = http
        .request(method, format!("https://api.spotify.com/v1{path}"))
        .bearer_auth(token);
    if let Some(b) = body {
        request = request.json(&b);
    }
    let response = request.send().await.map_err(|e| e.to_string())?;
    let status = response.status();
    if !status.is_success() {
        let retry = response
            .headers()
            .get("retry-after")
            .and_then(|x| x.to_str().ok())
            .unwrap_or("");
        let retry = retry.to_owned();
        let detail = response
            .json::<Value>()
            .await
            .ok()
            .and_then(|v| v["error"]["message"].as_str().map(str::to_owned))
            .unwrap_or_default();
        if status == reqwest::StatusCode::UNAUTHORIZED || detail.contains("client scope") {
            return Err(SIGNED_OUT.into());
        }
        return Err(format!(
            "Spotify returned {status}{}{}",
            if detail.is_empty() {
                String::new()
            } else {
                format!(": {detail}")
            },
            if retry.is_empty() {
                String::new()
            } else {
                format!(" (retry in {retry}s)")
            }
        ));
    }
    if status == reqwest::StatusCode::NO_CONTENT {
        return Ok(Value::Null);
    }
    let bytes = response.bytes().await.map_err(|e| e.to_string())?;
    // Player commands can succeed with an empty 200 response.
    if bytes.is_empty() || !expects_json {
        return Ok(Value::Null);
    }
    serde_json::from_slice(&bytes)
        .map_err(|_| "Spotify zwróciło nieprawidłową odpowiedź. Spróbuj ponownie.".into())
}

pub fn duration(ms: u64) -> String {
    let sec = ms / 1000;
    format!("{}:{:02}", sec / 60, sec % 60)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn callback_page_is_filled_in() {
        for success in [true, false] {
            assert!(!callback_page(success).contains("{{"));
        }
    }
    #[test]
    fn older_preferences_move_to_the_new_palette() {
        let old = parse_settings(br#"{"accent":"mint","compact":true}"#).unwrap();
        assert_eq!(old.accent, "lavender");
        assert!(old.compact);
        let chosen = parse_settings(br#"{"accent":"mint","design":2}"#).unwrap();
        assert_eq!(chosen.accent, "mint");
    }
    #[test]
    fn durations() {
        assert_eq!(duration(0), "0:00");
        assert_eq!(duration(185999), "3:05");
    }
}
