//! Windows media transport controls: media keys, the volume flyout and the
//! lock screen show and steer what Sonvyr plays.
use crate::model::Item;
use iced::futures::{SinkExt, Stream, StreamExt, channel::mpsc};
use souvlaki::{
    MediaControlEvent, MediaControls, MediaMetadata, MediaPlayback, MediaPosition, PlatformConfig,
};
use std::{sync::Mutex, time::Duration};

static SINK: Mutex<Option<mpsc::UnboundedSender<MediaControlEvent>>> = Mutex::new(None);

/// Button presses coming from Windows.
pub fn events() -> impl Stream<Item = MediaControlEvent> {
    iced::stream::channel(16, async |mut output: mpsc::Sender<MediaControlEvent>| {
        let (sender, mut receiver) = mpsc::unbounded();
        if let Ok(mut sink) = SINK.lock() {
            *sink = Some(sender);
        }
        while let Some(event) = receiver.next().await {
            if output.send(event).await.is_err() {
                break;
            }
        }
    })
}

pub struct Media {
    controls: MediaControls,
    /// Track, playing state and a coarse position that Windows was last told.
    shown: Option<(String, bool, u64)>,
}

impl Media {
    pub fn new(window: isize) -> Option<Self> {
        let mut controls = MediaControls::new(PlatformConfig {
            dbus_name: "sonvyr",
            display_name: "Sonvyr",
            hwnd: Some(window as *mut std::ffi::c_void),
        })
        .ok()?;
        controls
            .attach(|event| {
                if let Ok(sink) = SINK.lock()
                    && let Some(sender) = sink.as_ref()
                {
                    let _ = sender.unbounded_send(event);
                }
            })
            .ok()?;
        Some(Self {
            controls,
            shown: None,
        })
    }

    pub fn show(&mut self, item: Option<&Item>, playing: bool, progress: u64) {
        let Some(item) = item else {
            if self.shown.take().is_some() {
                let _ = self.controls.set_playback(MediaPlayback::Stopped);
            }
            return;
        };
        let state = (item.uri.clone(), playing, progress / 5000);
        if self.shown.as_ref() == Some(&state) {
            return;
        }
        if self.shown.as_ref().is_none_or(|shown| shown.0 != state.0) {
            let _ = self.controls.set_metadata(MediaMetadata {
                title: Some(&item.name),
                artist: Some(&item.subtitle),
                album: Some(&item.album),
                cover_url: item.art.starts_with("https://").then_some(&item.art),
                duration: Some(Duration::from_millis(item.duration)),
            });
        }
        let progress = Some(MediaPosition(Duration::from_millis(progress)));
        let _ = self.controls.set_playback(if playing {
            MediaPlayback::Playing { progress }
        } else {
            MediaPlayback::Paused { progress }
        });
        self.shown = Some(state);
    }
}
