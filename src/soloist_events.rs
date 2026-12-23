//! Questions put to the local Soloist player. It knows its own queue, which the
//! Web API often reports empty for it.
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use std::time::Duration;
use tokio_tungstenite::tungstenite::Message;

/// The upcoming tracks, shaped like the Web API's queue. `None` when Soloist is
/// not running or another device is the one playing.
pub async fn queue() -> Option<Value> {
    let endpoint = crate::local_player::endpoint()?;
    tokio::time::timeout(Duration::from_secs(3), async {
        let (mut socket, _) = tokio_tungstenite::connect_async(endpoint).await.ok()?;
        let request = json!({"type":"command","command":"get_queue"}).to_string();
        socket.send(Message::Text(request.into())).await.ok()?;
        while let Some(Ok(frame)) = socket.next().await {
            let Message::Text(text) = frame else {
                continue;
            };
            let Ok(value) = serde_json::from_str::<Value>(&text) else {
                continue;
            };
            match value["type"].as_str() {
                Some("auth_state") if value["is_active"].as_bool() == Some(false) => return None,
                Some("queue_changed") => return Some(upcoming(&value)),
                _ => {}
            }
        }
        None
    })
    .await
    .ok()?
}

fn upcoming(event: &Value) -> Value {
    let tracks: Vec<Value> = event["upcoming"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|entry| {
            let mut track = entity(&entry["item"]);
            track["queued"] = json!(entry["source"] == "queue");
            track
        })
        .collect();
    json!({ "queue": tracks })
}

pub fn entity(value: &Value) -> Value {
    let d = &value["decorations"];
    let creators = d["creators"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|creator| {
            let creator = &creator["entity"];
            json!({"name":creator["decorations"]["identity"]["name"].as_str().unwrap_or(""),
                "id":creator["uri"].as_str().unwrap_or("").rsplit(':').next().unwrap_or("")})
        })
        .collect::<Vec<_>>();
    // Largest first and with widths, like the Web API, so the same cover is used.
    let images = d["visual_identity"]["cover"]
        .as_array()
        .into_iter()
        .flatten()
        .rev()
        .map(|image| {
            let width = match image["size"].as_str() {
                Some("small") => 64,
                Some("default") => 300,
                _ => 640,
            };
            json!({"url":image["url"],"width":width})
        })
        .collect::<Vec<_>>();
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

    #[test]
    fn the_players_queue_reads_like_spotifys() {
        let event = serde_json::json!({"type":"queue_changed","upcoming":[{"item":{
            "uri":"spotify:track:next","decorations":{"identity":{"name":"Next"},
            "visual_identity":{"cover":[{"url":"s","size":"small"},{"url":"m","size":"default"},
                {"url":"l","size":"large"}]}}}}]});
        let item = crate::model::parse_item(&super::upcoming(&event)["queue"][0]);
        assert_eq!(item.name, "Next");
        assert_eq!(item.art, "m");
    }
}
