//! Spotify's own playlists (Discover Weekly, Daily Mix, editorial lists), read
//! the way Spotify's clients read them, because the Web API hides them. The
//! interface is private and undocumented, so it can change or stop working at
//! any time; everything else in Sonvyr works without it. It uses the same
//! sign-in as the rest of the app and stores nothing of its own.
use crate::{backend, mixes};
use futures_util::{StreamExt, stream};
use librespot_core::{Session, SessionConfig, SpotifyId, SpotifyUri, authentication::Credentials};
use librespot_metadata::{Metadata, Track};
use librespot_protocol::playlist4_external::SelectedListContent;
use protobuf::Message;
use rspotify::{AuthCodePkceSpotify, clients::BaseClient};
use serde_json::{Value, json};
use std::time::Duration;

/// The permission the private interface asks of the sign-in.
pub const SCOPE: &str = "streaming";
/// Saved playlists looked through, and tracks shown of one playlist.
const PLAYLISTS: usize = 500;
const TRACKS: usize = 200;

static SESSION: tokio::sync::Mutex<Option<Session>> = tokio::sync::Mutex::const_new(None);

/// Forgets the connection, as the account is signing out.
pub fn forget() {
    if let Ok(mut session) = SESSION.try_lock()
        && let Some(session) = session.take()
    {
        session.shutdown();
    }
}

async fn token(client: &AuthCodePkceSpotify) -> Result<String, String> {
    // Renews an expired token and reports an expired sign-in.
    backend::api(client, reqwest::Method::GET, "/me", None).await?;
    let guard = client.get_token();
    let guard = guard.lock().await.map_err(|_| "Token lock failed")?;
    let token = guard.as_ref().ok_or(backend::SIGNED_OUT)?;
    if !token.scopes.contains(SCOPE) {
        return Err("Wyloguj się i zaloguj ponownie, aby zobaczyć playlisty od Spotify.".into());
    }
    Ok(token.access_token.clone())
}

async fn connect(token: &str, client_id: Option<&str>) -> Result<Session, String> {
    let mut config = SessionConfig::default();
    if let Some(id) = client_id {
        config.client_id = id.into();
    }
    let session = Session::new(config, None);
    session
        .connect(Credentials::with_access_token(token), false)
        .await
        .map_err(|e| format!("logowanie: {e}"))?;
    // Connecting can succeed while the requests are still refused.
    session
        .login5()
        .auth_token()
        .await
        .map_err(|e| format!("autoryzacja: {e}"))?;
    Ok(session)
}

async fn session(client: &AuthCodePkceSpotify) -> Result<Session, String> {
    let mut saved = SESSION.lock().await;
    if let Some(session) = saved.as_ref().filter(|session| !session.is_invalid()) {
        return Ok(session.clone());
    }
    let token = token(client).await?;
    let attempt = async {
        // Under Sonvyr's own id first, then under the one librespot ships with.
        match connect(&token, Some(backend::CLIENT_ID)).await {
            Ok(session) => Ok(session),
            Err(first) => connect(&token, None)
                .await
                .map_err(|second| format!("{first}; {second}")),
        }
    };
    let session = tokio::time::timeout(Duration::from_secs(30), attempt)
        .await
        .map_err(|_| "przekroczony czas połączenia".to_string())??;
    *saved = Some(session.clone());
    Ok(session)
}

/// Spotify's answer about the words of a track, as it came.
pub async fn lyrics(client: AuthCodePkceSpotify, id: String) -> Result<Value, String> {
    let session = session(&client).await?;
    let id = SpotifyId::from_base62(&id).map_err(|e| e.to_string())?;
    let bytes = session
        .spclient()
        .get_lyrics(&id)
        .await
        .map_err(|e| e.to_string())?;
    serde_json::from_slice(&bytes).map_err(|e| e.to_string())
}

fn list(bytes: &[u8]) -> Result<SelectedListContent, String> {
    SelectedListContent::parse_from_bytes(bytes).map_err(|e| e.to_string())
}

