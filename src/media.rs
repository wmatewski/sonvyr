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

pub const APP_ID: &str = "Sonvyr.Desktop";

/// Gives the application id a name and icon, which Windows shows next to the
/// media controls instead of "Unknown app".
pub fn register_identity() {
    #[cfg(windows)]
    {
        // A failure only leaves the generic name in the media flyout.
        let _ = start_menu_shortcut();
        use std::os::windows::process::CommandExt;
        let icon = crate::backend::data_dir().join("app-icon.png");
        let _ = std::fs::create_dir_all(crate::backend::data_dir());
        let _ = std::fs::write(&icon, include_bytes!("../assets/sonvyr.png"));
        let key = format!(r"HKCU\Software\Classes\AppUserModelId\{APP_ID}");
        let icon = icon.to_string_lossy();
        for (name, value) in [("DisplayName", "Sonvyr"), ("IconUri", icon.as_ref())] {
            let _ = std::process::Command::new("reg")
                .args(["add", &key, "/v", name, "/t", "REG_SZ", "/d", value, "/f"])
                .creation_flags(0x08000000)
                .output();
        }
    }
}

/// Windows names the sender of media controls after the Start menu shortcut
/// that carries its application id. An existing shortcut keeps its target.
#[cfg(windows)]
fn start_menu_shortcut() -> windows::core::Result<()> {
    use windows::{
        Win32::{
            Storage::EnhancedStorage::PKEY_AppUserModel_ID,
            System::Com::{
                CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
                CoUninitialize, IPersistFile, STGM_READWRITE, StructuredStorage::PROPVARIANT,
            },
            UI::Shell::{IShellLinkW, PropertiesSystem::IPropertyStore, ShellLink},
        },
        core::{HSTRING, Interface},
    };
    let Some(roaming) = std::env::var_os("APPDATA") else {
        return Ok(());
    };
    let folder =
        std::path::PathBuf::from(roaming).join(r"Microsoft\Windows\Start Menu\Programs\Sonvyr");
    let path = folder.join("Sonvyr.lnk");
    let file = HSTRING::from(path.as_os_str());
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let result = (|| {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            let stored: IPersistFile = link.cast()?;
            if path.is_file() {
                stored.Load(&file, STGM_READWRITE)?;
            } else if let Ok(executable) = std::env::current_exe() {
                let _ = std::fs::create_dir_all(&folder);
                link.SetPath(&HSTRING::from(executable.as_os_str()))?;
            }
            let properties: IPropertyStore = link.cast()?;
            properties.SetValue(&PKEY_AppUserModel_ID, &PROPVARIANT::from(APP_ID))?;
            properties.Commit()?;
            stored.Save(&file, true)
        })();
        CoUninitialize();
        result
    }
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
