//! Lyrics of the current track. Spotify's own come first, read through its
//! private interface; when it has none with timing, the public lrclib.net
//! database is asked, which receives the title, artist, album and length.
use crate::{model::Item, private};
use rspotify::AuthCodePkceSpotify;
use serde_json::Value;
use std::time::Duration;

#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    /// When the line starts, in milliseconds. Zero in lyrics without timing.
    pub at: u64,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Lyrics {
    pub lines: Vec<Line>,
    pub synced: bool,
    pub source: &'static str,
}

impl Lyrics {
    /// The line being sung at a position; none before the first one starts.
    pub fn line_at(&self, position: u64) -> Option<usize> {
        if !self.synced {
            return None;
        }
        self.lines
            .partition_point(|line| line.at <= position)
            .checked_sub(1)
    }
}

const SPOTIFY: &str = "Spotify";
const LRCLIB: &str = "LRCLIB";

fn plain(text: &str, source: &'static str) -> Option<Lyrics> {
    let lines: Vec<Line> = text
        .trim()
        .lines()
        .map(|line| Line {
            at: 0,
            text: line.trim().into(),
        })
        .collect();
    (!lines.is_empty()).then_some(Lyrics {
        lines,
        synced: false,
        source,
    })
}

/// Reads the `[mm:ss.xx]text` format. A line may carry several times.
fn lrc(text: &str) -> Option<Lyrics> {
    fn time(tag: &str) -> Option<u64> {
        let (minutes, seconds) = tag.split_once(':')?;
        let seconds: f64 = seconds.parse().ok()?;
        let minutes: u64 = minutes.parse().ok()?;
        (seconds >= 0.0).then(|| minutes * 60_000 + (seconds * 1000.0).round() as u64)
    }
    let mut lines = vec![];
    for raw in text.lines() {
        let mut rest = raw.trim();
        let mut times = vec![];
        while let Some((tag, after)) = rest.strip_prefix('[').and_then(|r| r.split_once(']')) {
            let Some(at) = time(tag) else { break };
            times.push(at);
            rest = after.trim_start();
        }
        lines.extend(times.into_iter().map(|at| Line {
            at,
            text: rest.trim().into(),
        }));
    }
    lines.sort_by_key(|line| line.at);
    (!lines.is_empty()).then_some(Lyrics {
        lines,
        synced: true,
        source: LRCLIB,
    })
}

fn from_spotify(answer: &Value) -> Option<Lyrics> {
    let body = &answer["lyrics"];
    let synced = body["syncType"].as_str() == Some("LINE_SYNCED");
    let lines: Vec<Line> = body["lines"]
        .as_array()?
        .iter()
        .map(|line| Line {
            at: line["startTimeMs"]
                .as_str()
                .and_then(|time| time.parse().ok())
                .unwrap_or(0),
            text: line["words"].as_str().unwrap_or("").into(),
        })
        .collect();
    (!lines.is_empty()).then_some(Lyrics {
        lines,
        synced,
        source: SPOTIFY,
    })
}

fn from_lrclib(record: &Value) -> Option<Lyrics> {
    record["syncedLyrics"]
        .as_str()
        .and_then(lrc)
        .or_else(|| plain(record["plainLyrics"].as_str()?, LRCLIB))
}

/// The search result closest to the track: timed lyrics of the same length.
/// Another recording's timing would run ahead or behind, so it is left out.
fn best(records: &Value, duration: u64) -> Option<Lyrics> {
    let seconds = duration as f64 / 1000.0;
    let near = |record: &&Value| {
        record["duration"]
            .as_f64()
            .is_some_and(|length| (length - seconds).abs() <= 3.0)
    };
    let found: Vec<Lyrics> = records
        .as_array()?
        .iter()
        .filter(near)
        .filter_map(from_lrclib)
        .collect();
    found
        .iter()
        .find(|lyrics| lyrics.synced)
        .or(found.first())
        .cloned()
}