/// Ids of the saved playlists that Spotify made, in the library's order.
fn made_by_spotify(rootlist: &SelectedListContent) -> Vec<String> {
    let contents = &rootlist.contents;
    contents
        .items
        .iter()
        .enumerate()
        .filter_map(|(n, item)| {
            let id = mixes::id_of_uri(item.uri())?;
            let owned = contents
                .meta_items
                .get(n)
                .is_some_and(|meta| meta.owner_username() == "spotify");
            (owned || mixes::made_by_spotify(&id)).then_some(id)
        })
        .collect()
}

pub async fn playlists(client: AuthCodePkceSpotify) -> Result<Vec<String>, String> {
    let session = session(&client).await?;
    let bytes = session
        .spclient()
        .get_rootlist(0, Some(PLAYLISTS))
        .await
        .map_err(|e| e.to_string())?;
    Ok(made_by_spotify(&list(&bytes)?))
}

fn shape(track: &Track) -> Option<Value> {
    let images: Vec<Value> = track
        .album
        .covers
        .iter()
        .filter_map(|image| {
            let id = image.id.to_base16().ok()?;
            Some(json!({"url":format!("https://i.scdn.co/image/{id}"),"width":image.width}))
        })
        .collect();
    let artists: Vec<Value> = track
        .artists
        .iter()
        .map(|artist| json!({"id":artist.id.to_id().unwrap_or_default(),"name":artist.name}))
        .collect();
    Some(json!({
        "name":track.name,
        "uri":track.id.to_uri().ok()?,
        "id":track.id.to_id().ok()?,
        "duration_ms":track.duration.max(0),
        "artists":artists,
        "album":{"name":track.album.name,"uri":track.album.id.to_uri().ok()?,"images":images},
    }))
}

/// The tracks of a playlist, shaped like a page of the Web API.
pub async fn tracks(client: AuthCodePkceSpotify, id: String) -> Result<Value, String> {
    let session = session(&client).await?;
    let uri = SpotifyUri::from_uri(&format!("spotify:playlist:{id}")).map_err(|e| e.to_string())?;
    let SpotifyUri::Playlist { id, .. } = uri else {
        return Err("To nie jest playlista.".into());
    };
    let bytes = session
        .spclient()
        .get_playlist(&id)
        .await
        .map_err(|e| e.to_string())?;
    let uris: Vec<SpotifyUri> = list(&bytes)?
        .contents
        .items
        .iter()
        .filter(|item| item.uri().starts_with("spotify:track:"))
        .filter_map(|item| SpotifyUri::from_uri(item.uri()).ok())
        .take(TRACKS)
        .collect();
    let wanted = uris.len();
    let items: Vec<Value> = stream::iter(uris)
        .map(|uri| {
            let session = session.clone();
            async move { Track::get(&session, &uri).await.ok() }
        })
        .buffered(8)
        .filter_map(|track| async move { track.as_ref().and_then(shape) })
        .collect()
        .await;
    if items.is_empty() && wanted > 0 {
        return Err("nie udało się pobrać utworów".into());
    }
    Ok(json!({ "items": items }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use librespot_protocol::playlist4_external::{Item, ListItems, MetaItem};

    #[test]
    fn only_spotifys_playlists_are_taken_from_the_library() {
        let entry = |uri: &str| {
            let mut item = Item::new();
            item.set_uri(uri.into());
            item
        };
        let owner = |name: &str| {
            let mut meta = MetaItem::new();
            meta.set_owner_username(name.into());
            meta
        };
        let mut contents = ListItems::new();
        contents.items = vec![
            entry("spotify:start-group:abc:Folder"),
            entry("spotify:playlist:mine"),
            entry("spotify:playlist:editorial"),
            entry("spotify:playlist:37i9dQZEVXcWeekly"),
        ];
        contents.meta_items = vec![owner(""), owner("ada"), owner("spotify"), owner("someone")];
        let mut rootlist = SelectedListContent::new();
        rootlist.contents = Some(contents).into();
        assert_eq!(
            made_by_spotify(&rootlist),
            ["editorial", "37i9dQZEVXcWeekly"]
        );
    }
}
