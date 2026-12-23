//! Playlists made by Spotify. The Web API leaves them out of the library and
//! keeps their track lists to itself, but they can be played by address, and the
//! public oEmbed endpoint gives their name and cover. They are remembered from
//! the listening history or added from a link.
use crate::{
    backend::data_dir,
    model::{Item, string},
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::time::Duration;

/// How many are kept; the oldest ones give way to new ones.
const LIMIT: usize = 100;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Mixes {
    /// Newest first.
    pub list: Vec<Item>,
    /// Removed by the user, so the history must not bring them back.
    pub hidden: Vec<String>,
}

impl Mixes {
    pub fn contains(&self, id: &str) -> bool {
        self.list.iter().any(|mix| mix.id == id)
    }

    /// Adds a new playlist in front, or refreshes a known one in place.
    pub fn put(&mut self, mix: Item) {
        match self.list.iter_mut().find(|known| known.id == mix.id) {
            Some(known) => *known = mix,
            None => {
                self.list.insert(0, mix);
                self.list.truncate(LIMIT);
            }
        }
    }

    pub fn remove(&mut self, id: &str) {
        self.list.retain(|mix| mix.id != id);
        if !self.hidden.iter().any(|hidden| hidden == id) {
            self.hidden.push(id.into());
        }
    }
}

fn path() -> std::path::PathBuf {
    data_dir().join("spotify-playlists.json")
}

pub fn load() -> Mixes {
    std::fs::read(path())
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

pub fn save(mixes: &Mixes) {
    if let Ok(bytes) = serde_json::to_vec(mixes) {
        let _ = std::fs::create_dir_all(data_dir());
        let _ = std::fs::write(path(), bytes);
    }
}

pub fn clear() {
    let _ = std::fs::remove_file(path());
}

fn valid(id: &str) -> Option<String> {
    (!id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric())).then(|| id.to_string())
}

/// The id in a playlist address, also the `spotify:user:…:playlist:…` form.
pub fn id_of_uri(uri: &str) -> Option<String> {
    let rest = uri.strip_prefix("spotify:")?;
    let id = rest
        .strip_prefix("playlist:")
        .or_else(|| rest.split_once(":playlist:").map(|(_, id)| id))?;
    valid(id)
}

/// The id in a pasted share link or Spotify address.
pub fn id_of_link(text: &str) -> Option<String> {
    let text = text.trim();
    if let Some(id) = id_of_uri(text) {
        return Some(id);
    }
    let url = url::Url::parse(text).ok()?;
    if url.host_str() != Some("open.spotify.com") {
        return None;
    }
    let mut segments = url.path_segments()?;
    segments.find(|segment| *segment == "playlist")?;
    valid(segments.next()?)
}

/// Whether Spotify made the playlist, going by its id.
pub fn made_by_spotify(id: &str) -> bool {
    id.starts_with("37i9dQZ")
}

fn item(id: &str, answer: &Value) -> Option<Item> {
    let name = string(answer, "title");
    (!name.is_empty()).then(|| Item {
        name,
        subtitle: if made_by_spotify(id) {
            "Spotify".into()
        } else {
            String::new()
        },
        uri: format!("spotify:playlist:{id}"),
        id: id.into(),
        art: string(answer, "thumbnail_url"),
        ..Default::default()
    })
}

/// Asks for the name and cover. Needs no sign-in.
pub async fn fetch(id: String) -> Result<Item, String> {
    let failed = || "Nie udało się pobrać tej playlisty ze Spotify.".to_string();
    let page = format!("https://open.spotify.com/playlist/{id}");
    let address = url::Url::parse_with_params("https://open.spotify.com/oembed", [("url", page)])
        .map_err(|_| failed())?;
    let answer: Value = reqwest::Client::builder()
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|_| failed())?
        .get(address)
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(|_| failed())?
        .json()
        .await
        .map_err(|_| failed())?;
    item(&id, &answer).ok_or_else(failed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_and_addresses_are_recognised() {
        for text in [
            "https://open.spotify.com/playlist/37i9dQZF1DXcBWIGoYBM5M?si=abc",
            " https://open.spotify.com/intl-pl/playlist/37i9dQZF1DXcBWIGoYBM5M ",
            "spotify:playlist:37i9dQZF1DXcBWIGoYBM5M",
            "spotify:user:spotify:playlist:37i9dQZF1DXcBWIGoYBM5M",
        ] {
            assert_eq!(
                id_of_link(text).as_deref(),
                Some("37i9dQZF1DXcBWIGoYBM5M"),
                "{text}"
            );
        }
        for text in [
            "https://example.com/playlist/abc",
            "https://open.spotify.com/album/abc",
            "spotify:playlist:a/../b",
            "daily mix",
        ] {
            assert_eq!(id_of_link(text), None, "{text}");
        }
    }

    #[test]
    fn a_removed_playlist_stays_removed_and_refreshing_keeps_the_order() {
        let mut mixes = Mixes::default();
        for id in ["a", "b"] {
            mixes.put(item(id, &serde_json::json!({"title":id})).unwrap());
        }
        mixes.put(item("a", &serde_json::json!({"title":"A2"})).unwrap());
        assert_eq!(mixes.list[0].id, "b");
        assert_eq!(mixes.list[1].name, "A2");
        mixes.remove("a");
        assert!(!mixes.contains("a") && mixes.hidden == ["a"]);
    }
}
