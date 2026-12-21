use crate::session_store;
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
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            compact: false,
            local_fallback: true,
            accent: "mint".into(),
            normalization: false,
            check_updates: true,
            animations: true,
        }
    }
}

pub fn data_dir() -> PathBuf {
    ProjectDirs::from("io", "Sonvyr", "Sonvyr")
        .map(|p| p.data_local_dir().to_path_buf())
        .unwrap_or_else(|| std::env::temp_dir().join("Sonvyr"))
}

pub fn settings() -> Settings {
    std::fs::read(data_dir().join("settings.json"))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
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
    let (title, description, color) = if token_result.is_ok() {
        (
            "Logowanie zakończone",
            "Twoje konto jest połączone. Możesz zamknąć tę kartę i wrócić do Sonvyr.",
            "#8cf5cb",
        )
    } else {
        (
            "Nie udało się zalogować",
            "Wróć do Sonvyr i spróbuj ponownie.",
            "#ffacb7",
        )
    };
    let html = format!(
        r#"<!doctype html><html lang="pl"><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>Sonvyr</title><style>
    *{{box-sizing:border-box}}body{{margin:0;min-height:100vh;display:grid;place-items:center;background:radial-gradient(ellipse at 30% 10%,#244a45,#101321 65%);color:#f2f5fc;font:16px/1.6 system-ui,sans-serif}}main{{max-width:480px;margin:24px;padding:38px;border:1px solid #33434b;border-radius:26px;background:#171e2b;box-shadow:0 24px 80px #080b14aa}}small{{color:#8cf5cb;letter-spacing:.22em;font-weight:700}}h1{{line-height:1.15;font-size:30px;margin:24px 0 12px}}p{{color:#aebbd0}}i{{display:grid;place-items:center;width:48px;height:48px;border-radius:16px;background:{color};color:#10251f;font-style:normal;font-size:25px;margin-top:24px}}button{{border:0;border-radius:12px;padding:12px 20px;background:#8cf5cb;color:#10251f;font-weight:700;cursor:pointer;margin-top:12px}}</style>
    <main><small>◈ SONVYR</small><i>●</i><h1>{title}</h1><p>{description}</p><button onclick="window.close()">Zamknij kartę</button></main></html>"#
    );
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
    if client.auto_reauth().await.is_err() {
        session_store::clear();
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
        client
            .auto_reauth()
            .await
            .map_err(|e| format!("Session expired: {e}"))?;
        let guard = client.get_token();
        let guard = guard.lock().await.map_err(|_| "Token lock failed")?;
        let token = guard.as_ref().ok_or("Please sign in again.")?;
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
    fn durations() {
        assert_eq!(duration(0), "0:00");
        assert_eq!(duration(185999), "3:05");
    }
}
