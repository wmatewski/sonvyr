//! Soloist is the authority for local playback. Web API snapshots must never
//! overwrite this stream: Spotify can report an older Connect track/volume.
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use std::time::Duration;
use tokio::sync::mpsc;

#[derive(Clone, Debug)]
pub enum Event {
    Ready(mpsc::Sender<Value>),
    Data(Value),
    Disconnected,
}

pub fn events() -> impl futures_util::Stream<Item = Event> {
    iced::stream::channel(32, async |mut output| {
        loop {
            let Some(endpoint) = crate::local_player::endpoint() else {
                tokio::time::sleep(Duration::from_secs(2)).await;
                continue;
            };
            let connection = tokio::time::timeout(Duration::from_secs(3),
                tokio_tungstenite::connect_async(endpoint)).await;
            if let Ok(Ok((mut socket, _))) = connection {
                let (commands, mut requests) = mpsc::channel::<Value>(32);
                let _ = output.send(Event::Ready(commands)).await;
                let mut heartbeat = tokio::time::interval(Duration::from_secs(5));
                loop {
                    tokio::select! {
                        frame = socket.next() => {
                            match frame {
                                Some(Ok(tokio_tungstenite::tungstenite::Message::Text(text))) => {
                                    if let Ok(value) = serde_json::from_str::<Value>(&text)
                                        && output.send(Event::Data(value)).await.is_err() { return; }
                                }
                                Some(Ok(tokio_tungstenite::tungstenite::Message::Ping(bytes))) => {
                                    if socket.send(tokio_tungstenite::tungstenite::Message::Pong(bytes)).await.is_err() { break; }
                                }
                                Some(Ok(tokio_tungstenite::tungstenite::Message::Close(_))) | Some(Err(_)) | None => break,
                                _ => {}
                            }
                        }
                        Some(request) = requests.recv() => {
                            if socket.send(tokio_tungstenite::tungstenite::Message::Text(request.to_string().into())).await.is_err() { break; }
                        }
                        _ = heartbeat.tick() => {
                            let message = json!({"type":"command","command":"get_state"}).to_string();
                            if socket.send(tokio_tungstenite::tungstenite::Message::Text(message.into())).await.is_err() { break; }
                        }
                    }
                }
                if output.send(Event::Disconnected).await.is_err() { return; }
            }
            tokio::time::sleep(Duration::from_secs(2)).await;
        }
    })
}

pub fn entity(value: &Value) -> Value {
    let d = &value["decorations"];
    let creators = d["creators"].as_array().into_iter().flatten().map(|creator|
        json!({"name":creator["entity"]["decorations"]["identity"]["name"].as_str().unwrap_or("")})).collect::<Vec<_>>();
    let images = d["visual_identity"]["cover"].as_array().cloned().unwrap_or_default();
    json!({"uri":value["uri"],"id":value["uri"].as_str().unwrap_or("").rsplit(':').next().unwrap_or(""),
        "name":d["identity"]["name"],"artists":creators,
        "duration_ms":d["playback"]["duration_ms"],
        "album":{"uri":d["parent"]["entity"]["uri"],"name":d["parent"]["entity"]["decorations"]["identity"]["name"],"images":images}})
}

#[cfg(test)]
mod tests {
    #[test]
    fn entity_preserves_track_identity_and_metadata_on_automatic_change() {
        let value = serde_json::json!({"uri":"spotify:track:new","decorations":{
            "identity":{"name":"New track"},"playback":{"duration_ms":234000},
            "creators":[{"entity":{"decorations":{"identity":{"name":"Artist"}}}}],
            "parent":{"entity":{"uri":"spotify:album:one","decorations":{"identity":{"name":"Album"}}}}}});
        let item = super::entity(&value);
        assert_eq!(item["uri"], "spotify:track:new");
        assert_eq!(item["artists"][0]["name"], "Artist");
        assert_eq!(item["duration_ms"], 234000);
        assert_eq!(item["album"]["name"], "Album");
    }
}
