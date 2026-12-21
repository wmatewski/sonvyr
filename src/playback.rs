use crate::{backend, local_player};
use rspotify::AuthCodePkceSpotify;
use serde_json::{Value, json};
use std::time::Duration;

pub async fn start(
    client: AuthCodePkceSpotify,
    body: Value,
    local_fallback: bool,
) -> Result<(), String> {
    let result = backend::api(
        &client,
        reqwest::Method::PUT,
        "/me/player/play",
        Some(body.clone()),
    )
    .await;
    match result {
        Ok(_) => return Ok(()),
        Err(e) if e.starts_with("Spotify returned 404") && local_fallback => {}
        Err(e) => return Err(explain(&e)),
    }

    tokio::time::timeout(Duration::from_secs(180), local_player::start())
        .await
        .map_err(|_| "Uruchamianie Soloist trwało zbyt długo.".to_string())?
        .map_err(|e| format!("Nie udało się uruchomić odtwarzacza lokalnego: {e}"))?;

    for _ in 0..15 {
        let devices =
            backend::api(&client, reqwest::Method::GET, "/me/player/devices", None).await?;
        if let Some(id) = devices["devices"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|d| d["name"] == "Sonvyr Desktop" && d["id"].as_str().is_some())
            .and_then(|d| d["id"].as_str())
        {
            backend::api(
                &client,
                reqwest::Method::PUT,
                "/me/player",
                Some(json!({"device_ids":[id],"play":false})),
            )
            .await
            .map_err(|e| explain(&e))?;
            let path = format!("/me/player/play?device_id={id}");
            for attempt in 0..4 {
                match backend::api(&client, reqwest::Method::PUT, &path, Some(body.clone())).await {
                    Ok(_) => return Ok(()),
                    Err(e) if e.starts_with("Spotify returned 404") && attempt < 3 => {
                        tokio::time::sleep(Duration::from_millis(700)).await;
                    }
                    Err(e) => return Err(explain(&e)),
                }
            }
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    Err("Przy pierwszym parowaniu otwórz Spotify w tej samej sieci, wybierz Sonvyr Desktop w Spotify Connect, a następnie ponów odtwarzanie w Sonvyr.".into())
}

fn explain(error: &str) -> String {
    if error.contains("Restriction violated") || error.contains("restriction violated") {
        "Wybrane urządzenie Spotify odmówiło tego polecenia. Wybierz inne urządzenie w Spotify Connect lub uruchom Sonvyr Desktop.".into()
    } else if error.starts_with("Spotify returned 403") {
        "Spotify odmówiło odtwarzania. Sprawdź konto Premium, uprawnienia aplikacji i wybrane urządzenie.".into()
    } else if error.starts_with("Spotify returned 404") {
        "Brak aktywnego urządzenia. Wybierz urządzenie w Spotify Connect.".into()
    } else {
        error.into()
    }
}
