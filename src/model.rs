//! Spotify items as the interface shows them.
use serde_json::Value;

/// A Spotify Connect device.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Device {
    pub id: String,
    pub name: String,
    /// Spotify's device type, such as `Computer` or `Smartphone`.
    pub kind: String,
    pub active: bool,
}

impl Device {
    pub fn icon(&self) -> &'static str {
        match self.kind.to_ascii_lowercase().as_str() {
            "computer" => "computer",
            "smartphone" => "smartphone",
            "tablet" => "tablet",
            "speaker" | "avr" | "audiodongle" => "speaker",
            "tv" | "stb" | "castvideo" => "tv",
            "automobile" => "car",
            "castaudio" => "cast",
            _ => "devices",
        }
    }

    pub fn label(&self) -> &'static str {
        match self.icon() {
            "computer" => "Komputer",
            "smartphone" => "Telefon",
            "tablet" => "Tablet",
            "speaker" => "Głośnik",
            "tv" => "Telewizor",
            "car" => "Samochód",
            "cast" => "Cast",
            _ => "Urządzenie",
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Artist {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Item {
    pub name: String,
    pub subtitle: String,
    pub uri: String,
    pub id: String,
    pub art: String,
    pub album: String,
    pub album_uri: String,
    pub artist_id: String,
    pub artist: String,
    pub duration: u64,
    pub artists: Vec<Artist>,
    /// Added to the queue by hand, not just next in the playlist.
    pub queued: bool,
}

impl Item {
    /// The address of this item on the Spotify web player.
    pub fn link(&self) -> Option<String> {
        let mut parts = self.uri.split(':').skip(1);
        let (kind, id) = (parts.next()?, parts.next()?);
        Some(format!("https://open.spotify.com/{kind}/{id}"))
    }

    pub fn is_track(&self) -> bool {
        self.uri.starts_with("spotify:track:")
    }
}

pub fn string(v: &Value, k: &str) -> String {
    v[k].as_str().unwrap_or("").to_string()
}

pub fn parse_item(v: &Value) -> Item {
    let artists = v["artists"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|x| x["name"].as_str())
                .collect::<Vec<_>>()
                .join(", ")
        })
        .unwrap_or_default();
    // Playlists have an owner instead of artists.
    let subtitle = if artists.is_empty() {
        string(&v["owner"], "display_name")
    } else {
        artists
    };
    let art = v["album"]["images"]
        .as_array()
        .or_else(|| v["images"].as_array())
        .and_then(|a| {
            a.iter()
                .rev()
                .find(|image| image["width"].as_u64().unwrap_or(0) >= 250)
                .or_else(|| a.first())
        })
        .and_then(|x| x["url"].as_str())
        .unwrap_or("")
        .to_string();
    Item {
        name: string(v, "name"),
        subtitle,
        uri: string(v, "uri"),
        id: string(v, "id"),
        art,
        album: string(&v["album"], "name"),
        album_uri: string(&v["album"], "uri"),
        artist_id: string(&v["artists"][0], "id"),
        artist: string(&v["artists"][0], "name"),
        duration: v["duration_ms"].as_u64().unwrap_or(0),
        artists: v["artists"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|artist| Artist {
                id: string(artist, "id"),
                name: string(artist, "name"),
            })
            .filter(|artist| !artist.id.is_empty() && !artist.name.is_empty())
            .collect(),
        queued: v["queued"].as_bool() == Some(true),
    }
}

/// Items of a Spotify paging object, unwrapping the saved and playlist forms.
pub fn items(v: &Value) -> Vec<Item> {
    v["items"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|x| {
            let inner = if !x["track"].is_null() {
                &x["track"]
            } else if !x["item"].is_null() {
                &x["item"]
            } else if x["name"].is_null() && !x["album"].is_null() {
                &x["album"]
            } else {
                x
            };
            let item = parse_item(inner);
            (!item.name.is_empty() && !item.uri.is_empty()).then_some(item)
        })
        .collect()
}
