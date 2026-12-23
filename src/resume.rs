//! The last played track, kept between launches and used to continue it.
use crate::{backend::data_dir, model::Item};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Last {
    pub item: Item,
    pub progress: u64,
    /// The playlist or album the track was played from.
    pub context: String,
    pub volume: f32,
}

impl Last {
    /// The play request that continues the track where it stopped.
    pub fn request(&self) -> Value {
        let in_list = ["spotify:playlist:", "spotify:album:"]
            .iter()
            .any(|kind| self.context.starts_with(kind));
        if in_list {
            json!({"context_uri":self.context,"offset":{"uri":self.item.uri},"position_ms":self.progress})
        } else {
            json!({"uris":[self.item.uri],"position_ms":self.progress})
        }
    }
}

fn path() -> std::path::PathBuf {
    data_dir().join("last-played.json")
}

pub fn load() -> Option<Last> {
    let last: Last = serde_json::from_slice(&std::fs::read(path()).ok()?).ok()?;
    last.item.is_track().then_some(last)
}

pub fn save(last: &Last) {
    if let Ok(bytes) = serde_json::to_vec(last) {
        let _ = std::fs::create_dir_all(data_dir());
        let _ = std::fs::write(path(), bytes);
    }
}

pub fn clear() {
    let _ = std::fs::remove_file(path());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn continues_inside_a_list_at_the_saved_position() {
        let mut last = Last {
            item: Item {
                uri: "spotify:track:one".into(),
                ..Default::default()
            },
            progress: 42_000,
            context: "spotify:playlist:p".into(),
            volume: 0.5,
        };
        assert_eq!(last.request()["offset"]["uri"], "spotify:track:one");
        assert_eq!(last.request()["position_ms"], 42_000);
        last.context = "spotify:artist:a".into();
        assert_eq!(last.request()["uris"][0], "spotify:track:one");
    }
}
