use crate::backend::{data_dir, settings};
use librespot::{
    connect::{ConnectConfig, Spirc},
    core::{authentication::Credentials, cache::Cache, config::SessionConfig, session::Session},
    playback::{
        audio_backend,
        config::{AudioFormat, Bitrate, PlayerConfig},
        mixer::{self, MixerConfig},
        player::Player,
    },
};
use std::sync::Mutex;
use tokio::task::JoinHandle;

static PLAYER: Mutex<Option<JoinHandle<()>>> = Mutex::new(None);
static START_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

pub fn stop() {
    if let Some(task) = PLAYER.lock().unwrap().take() {
        task.abort();
    }
}

pub async fn start() -> Result<(), String> {
    let _start = START_LOCK.lock().await;
    {
        let mut player = PLAYER.lock().unwrap();
        if player.as_ref().is_some_and(|task| !task.is_finished()) {
            return Ok(());
        }
        player.take();
    }
    let path = data_dir().join("connect");
    std::fs::create_dir_all(&path).map_err(|e| e.to_string())?;
    let cache = Cache::new(Some(&path), Some(&path), None, None).map_err(|e| e.to_string())?;
    let config = SessionConfig::default();
    let credentials = match cache.credentials() {
        Some(c) => c,
        None => {
            let id = config.client_id.clone();
            tokio::task::spawn_blocking(move || {
                librespot_oauth::OAuthClientBuilder::new(
                    &id,
                    "http://127.0.0.1:8898/login",
                    vec!["streaming"],
                )
                .open_in_browser()
                .build()
                .map_err(|e| e.to_string())?
                .get_access_token()
                .map(|t| Credentials::with_access_token(t.access_token))
                .map_err(|e| e.to_string())
            })
            .await
            .map_err(|e| e.to_string())??
        }
    };
    let sink = audio_backend::find(None).ok_or("No audio output is available")?;
    let mixer = mixer::find(None).ok_or("No software mixer is available")?(MixerConfig::default())
        .map_err(|e| e.to_string())?;
    let session = Session::new(config, Some(cache));
    let preferences = settings();
    let player_config = PlayerConfig {
        bitrate: match preferences.bitrate {
            96 => Bitrate::Bitrate96,
            160 => Bitrate::Bitrate160,
            _ => Bitrate::Bitrate320,
        },
        normalisation: preferences.normalization,
        gapless: preferences.gapless,
        ..Default::default()
    };
    let player = Player::new(
        player_config,
        session.clone(),
        mixer.get_soft_volume(),
        move || sink(None, AudioFormat::default()),
    );
    let connect = ConnectConfig {
        name: "Sonvyr Desktop".into(),
        ..Default::default()
    };
    let (_, task) = Spirc::new(connect, session, credentials, player, mixer)
        .await
        .map_err(|e| e.to_string())?;
    let handle = tokio::spawn(async move {
        task.await;
    });
    *PLAYER.lock().unwrap() = Some(handle);
    Ok(())
}
