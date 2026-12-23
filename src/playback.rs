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

/// Spotify answers like this when the device to play on has gone away: "not
/// found", or a server error for one that disappeared only moments ago.
pub fn device_lost(error: &str) -> bool {
    ["404", "500", "502", "503"]
        .iter()
        .any(|code| error.starts_with(&format!("Spotify returned {code}")))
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
        Err(e) if device_lost(&e) && local_fallback => {}
        Err(e) => return Err(explain(&e)),
    }

    start_local(client, body).await
}

/// Waits for the player called `name` to appear and makes it the active device,
/// unless another device is already in use.
pub async fn claim(client: AuthCodePkceSpotify, name: String) -> Result<Value, String> {
    for _ in 0..30 {
        let devices =
            match backend::api(&client, reqwest::Method::GET, "/me/player/devices", None).await {
                Ok(devices) => devices,
                Err(e) if device_lost(&e) => Value::Null,
                Err(e) => return Err(e),
            };
        let busy = devices["devices"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|d| d["is_active"] == true);
        if busy {
            return Ok(Value::Null);
        }
        if let Some(id) = named(&devices, &name).first() {
            let body = json!({"device_ids":[id],"play":false});
            match backend::api(&client, reqwest::Method::PUT, "/me/player", Some(body)).await {
                Ok(_) => return Ok(Value::Null),
                Err(e) if device_lost(&e) => {}
                Err(e) => return Err(e),
            }
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    Ok(Value::Null)
}

/// Plays `body` on Sonvyr's own player, starting it if needed.
pub async fn start_local(client: AuthCodePkceSpotify, body: Value) -> Result<(), String> {
    tokio::time::timeout(Duration::from_secs(180), local_player::start())
        .await
        .map_err(|_| "Uruchamianie Soloist trwało zbyt długo.".to_string())?
        .map_err(|e| format!("Nie udało się uruchomić odtwarzacza lokalnego: {e}"))?;

    let name = backend::settings().device_name;
    // Right after the player starts, Spotify may not list it yet, or list it and
    // still answer with a server error. Both pass within a few seconds, so the
    // whole step is repeated instead of showing the first refusal.
    let mut refused = false;
    for attempt in 0..15 {
        if attempt > 0 {
            tokio::time::sleep(Duration::from_millis(600)).await;
        }
        let devices =
            match backend::api(&client, reqwest::Method::GET, "/me/player/devices", None).await {
                Ok(devices) => devices,
                Err(e) if device_lost(&e) => {
                    refused = true;
                    continue;
                }
                Err(e) => return Err(explain(&e)),
            };
        // An earlier run can leave a dead entry with the same name behind.
        for id in named(&devices, &name) {
            let path = format!("/me/player/play?device_id={id}");
            match backend::api(&client, reqwest::Method::PUT, &path, Some(body.clone())).await {
                Ok(_) => return Ok(()),
                Err(e) if device_lost(&e) => {
                    refused = true;
                    // Making it the active device first helps the next attempt.
                    let _ = backend::api(
                        &client,
                        reqwest::Method::PUT,
                        "/me/player",
                        Some(json!({"device_ids":[id],"play":false})),
                    )
                    .await;
                }
                Err(e) => return Err(explain(&e)),
            }
        }
    }
    Err(if refused {
        "Spotify nie przyjęło jeszcze odtwarzacza na tym komputerze. Spróbuj ponownie za chwilę."
            .into()
    } else {
        format!(
            "Przy pierwszym parowaniu otwórz Spotify w tej samej sieci, wybierz {name} w Spotify Connect, a następnie ponów odtwarzanie w Sonvyr."
        )
    })
}

/// Ids of the devices called `name`, the active one first.
fn named<'a>(devices: &'a Value, name: &str) -> Vec<&'a str> {
    let mut found: Vec<&Value> = devices["devices"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|d| d["name"] == name)
        .collect();
    found.sort_by_key(|d| d["is_active"].as_bool() != Some(true));
    found.iter().filter_map(|d| d["id"].as_str()).collect()
}

fn explain(error: &str) -> String {
    if error.contains("Restriction violated") || error.contains("restriction violated") {
        "Wybrane urządzenie Spotify odmówiło tego polecenia. Wybierz inne urządzenie w Spotify Connect lub uruchom Sonvyr Desktop.".into()
    } else if error.starts_with("Spotify returned 403") {
        "Spotify odmówiło odtwarzania. Sprawdź konto Premium, uprawnienia aplikacji i wybrane urządzenie.".into()
    } else if error.starts_with("Spotify returned 404") {
        "Brak aktywnego urządzenia. Wybierz urządzenie w Spotify Connect.".into()
    } else if device_lost(error) {
        "Spotify ma chwilowy problem. Spróbuj ponownie za moment.".into()
    } else {
        error.into()
    }
}

#[cfg(test)]
mod tests {
    use super::Transport;

    #[test]
    fn the_active_device_of_that_name_is_tried_first() {
        let devices = serde_json::json!({"devices":[
            {"id":"old","name":"PC","is_active":false},
            {"id":"other","name":"Phone","is_active":false},
            {"id":"live","name":"PC","is_active":true}]});
        assert_eq!(super::named(&devices, "PC"), ["live", "old"]);
    }

    #[test]
    fn a_server_error_counts_as_a_lost_device() {
        assert!(super::device_lost(
            "Spotify returned 500 Internal Server Error"
        ));
        assert!(!super::device_lost("Spotify returned 403 Forbidden"));
    }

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