async fn ask(path: &str, query: &[(&str, String)]) -> Result<Option<Value>, String> {
    let failed = || "Nie udało się pobrać tekstu.".to_string();
    let address = url::Url::parse_with_params(&format!("https://lrclib.net/api/{path}"), query)
        .map_err(|_| failed())?;
    let response = reqwest::Client::builder()
        .timeout(Duration::from_secs(15))
        .user_agent("Sonvyr")
        .build()
        .map_err(|_| failed())?
        .get(address)
        .send()
        .await
        .map_err(|_| failed())?;
    if response.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(None);
    }
    response
        .error_for_status()
        .map_err(|_| failed())?
        .json()
        .await
        .map(Some)
        .map_err(|_| failed())
}

async fn lrclib(item: &Item) -> Result<Option<Lyrics>, String> {
    let artist = if item.artist.is_empty() {
        item.subtitle.clone()
    } else {
        item.artist.clone()
    };
    let mut query = vec![("track_name", item.name.clone()), ("artist_name", artist)];
    let mut exact = query.clone();
    exact.push(("album_name", item.album.clone()));
    exact.push(("duration", (item.duration / 1000).to_string()));
    let exact = ask("get", &exact)
        .await?
        .and_then(|record| from_lrclib(&record));
    if exact.as_ref().is_some_and(|lyrics| lyrics.synced) {
        return Ok(exact);
    }
    query.truncate(2);
    let found = ask("search", &query)
        .await?
        .and_then(|records| best(&records, item.duration));
    Ok(match found {
        Some(found) if found.synced => Some(found),
        found => exact.or(found),
    })
}

/// `Ok(None)` means that neither source knows the words.
pub async fn fetch(client: AuthCodePkceSpotify, item: Item) -> Result<Option<Lyrics>, String> {
    let spotify = tokio::time::timeout(
        Duration::from_secs(8),
        private::lyrics(client, item.id.clone()),
    )
    .await
    .ok()
    .and_then(Result::ok)
    .and_then(|answer| from_spotify(&answer));
    if spotify.as_ref().is_some_and(|lyrics| lyrics.synced) {
        return Ok(spotify);
    }
    match lrclib(&item).await {
        Ok(Some(found)) if found.synced => Ok(Some(found)),
        Ok(found) => Ok(spotify.or(found)),
        Err(error) => spotify.map(Some).ok_or(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn timed_lines_are_read_in_order_and_followed() {
        let lyrics =
            lrc("[ar:Ada]\n[00:12.50] one\n[00:30.00][00:05.00]chorus\n[00:20.00]").unwrap();
        let read: Vec<(u64, &str)> = lyrics
            .lines
            .iter()
            .map(|line| (line.at, line.text.as_str()))
            .collect();
        assert_eq!(
            read,
            [
                (5_000, "chorus"),
                (12_500, "one"),
                (20_000, ""),
                (30_000, "chorus")
            ]
        );
        assert_eq!(lyrics.line_at(4_999), None);
        assert_eq!(lyrics.line_at(12_500), Some(1));
        assert_eq!(lyrics.line_at(90_000), Some(3));
    }

    #[test]
    fn spotifys_answer_and_the_closest_recording_are_taken() {
        let answer = json!({"lyrics":{"syncType":"LINE_SYNCED",
            "lines":[{"startTimeMs":"1500","words":"hej"}]}});
        let lyrics = from_spotify(&answer).unwrap();
        assert!(lyrics.synced && lyrics.lines[0].at == 1500);

        let records = json!([
            {"duration":300.0,"syncedLyrics":"[00:01.00]other"},
            {"duration":181.0,"plainLyrics":"words"},
            {"duration":179.0,"syncedLyrics":"[00:01.00]mine"},
        ]);
        assert_eq!(best(&records, 180_000).unwrap().lines[0].text, "mine");
        assert_eq!(best(&records, 100_000), None);
    }
}
