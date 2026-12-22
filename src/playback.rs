use crate::{backend, local_player};
use rspotify::AuthCodePkceSpotify;
use serde_json::{Value, json};
use std::time::Duration;

/// Coalesce rapid clicks while keeping at most one play/pause request in flight.
/// The UI follows `desired`; completion of an older command cannot change it.
#[derive(Default)]
pub struct Transport {
    pub desired: Option<bool>,
    pub confirmed: Option<bool>,
    in_flight: Option<(u64, bool)>,
    sequence: u64,
}

impl Transport {
    pub fn toggle(&mut self, playing: bool) -> Option<(u64, bool)> {
        if self.in_flight.is_none() {
            self.confirmed = Some(playing);
        }
        self.desired = Some(!playing);
        self.dispatch()
    }

    fn dispatch(&mut self) -> Option<(u64, bool)> {
        if self.in_flight.is_some() {
            return None;
        }
        self.sequence += 1;
        let command = (self.sequence, self.desired?);
        self.in_flight = Some(command);
        Some(command)
    }

    pub fn finish(&mut self, id: u64, succeeded: bool) -> Option<(u64, bool)> {
        let (active, sent) = self.in_flight?;
        if active != id {
            return None;
        }
        self.in_flight = None;
        if succeeded {
            self.confirmed = Some(sent);
        }
        if self.desired != Some(sent) {
            return self.dispatch();
        }
        if !succeeded {
            self.desired = None;
        }
        None
    }

    pub fn pending(&self) -> bool {
        self.in_flight.is_some()
    }

    pub fn accepts(&self, id: u64) -> bool {
        self.in_flight.is_some_and(|(active, _)| active == id)
    }

    pub fn reset(&mut self) {
        self.desired = None;
        self.confirmed = None;
        self.in_flight = None;
        self.sequence += 1;
    }
}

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

    let name = backend::settings().device_name;
    for _ in 0..15 {
        let devices =
            backend::api(&client, reqwest::Method::GET, "/me/player/devices", None).await?;
        if let Some(id) = devices["devices"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|d| d["name"] == name.as_str() && d["id"].as_str().is_some())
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
    Err(format!(
        "Przy pierwszym parowaniu otwórz Spotify w tej samej sieci, wybierz {name} w Spotify Connect, a następnie ponów odtwarzanie w Sonvyr."
    ))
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

#[cfg(test)]
mod tests {
    use super::Transport;

    #[test]
    fn rapid_pause_resume_is_serialized_and_keeps_latest_intent() {
        let mut transport = Transport::default();
        let (pause, state) = transport.toggle(true).unwrap();
        assert!(!state);
        assert!(transport.toggle(false).is_none());
        assert_eq!(transport.desired, Some(true));
        let (resume, state) = transport.finish(pause, true).unwrap();
        assert!(state);
        assert!(transport.finish(pause, true).is_none());
        assert!(transport.pending());
        assert!(transport.finish(resume, true).is_none());
        assert!(!transport.pending());
    }

    #[test]
    fn repeated_clicks_coalesce_without_redundant_commands() {
        let mut transport = Transport::default();
        let (id, _) = transport.toggle(true).unwrap();
        transport.toggle(false);
        transport.toggle(true);
        assert!(transport.finish(id, true).is_none());
        assert_eq!(transport.desired, Some(false));
        assert!(!transport.pending());
    }

    #[test]
    fn failure_releases_intent_and_logout_invalidates_completion() {
        let mut transport = Transport::default();
        let (id, _) = transport.toggle(true).unwrap();
        transport.finish(id, false);
        assert_eq!(transport.desired, None);
        let (old, _) = transport.toggle(false).unwrap();
        transport.reset();
        let (new, _) = transport.toggle(false).unwrap();
        transport.finish(old, true);
        assert!(transport.pending());
        transport.finish(new, true);
        assert!(!transport.pending());
    }
}
