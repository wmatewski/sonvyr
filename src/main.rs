#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

mod backend;
mod icons;
mod local_player;
mod playback;
mod session_store;
mod updater;

use iced::{
    Background, Border, Color, Element, Length, Task, Theme,
    alignment::{Horizontal, Vertical},
    widget::{
        Space, button, column, container, image, lazy, row, scrollable, slider, text, text_input,
        toggler, tooltip,
    },
};
use rspotify::AuthCodePkceSpotify;
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

const BG: Color = Color::from_rgb(0.043, 0.055, 0.058);
const SIDE: Color = Color::from_rgb(0.059, 0.075, 0.078);
const PANEL: Color = Color::from_rgb(0.075, 0.094, 0.098);
const CARD: Color = Color::from_rgb(0.11, 0.133, 0.137);
const ACCENT: Color = Color::from_rgb(0.647, 0.949, 0.784);
const MUTED: Color = Color::from_rgb(0.64, 0.70, 0.70);
const WHITE: Color = Color::from_rgb(0.95, 0.96, 0.99);
const FILL: Length = Length::Fill;

#[derive(Debug, Clone, PartialEq)]
enum Page {
    Home,
    Search,
    Library,
    Playlist(String, String),
    Album(String, String),
    Artist(String, String),
    AddToPlaylist(String),
    Queue,
    Devices,
    Settings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SettingsTab {
    Account,
    Playback,
    Appearance,
    Updates,
    About,
}

#[derive(Debug, Clone, Default)]
struct Item {
    name: String,
    subtitle: String,
    uri: String,
    id: String,
    art: String,
    album_uri: String,
    duration: u64,
}

fn string(v: &Value, k: &str) -> String {
    v[k].as_str().unwrap_or("").to_string()
}
fn parse_item(v: &Value) -> Item {
    let artists = v["artists"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|x| x["name"].as_str())
                .collect::<Vec<_>>()
                .join(", ")
        })
        .unwrap_or_default();
    let art = v["album"]["images"]
        .as_array()
        .or_else(|| v["images"].as_array())
        .and_then(|a| {
            a.iter()
                .rev()
                .find(|image| image["width"].as_u64().unwrap_or(0) >= 160)
                .or_else(|| a.first())
        })
        .and_then(|x| x["url"].as_str())
        .unwrap_or("")
        .to_string();
    Item {
        name: string(v, "name"),
        subtitle: artists,
        uri: string(v, "uri"),
        id: string(v, "id"),
        art,
        album_uri: string(&v["album"], "uri"),
        duration: v["duration_ms"].as_u64().unwrap_or(0),
    }
}
fn items(v: &Value) -> Vec<Item> {
    v["items"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|x| {
            let t = if !x["track"].is_null() {
                &x["track"]
            } else if !x["item"].is_null() {
                &x["item"]
            } else {
                x
            };
            let i = parse_item(t);
            if i.name.is_empty() || i.uri.is_empty() {
                None
            } else {
                Some(i)
            }
        })
        .collect()
}

struct App {
    page: Page,
    client: Option<AuthCodePkceSpotify>,
    preferences: backend::Settings,
    settings_tab: SettingsTab,
    play_pending: bool,
    query: String,
    saved: Vec<Item>,
    playlists: Vec<Item>,
    recent: Vec<Item>,
    results: Vec<Item>,
    playlist_tracks: Vec<Item>,
    next_pages: HashMap<String, String>,
    devices: Vec<Item>,
    art: HashMap<String, image::Handle>,
    current: Option<Item>,
    playing: bool,
    progress: u64,
    busy: bool,
    notice: String,
    user: String,
    local_starting: bool,
    soloist_key: String,
    soloist_busy: bool,
    update: Option<String>,
    volume: f32,
    shuffle: bool,
    repeat: String,
    queue: Vec<Item>,
    search_kind: String,
    playlist_name: String,
    transition_started: Option<Instant>,
    transition: f32,
    playback_anchor: Option<(Instant, u64)>,
    browser_revision: u64,
    logo: image::Handle,
    art_pending: std::collections::HashSet<String>,
    transport: playback::Transport,
    playback_revision: u64,
    poll_pending: bool,
    poll_after: Instant,
    seek_dragging: bool,
    volume_dragging: bool,
    device_name: String,
    sync_error: bool,
}

#[derive(Clone)]
enum Message {
    Go(Page),
    Query(String),
    SettingsTab(SettingsTab),
    Compact(bool),
    LocalFallback(bool),
    Accent(String),
    Normalization(bool),
    CheckUpdates(bool),
    Animations(bool),
    ResetSettings,
    DismissNotice,
    Login,
    Logged(Result<AuthCodePkceSpotify, String>),
    Restored(Option<AuthCodePkceSpotify>),
    Logout,
    Search,
    SearchKind(String),
    Response(String, Result<Value, String>),
    Play(Item),
    PlaybackStarted(Result<(), String>),
    TransportDone(u64, Result<(), String>),
    PlaybackPolled(u64, Result<Value, String>),
    Toggle,
    Next,
    Previous,
    Seek(f32),
    Volume(f32),
    CommitVolume,
    CommitSeek,
    Like,
    Device(String),
    SoloistKey(String),
    SoloistSave,
    SoloistInstall,
    SoloistDone(Result<(), String>),
    SoloistDashboard,
    LocalStop,
    Local,
    LocalReady(Result<(), String>),
    Tick,
    Frame,
    Art(String, Option<(u32, u32, Vec<u8>)>),
    CheckUpdate,
    UpdateChecked(Result<Option<String>, String>),
    Install,
    Installed(Result<(), String>),
    Shuffle,
    Repeat,
    Enqueue(String),
    More(String),
    PlaylistName(String),
    CreatePlaylist,
    AddTrack(String, String),
}

impl Default for App {
    fn default() -> Self {
        Self {
            page: Page::Home,
            client: None,
            preferences: backend::settings(),
            settings_tab: SettingsTab::Account,
            play_pending: false,
            query: String::new(),
            saved: vec![],
            playlists: vec![],
            recent: vec![],
            results: vec![],
            playlist_tracks: vec![],
            next_pages: HashMap::new(),
            devices: vec![],
            art: HashMap::new(),
            current: None,
            playing: false,
            progress: 0,
            busy: false,
            notice: String::new(),
            user: String::new(),
            local_starting: false,
            soloist_key: String::new(),
            soloist_busy: false,
            update: None,
            volume: 0.5,
            shuffle: false,
            repeat: "off".into(),
            queue: vec![],
            search_kind: "track".into(),
            playlist_name: String::new(),
            transition_started: None,
            transition: 1.0,
            playback_anchor: None,
            browser_revision: 0,
            logo: image::Handle::from_bytes(include_bytes!("../assets/sonvyr.png").as_slice()),
            art_pending: Default::default(),
            transport: Default::default(),
            playback_revision: 0,
            poll_pending: false,
            poll_after: Instant::now(),
            seek_dragging: false,
            volume_dragging: false,
            device_name: String::new(),
            sync_error: false,
        }
    }
}

fn main() -> iced::Result {
    if std::env::args().any(|arg| arg == "--install-soloist") {
        let result = tokio::runtime::Runtime::new()
            .expect("Soloist setup runtime")
            .block_on(local_player::install());
        if let Err(error) = &result {
            let _ = std::fs::create_dir_all(backend::data_dir());
            let _ = std::fs::write(backend::data_dir().join("soloist-install-error.txt"), error);
        }
        std::process::exit(if result.is_ok() { 0 } else { 1 });
    }

    #[cfg(windows)]
    unsafe {
        #[link(name = "shell32")]
        unsafe extern "system" {
            fn SetCurrentProcessExplicitAppUserModelID(id: *const u16) -> i32;
        }
        let id: Vec<u16> = "Sonvyr.Desktop".encode_utf16().chain(Some(0)).collect();
        SetCurrentProcessExplicitAppUserModelID(id.as_ptr());
    }
    iced::application(
        || {
            let mut app = App::default();
            if std::env::args().any(|arg| arg == "--setup-soloist") {
                app.page = Page::Settings;
                app.settings_tab = SettingsTab::Playback;
            }
            let restore = Task::perform(
                backend::restore(backend::CLIENT_ID.into()),
                Message::Restored,
            );
            let update = if app.preferences.check_updates {
                Task::perform(updater::check(), Message::UpdateChecked)
            } else {
                Task::none()
            };
            (app, Task::batch([restore, update]))
        },
        App::update,
        App::view,
    )
    .title("Sonvyr")
    .font(include_bytes!("../assets/InterVariable.ttf").as_slice())
    .default_font(iced::Font::with_name("Inter Variable"))
    .theme(|app: &App| {
        Theme::custom(
            "Sonvyr",
            iced::theme::Palette {
                background: BG,
                text: WHITE,
                primary: app.accent(),
                success: ACCENT,
                warning: Color::from_rgb(0.94, 0.77, 0.43),
                danger: Color::from_rgb(0.96, 0.48, 0.48),
            },
        )
    })
    .subscription(|app: &App| {
        let tick = if app.client.is_some() {
            iced::time::every(Duration::from_secs(3)).map(|_| Message::Tick)
        } else {
            iced::Subscription::none()
        };
        let frame = if app.transition_started.is_some() && app.preferences.animations {
            iced::time::every(Duration::from_millis(16)).map(|_| Message::Frame)
        } else if app.playing && app.playback_anchor.is_some() {
            iced::time::every(Duration::from_millis(250)).map(|_| Message::Frame)
        } else {
            iced::Subscription::none()
        };
        iced::Subscription::batch([tick, frame])
    })
    .window(iced::window::Settings {
        size: iced::Size::new(1280.0, 820.0),
        min_size: Some(iced::Size::new(1000.0, 680.0)),
        icon: {
            let pixels = ::image::load_from_memory(include_bytes!("../assets/sonvyr.png"))
                .expect("Application icon")
                .into_rgba8();
            iced::window::icon::from_rgba(pixels.to_vec(), pixels.width(), pixels.height()).ok()
        },
        ..Default::default()
    })
    .run()
}

impl App {
    fn animate_navigation(&mut self) {
        if !self.preferences.animations {
            return;
        }
        self.transition_started = Some(Instant::now());
        self.transition = 0.0;
    }
    fn save_preferences(&mut self) -> Task<Message> {
        self.notice = match backend::save_settings(&self.preferences) {
            Ok(()) => "Ustawienia zapisane.".into(),
            Err(e) => format!("Nie udało się zapisać ustawień: {e}"),
        };
        Task::none()
    }
    fn accent(&self) -> Color {
        match self.preferences.accent.as_str() {
            "violet" => Color::from_rgb(0.75, 0.65, 1.0),
            "blue" => Color::from_rgb(0.48, 0.76, 1.0),
            _ => ACCENT,
        }
    }
    fn request(
        &self,
        key: &str,
        method: reqwest::Method,
        path: String,
        body: Option<Value>,
    ) -> Task<Message> {
        let Some(client) = self.client.clone() else {
            return Task::none();
        };
        let key = key.to_string();
        Task::perform(
            async move { backend::api(&client, method, &path, body).await },
            move |r| Message::Response(key.clone(), r),
        )
    }
    fn get(&self, key: &str, path: &str) -> Task<Message> {
        self.request(key, reqwest::Method::GET, path.into(), None)
    }
    fn command(&self, method: reqwest::Method, path: &str, body: Option<Value>) -> Task<Message> {
        self.request("command", method, path.into(), body)
    }
    fn invalidate_playback(&mut self) {
        self.playback_revision += 1;
        self.poll_after = Instant::now() + Duration::from_millis(1200);
    }
    fn refresh_playback_soon(&self) -> Task<Message> {
        Task::perform(
            async { tokio::time::sleep(Duration::from_millis(1250)).await },
            |_| Message::Tick,
        )
    }
    fn poll_playback(&mut self) -> Task<Message> {
        if self.poll_pending
            || self.play_pending
            || self.transport.pending()
            || self.seek_dragging
            || self.volume_dragging
            || Instant::now() < self.poll_after
        {
            return Task::none();
        }
        let Some(client) = self.client.clone() else {
            return Task::none();
        };
        self.poll_pending = true;
        let revision = self.playback_revision;
        Task::perform(
            async move { backend::api(&client, reqwest::Method::GET, "/me/player", None).await },
            move |result| Message::PlaybackPolled(revision, result),
        )
    }
    fn set_playing(&mut self, playing: bool) {
        self.playing = playing;
        self.playback_anchor = playing.then(|| (Instant::now(), self.progress));
    }
    fn send_transport(&self, id: u64, playing: bool) -> Task<Message> {
        let Some(client) = self.client.clone() else {
            return Task::none();
        };
        Task::perform(
            async move {
                backend::api(
                    &client,
                    reqwest::Method::PUT,
                    if playing {
                        "/me/player/play"
                    } else {
                        "/me/player/pause"
                    },
                    None,
                )
                .await
                .map(|_| ())
            },
            move |result| Message::TransportDone(id, result),
        )
    }
    fn refresh(&mut self) -> Task<Message> {
        Task::batch([
            self.get("profile", "/me"),
            self.get("saved", "/me/tracks?limit=50"),
            self.get("playlists", "/me/playlists?limit=50"),
            self.get("recent", "/me/player/recently-played?limit=30"),
            self.poll_playback(),
            self.get("devices", "/me/player/devices"),
        ])
    }
    fn fetch_art(&mut self, list: &[Item]) -> Task<Message> {
        let mut urls = std::collections::HashSet::new();
        Task::batch(
            list.iter()
                .filter(|i| {
                    i.art.starts_with("https://")
                        && !self.art.contains_key(&i.art)
                        && self.art_pending.insert(i.art.clone())
                        && urls.insert(i.art.clone())
                })
                .map(|i| {
                    let url = i.art.clone();
                    Task::perform(
                        async move {
                            let result = async {
                                static LIMIT: tokio::sync::Semaphore =
                                    tokio::sync::Semaphore::const_new(6);
                                let _permit = LIMIT.acquire().await.ok()?;
                                static HTTP: std::sync::OnceLock<reqwest::Client> =
                                    std::sync::OnceLock::new();
                                let r = HTTP
                                    .get_or_init(|| {
                                        reqwest::Client::builder()
                                            .timeout(Duration::from_secs(12))
                                            .build()
                                            .expect("Artwork HTTP client")
                                    })
                                    .get(&url)
                                    .send()
                                    .await
                                    .ok()?
                                    .error_for_status()
                                    .ok()?;
                                if r.content_length().unwrap_or(0) > 2_000_000 {
                                    return None;
                                }
                                let b = r.bytes().await.ok()?;
                                if b.len() > 2_000_000 {
                                    return None;
                                }
                                if !matches!(
                                    ::image::guess_format(&b).ok()?,
                                    ::image::ImageFormat::Jpeg | ::image::ImageFormat::Png
                                ) {
                                    return None;
                                }
                                // Decode and resize away from the UI/render thread.
                                tokio::task::spawn_blocking(move || {
                                    let mut reader =
                                        ::image::ImageReader::new(std::io::Cursor::new(b))
                                            .with_guessed_format()
                                            .ok()?;
                                    let mut limits = ::image::Limits::default();
                                    limits.max_image_width = Some(4096);
                                    limits.max_image_height = Some(4096);
                                    limits.max_alloc = Some(64 * 1024 * 1024);
                                    reader.limits(limits);
                                    let decoded =
                                        reader.decode().ok()?.thumbnail(192, 192).into_rgba8();
                                    Some((decoded.width(), decoded.height(), decoded.into_raw()))
                                })
                                .await
                                .ok()?
                            }
                            .await;
                            (url, result)
                        },
                        |(url, b)| Message::Art(url, b),
                    )
                }),
        )
    }
    fn update(&mut self, msg: Message) -> Task<Message> {
        // Progress and slider updates must not reconstruct the library widget tree.
        if !matches!(
            &msg,
            Message::Frame
                | Message::Tick
                | Message::Seek(_)
                | Message::Volume(_)
                | Message::PlaybackPolled(..)
                | Message::TransportDone(..)
        ) && !matches!(&msg, Message::Response(key, _) if key == "playback")
        {
            self.browser_revision = self.browser_revision.wrapping_add(1);
        }
        match msg {
            Message::PlaybackPolled(revision, result) => {
                self.poll_pending = false;
                if revision != self.playback_revision {
                    return self.poll_playback();
                }
                if self.client.is_none()
                    || self.transport.pending()
                    || self.play_pending
                    || self.seek_dragging
                    || self.volume_dragging
                    || Instant::now() < self.poll_after
                {
                    return Task::none();
                }
                self.transport.desired = None;
                self.update(Message::Response("playback".into(), result))
            }
            Message::TransportDone(id, result) => {
                if !self.transport.accepts(id) {
                    return Task::none();
                }
                let failed = result.is_err();
                let next = self.transport.finish(id, !failed);
                if let Some((id, playing)) = next {
                    return self.send_transport(id, playing);
                }
                if self.client.is_none() {
                    return Task::none();
                }
                if let Err(error) = result {
                    self.set_playing(self.transport.confirmed.unwrap_or(false));
                    self.notice = error;
                    self.browser_revision += 1;
                    self.poll_after = Instant::now();
                    return self.poll_playback();
                }
                self.poll_after = Instant::now() + Duration::from_millis(1200);
                self.refresh_playback_soon()
            }
            Message::Go(page) => {
                if self.page != page {
                    self.animate_navigation();
                }
                self.notice.clear();
                if matches!(
                    page,
                    Page::Playlist(..) | Page::Album(..) | Page::Artist(..)
                ) {
                    self.playlist_tracks.clear();
                    self.next_pages.remove("playlist");
                }
                let task = match &page {
                    Page::Playlist(id, _) => {
                        self.get("playlist", &format!("/playlists/{id}/items?limit=50"))
                    }
                    Page::Album(id, _) => {
                        self.get("album", &format!("/albums/{id}/tracks?limit=50"))
                    }
                    Page::Artist(id, _) => {
                        self.get("artist", &format!("/artists/{id}/albums?limit=50"))
                    }
                    Page::Devices => self.get("devices", "/me/player/devices"),
                    Page::Queue => self.get("queue", "/me/player/queue"),
                    _ => Task::none(),
                };
                self.page = page;
                task
            }
            Message::Query(q) => {
                self.query = q;
                Task::none()
            }
            Message::SettingsTab(tab) => {
                self.settings_tab = tab;
                self.notice.clear();
                Task::none()
            }
            Message::Compact(value) => {
                self.preferences.compact = value;
                self.save_preferences()
            }
            Message::LocalFallback(value) => {
                self.preferences.local_fallback = value;
                self.save_preferences()
            }
            Message::Accent(value) => {
                self.preferences.accent = value;
                self.save_preferences()
            }
            Message::Normalization(value) => {
                self.preferences.normalization = value;
                self.save_preferences()
            }
            Message::CheckUpdates(value) => {
                self.preferences.check_updates = value;
                self.save_preferences()
            }
            Message::Animations(value) => {
                self.preferences.animations = value;
                if !value {
                    self.transition_started = None;
                    self.transition = 1.0;
                }
                self.save_preferences()
            }
            Message::ResetSettings => {
                self.preferences = backend::Settings::default();
                self.save_preferences()
            }
            Message::DismissNotice => {
                self.notice.clear();
                Task::none()
            }
            Message::PlaybackStarted(result) => {
                self.play_pending = false;
                self.notice = match result {
                    Ok(()) => String::new(),
                    Err(e) => e,
                };
                self.poll_after = if self.notice.is_empty() {
                    Instant::now() + Duration::from_millis(1200)
                } else {
                    Instant::now()
                };
                if self.notice.is_empty() {
                    self.refresh_playback_soon()
                } else {
                    self.poll_playback()
                }
            }
            Message::Login => {
                if self.busy {
                    return Task::none();
                }
                self.busy = true;
                self.notice = "Dokończ logowanie w otwartej karcie przeglądarki.".into();
                let id = backend::CLIENT_ID.into();
                Task::perform(backend::login(id), Message::Logged)
            }
            Message::Logged(r) => {
                self.busy = false;
                match r {
                    Ok(c) => {
                        self.client = Some(c);
                        self.notice = "Konto Spotify połączone. Miłego słuchania!".into();
                        self.page = Page::Home;
                        self.animate_navigation();
                        self.refresh()
                    }
                    Err(e) => {
                        self.notice = e;
                        self.page = Page::Settings;
                        Task::none()
                    }
                }
            }
            Message::Restored(Some(client)) if self.client.is_none() && !self.busy => {
                self.client = Some(client);
                self.refresh()
            }
            Message::Restored(_) => Task::none(),
            Message::Logout => {
                local_player::stop();
                session_store::clear();
                self.client = None;
                self.invalidate_playback();
                self.transport.reset();
                self.playback_anchor = None;
                self.device_name.clear();
                self.current = None;
                self.playing = false;
                self.saved.clear();
                self.playlists.clear();
                self.recent.clear();
                self.results.clear();
                self.devices.clear();
                self.art.clear();
                self.queue.clear();
                self.user.clear();
                self.page = Page::Home;
                self.notice = "Wylogowano z konta Spotify.".into();
                Task::none()
            }
            Message::Search => {
                let q = self.query.trim().to_owned();
                if q.is_empty() {
                    return Task::none();
                }
                if self.page != Page::Search {
                    self.animate_navigation();
                }
                self.page = Page::Search;
                let encoded: String = url::form_urlencoded::byte_serialize(q.as_bytes()).collect();
                self.get(
                    "search",
                    &format!("/search?q={encoded}&type={}&limit=10", self.search_kind),
                )
            }
            Message::SearchKind(kind) => {
                self.search_kind = kind;
                self.results.clear();
                self.update(Message::Search)
            }
            Message::Response(key, result) => {
                let v = match result {
                    Ok(v) => v,
                    Err(e) => {
                        if key != "playback" {
                            self.notice = e;
                        } else {
                            self.sync_error = true;
                            self.playback_anchor = None;
                            self.poll_after = Instant::now() + Duration::from_secs(10);
                        }
                        return Task::none();
                    }
                };
                let mut art_list = Vec::new();
                let base_key = key.trim_end_matches("_more");
                let search_plural = format!("{}s", self.search_kind);
                let page = if base_key == "search" {
                    &v[&search_plural]
                } else {
                    &v
                };
                if let Some(next) = page["next"].as_str() {
                    if let Ok(url) = url::Url::parse(next)
                        && url.scheme() == "https"
                        && url.host_str() == Some("api.spotify.com")
                        && let Some(path) = url.as_str().strip_prefix("https://api.spotify.com/v1")
                    {
                        self.next_pages.insert(base_key.into(), path.into());
                    }
                } else {
                    self.next_pages.remove(base_key);
                }
                match key.as_str() {
                    "profile" => self.user = string(&v, "display_name"),
                    "saved" => {
                        self.saved = items(&v);
                        art_list = self.saved.clone();
                    }
                    "playlists" => {
                        self.playlists = items(&v);
                        art_list = self.playlists.clone();
                    }
                    "recent" => {
                        self.recent = items(&v);
                        let mut seen = std::collections::HashSet::new();
                        self.recent.retain(|i| seen.insert(i.uri.clone()));
                        art_list = self.recent.clone();
                    }
                    "search" => {
                        self.results = items(&v[&search_plural]);
                        art_list = self.results.clone();
                    }
                    "playlist" | "album" | "artist" => {
                        self.playlist_tracks = items(&v);
                        art_list = self.playlist_tracks.clone();
                    }
                    "saved_more" => {
                        art_list = items(&v);
                        self.saved.extend(art_list.clone());
                    }
                    "playlists_more" => {
                        art_list = items(&v);
                        self.playlists.extend(art_list.clone());
                    }
                    "playlist_more" | "album_more" | "artist_more" => {
                        art_list = items(&v);
                        self.playlist_tracks.extend(art_list.clone());
                    }
                    "devices" => {
                        self.devices = v["devices"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .map(|d| Item {
                                name: string(d, "name"),
                                id: string(d, "id"),
                                subtitle: string(d, "type"),
                                ..Default::default()
                            })
                            .collect();
                    }
                    "queue" => {
                        self.queue = v["queue"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .map(parse_item)
                            .collect();
                        art_list = self.queue.clone();
                    }
                    "created" | "added" => {
                        self.notice = if key == "created" {
                            "Playlista została utworzona."
                        } else {
                            "Utwór został dodany do playlisty."
                        }
                        .into();
                        self.page = Page::Library;
                        if key == "created" {
                            self.playlist_name.clear();
                            return self.get("playlists", "/me/playlists?limit=50");
                        }
                    }
                    "playback" => {
                        self.sync_error = false;
                        let old_uri = self.current.as_ref().map(|i| i.uri.clone());
                        let old_playing = self.playing;
                        self.playing = v["is_playing"].as_bool().unwrap_or(false);
                        self.progress = v["progress_ms"].as_u64().unwrap_or(0);
                        self.playback_anchor = if self.playing {
                            Some((Instant::now(), self.progress))
                        } else {
                            None
                        };
                        self.shuffle = v["shuffle_state"].as_bool().unwrap_or(false);
                        self.repeat = string(&v, "repeat_state");
                        if self.repeat.is_empty() {
                            self.repeat = "off".into();
                        }
                        self.device_name = string(&v["device"], "name");
                        if let Some(vol) = v["device"]["volume_percent"].as_f64() {
                            self.volume = vol as f32 / 100.0;
                        }
                        self.current = if v["item"].is_null() {
                            None
                        } else {
                            Some(parse_item(&v["item"]))
                        };
                        if let Some(i) = &self.current {
                            art_list.push(i.clone());
                        }
                        if old_uri != self.current.as_ref().map(|i| i.uri.clone())
                            || old_playing != self.playing
                        {
                            self.browser_revision += 1;
                        }
                    }
                    "command" => {
                        self.invalidate_playback();
                        return self.refresh_playback_soon();
                    }
                    _ => {}
                }
                self.fetch_art(&art_list)
            }
            Message::Play(i) => {
                if self.play_pending || self.transport.pending() {
                    return Task::none();
                }
                let Some(client) = self.client.clone() else {
                    self.page = Page::Settings;
                    self.settings_tab = SettingsTab::Account;
                    self.notice = "Zaloguj się, aby odtwarzać muzykę.".into();
                    return Task::none();
                };
                self.invalidate_playback();
                if i.uri.starts_with("spotify:track:") {
                    self.current = Some(i.clone());
                    self.progress = 0;
                    self.set_playing(true);
                }
                let body = if i.uri.starts_with("spotify:playlist:")
                    || i.uri.starts_with("spotify:album:")
                {
                    json!({"context_uri":i.uri})
                } else if let Page::Playlist(id, _) | Page::Album(id, _) = &self.page {
                    let kind = if matches!(self.page, Page::Playlist(..)) {
                        "playlist"
                    } else {
                        "album"
                    };
                    json!({"context_uri":format!("spotify:{kind}:{id}"),"offset":{"uri":i.uri}})
                } else if i.album_uri.starts_with("spotify:album:") {
                    json!({"context_uri":i.album_uri,"offset":{"uri":i.uri}})
                } else {
                    json!({"uris":[i.uri]})
                };
                self.play_pending = true;
                self.notice.clear();
                let fallback = self.preferences.local_fallback;
                Task::perform(
                    playback::start(client, body, fallback),
                    Message::PlaybackStarted,
                )
            }
            Message::Toggle => {
                if self.client.is_none() || self.play_pending {
                    return Task::none();
                }
                if self.current.is_none() && !self.playing {
                    if let Some(track) = self.recent.first().cloned() {
                        return self.update(Message::Play(track));
                    }
                    return self.update(Message::Go(Page::Devices));
                }
                self.invalidate_playback();
                let command = self.transport.toggle(self.playing);
                self.set_playing(!self.playing);
                if let Some((id, playing)) = command {
                    self.send_transport(id, playing)
                } else {
                    Task::none()
                }
            }
            Message::Next | Message::Previous => {
                if self.play_pending || self.transport.pending() {
                    return Task::none();
                }
                self.invalidate_playback();
                self.command(
                    reqwest::Method::POST,
                    if matches!(msg, Message::Next) {
                        "/me/player/next"
                    } else {
                        "/me/player/previous"
                    },
                    None,
                )
            }
            Message::Seek(p) => {
                self.seek_dragging = true;
                self.invalidate_playback();
                let ms = (self.current.as_ref().map_or(0, |i| i.duration) as f32
                    * p.clamp(0.0, 1.0)) as u64;
                self.progress = ms;
                self.playback_anchor = if self.playing {
                    Some((Instant::now(), ms))
                } else {
                    None
                };
                Task::none()
            }
            Message::Volume(p) => {
                self.volume_dragging = true;
                self.invalidate_playback();
                self.volume = p;
                Task::none()
            }
            Message::CommitSeek => {
                self.seek_dragging = false;
                self.invalidate_playback();
                self.command(
                    reqwest::Method::PUT,
                    &format!("/me/player/seek?position_ms={}", self.progress),
                    None,
                )
            }
            Message::CommitVolume => {
                self.volume_dragging = false;
                self.invalidate_playback();
                self.command(
                    reqwest::Method::PUT,
                    &format!(
                        "/me/player/volume?volume_percent={}",
                        (self.volume * 100.0).round() as u32
                    ),
                    None,
                )
            }
            Message::Shuffle => self.command(
                reqwest::Method::PUT,
                &format!("/me/player/shuffle?state={}", !self.shuffle),
                None,
            ),
            Message::Repeat => {
                let state = match self.repeat.as_str() {
                    "off" => "context",
                    "context" => "track",
                    _ => "off",
                };
                self.command(
                    reqwest::Method::PUT,
                    &format!("/me/player/repeat?state={state}"),
                    None,
                )
            }
            Message::Enqueue(uri) => {
                let encoded: String =
                    url::form_urlencoded::byte_serialize(uri.as_bytes()).collect();
                self.command(
                    reqwest::Method::POST,
                    &format!("/me/player/queue?uri={encoded}"),
                    None,
                )
            }
            Message::More(key) => {
                if let Some(path) = self.next_pages.get(&key) {
                    self.request(
                        &format!("{key}_more"),
                        reqwest::Method::GET,
                        path.clone(),
                        None,
                    )
                } else {
                    Task::none()
                }
            }
            Message::PlaylistName(name) => {
                self.playlist_name = name;
                Task::none()
            }
            Message::CreatePlaylist => {
                if self.playlist_name.trim().is_empty() {
                    return Task::none();
                }
                self.request(
                    "created",
                    reqwest::Method::POST,
                    "/me/playlists".into(),
                    Some(json!({"name":self.playlist_name.trim(),"public":false})),
                )
            }
            Message::AddTrack(playlist, uri) => self.request(
                "added",
                reqwest::Method::POST,
                format!("/playlists/{playlist}/items"),
                Some(json!({"uris":[uri]})),
            ),
            Message::Like => {
                if let Some(i) = &self.current {
                    return self.command(
                        reqwest::Method::PUT,
                        &format!("/me/library?uris={}", i.uri),
                        None,
                    );
                }
                Task::none()
            }
            Message::Device(id) => self.command(
                reqwest::Method::PUT,
                "/me/player",
                Some(json!({"device_ids":[id],"play":false})),
            ),
            Message::SoloistKey(value) => {
                self.soloist_key = value;
                Task::none()
            }
            Message::SoloistDashboard => {
                if let Err(e) = webbrowser::open("https://developer.spotify.com/dashboard/soloist")
                {
                    self.notice = e.to_string();
                }
                Task::none()
            }
            Message::SoloistSave => {
                if self.soloist_busy {
                    return Task::none();
                }
                self.soloist_busy = true;
                Task::perform(
                    local_player::save_key(std::mem::take(&mut self.soloist_key)),
                    Message::SoloistDone,
                )
            }
            Message::SoloistInstall => {
                if self.soloist_busy {
                    return Task::none();
                }
                self.soloist_busy = true;
                self.notice = "Pobieranie Soloist z serwera Spotify…".into();
                Task::perform(local_player::install(), Message::SoloistDone)
            }
            Message::SoloistDone(result) => {
                self.soloist_busy = false;
                self.notice = match result { Ok(()) => "Gotowe. Uruchom Soloist i wybierz Sonvyr Desktop w Spotify Connect. Zapis klucza nie sprawdza jego ważności.".into(), Err(e) => e };
                Task::none()
            }
            Message::LocalStop => {
                local_player::stop();
                Task::none()
            }
            Message::Local => {
                if self.local_starting || self.soloist_busy {
                    return Task::none();
                }
                self.local_starting = true;
                self.notice = "Uruchamianie Soloist…".into();
                Task::perform(local_player::start(), Message::LocalReady)
            }
            Message::LocalReady(r) => {
                self.local_starting = false;
                self.notice = match r {
                    Ok(()) => "Soloist działa. Przy pierwszym uruchomieniu wybierz Sonvyr Desktop w aplikacji Spotify na tej samej sieci.".into(),
                    Err(e) => format!("Soloist — {e}"),
                };
                self.get("devices", "/me/player/devices")
            }
            Message::Tick => self.poll_playback(),
            Message::Frame => {
                let now = Instant::now();
                if let Some(start) = self.transition_started {
                    let t = (now.duration_since(start).as_secs_f32() / 0.18).clamp(0.0, 1.0);
                    self.transition = 1.0 - (1.0 - t).powi(3);
                    self.browser_revision += 1;
                    if t >= 1.0 {
                        self.transition_started = None;
                    }
                }
                if let Some((anchor, position)) =
                    self.playback_anchor.filter(|_| !self.seek_dragging)
                {
                    self.progress = position
                        .saturating_add(now.duration_since(anchor).as_millis() as u64)
                        .min(self.current.as_ref().map_or(0, |i| i.duration));
                }
                Task::none()
            }
            Message::Art(url, Some((width, height, pixels))) => {
                self.art_pending.remove(&url);
                if self.art.len() >= 256
                    && let Some(old) = self
                        .art
                        .keys()
                        .find(|key| self.current.as_ref().is_none_or(|item| item.art != **key))
                        .cloned()
                {
                    self.art.remove(&old);
                }
                self.art
                    .insert(url, image::Handle::from_rgba(width, height, pixels));
                Task::none()
            }
            Message::Art(url, None) => {
                self.art_pending.remove(&url);
                Task::none()
            }
            Message::CheckUpdate => Task::perform(updater::check(), Message::UpdateChecked),
            Message::UpdateChecked(r) => {
                match r {
                    Ok(Some(v)) => {
                        self.notice = format!("Dostępna aktualizacja {v}.");
                        self.update = Some(v);
                    }
                    Ok(None) => {
                        self.update = None;
                    }
                    Err(e) => self.notice = e,
                }
                Task::none()
            }
            Message::Install => {
                self.notice = "Downloading and verifying update…".into();
                Task::perform(updater::install(), Message::Installed)
            }
            Message::Installed(r) => match r {
                Ok(()) => {
                    local_player::stop();
                    std::process::exit(0)
                }
                Err(e) => {
                    self.notice = e;
                    Task::none()
                }
            },
        }
    }

    fn art(&self, i: &Item, size: f32) -> Element<'static, Message> {
        if let Some(h) = self.art.get(&i.art) {
            image(h.clone())
                .width(size)
                .height(size)
                .content_fit(iced::ContentFit::Cover)
                .border_radius(8)
                .into()
        } else {
            container(icons::element("music", "#a5f2c8", size * 0.38))
                .width(size)
                .height(size)
                .align_x(Horizontal::Center)
                .align_y(Vertical::Center)
                .style(|_| surface(CARD, 8.0))
                .into()
        }
    }
    fn nav(&self, icon: &str, label: &str, page: Page) -> Element<'static, Message> {
        let active = self.page == page;
        button(
            row![
                icons::element(icon, if active { "#8cf5cb" } else { "#a1abc1" }, 19.0),
                text(label.to_owned())
                    .size(15)
                    .color(if active { self.accent() } else { MUTED })
            ]
            .spacing(13)
            .align_y(Vertical::Center),
        )
        .width(FILL)
        .padding([11, 14])
        .style(move |_, s| button_style(if active { CARD } else { SIDE }, s))
        .on_press(Message::Go(page))
        .into()
    }
    fn track_row(&self, i: &Item, n: usize) -> Element<'static, Message> {
        let destination = if i.uri.starts_with("spotify:album:") {
            Some(Page::Album(i.id.clone(), i.name.clone()))
        } else if i.uri.starts_with("spotify:artist:") {
            Some(Page::Artist(i.id.clone(), i.name.clone()))
        } else if i.uri.starts_with("spotify:playlist:") {
            Some(Page::Playlist(i.id.clone(), i.name.clone()))
        } else {
            None
        };
        if let Some(page) = destination {
            return button(
                row![
                    self.art(i, 44.0),
                    column![
                        text(i.name.clone()).size(15).color(WHITE),
                        text(i.subtitle.clone()).size(12).color(MUTED)
                    ]
                    .width(FILL),
                    icons::element("arrow", "#a5f2c8", 18.0)
                ]
                .spacing(12)
                .align_y(Vertical::Center),
            )
            .padding([10, 12])
            .style(|_, s| button_style(PANEL, s))
            .width(FILL)
            .on_press(Message::Go(page))
            .into();
        }
        let active = self
            .current
            .as_ref()
            .is_some_and(|track| track.uri == i.uri);
        let line = row![
            container(if active {
                icons::element(if self.playing { "pause" } else { "play" }, "#a5f2c8", 15.0)
            } else {
                text(format!("{:02}", n + 1)).size(12).color(MUTED).into()
            })
            .width(26),
            self.art(i, 46.0),
            column![
                text(i.name.clone())
                    .size(15)
                    .color(if active { self.accent() } else { WHITE }),
                text(i.subtitle.clone()).size(12).color(MUTED)
            ]
            .spacing(3)
            .width(FILL),
            text(backend::duration(i.duration)).size(12).color(MUTED),
        ]
        .spacing(12)
        .align_y(Vertical::Center);
        let play = button(line)
            .width(FILL)
            .padding([if self.preferences.compact { 5 } else { 9 }, 10])
            .style(move |_, s| button_style(if active { CARD } else { Color::TRANSPARENT }, s))
            .on_press(if active {
                Message::Toggle
            } else {
                Message::Play(i.clone())
            });
        container(
            row![
                play,
                icon_button(
                    "queue",
                    "Do kolejki",
                    Message::Enqueue(i.uri.clone()),
                    false
                ),
                icon_button(
                    "plus",
                    "Do playlisty",
                    Message::Go(Page::AddToPlaylist(i.uri.clone())),
                    false
                )
            ]
            .spacing(6)
            .align_y(Vertical::Center),
        )
        .width(FILL)
        .into()
    }
    fn browser(&self) -> Element<'static, Message> {
        let mut sidebar = column![
            row![
                image(self.logo.clone()).width(42).height(42),
                text("Sonvyr").size(26).color(WHITE)
            ]
            .spacing(11)
            .align_y(Vertical::Center),
            Space::new().height(20),
            self.nav("home", "Start", Page::Home),
            self.nav("search", "Szukaj", Page::Search),
            self.nav("library", "Biblioteka", Page::Library),
            Space::new().height(9),
            self.nav("devices", "Urządzenia", Page::Devices),
            self.nav("queue", "Kolejka", Page::Queue),
            Space::new().height(9),
            self.nav("settings", "Ustawienia", Page::Settings),
            Space::new().height(12),
            text("Twoje playlisty").size(12).color(MUTED),
        ]
        .spacing(5);
        let mut playlists = column![].spacing(3);
        for p in &self.playlists {
            let page = Page::Playlist(p.id.clone(), p.name.clone());
            playlists = playlists.push(
                button(text(p.name.clone()).size(13).color(MUTED))
                    .width(FILL)
                    .padding([7, 10])
                    .style(|_, s| button_style(SIDE, s))
                    .on_press(Message::Go(page)),
            );
        }
        sidebar = sidebar.push(scrollable(playlists).height(FILL));
        let side = container(sidebar)
            .padding(18)
            .width(216)
            .height(FILL)
            .style(|_| surface(SIDE, 0.0));
        let mut content = column![].spacing(10);
        if self.update.is_some() {
            content = content.push(
                row![
                    text("Dostępna jest aktualizacja Sonvyr.")
                        .color(ACCENT)
                        .width(FILL),
                    action_button("Zainstaluj", Message::Install)
                ]
                .align_y(Vertical::Center),
            );
        }
        if !self.notice.is_empty() {
            content = content.push(
                container(
                    row![
                        icons::element("music", "#8cf5cb", 19.0),
                        text(self.notice.clone()).size(14).color(WHITE).width(FILL),
                        icon_button("close", "Zamknij komunikat", Message::DismissNotice, false)
                    ]
                    .spacing(12)
                    .align_y(Vertical::Center),
                )
                .padding(14)
                .width(FILL)
                .style(|_| surface(PANEL, 8.0)),
            );
        }
        match &self.page {
            Page::Home => {
                let greeting = if self.user.is_empty() {
                    "Twoja przestrzeń muzyczna".into()
                } else {
                    format!("Witaj, {}", self.user)
                };
                let mut welcome = column![
                    text(greeting).size(34).font(heading_font()).color(WHITE),
                    text("Wybierz muzykę. Reszta może poczekać.")
                        .size(15)
                        .color(MUTED)
                ]
                .spacing(12)
                .width(FILL);
                if let Some(track) = self.recent.first() {
                    welcome = welcome.push(setup_button(
                        "Włącz ostatni utwór",
                        Message::Play(track.clone()),
                        !self.play_pending,
                    ));
                }
                let hero = row![
                    welcome,
                    self.art(self.recent.first().unwrap_or(&Item::default()), 128.0)
                ]
                .spacing(24)
                .align_y(Vertical::Center);
                content = content.push(
                    container(hero)
                        .padding(28)
                        .width(FILL)
                        .style(|_| hero_surface()),
                );
                if self.client.is_none() {
                    content = content
                        .push(
                            text("Połącz konto Spotify, aby otworzyć bibliotekę.")
                                .size(17)
                                .color(WHITE),
                        )
                        .push(action_button(
                            if self.busy {
                                "Logowanie…"
                            } else {
                                "Zaloguj się przez Spotify"
                            },
                            Message::Login,
                        ));
                } else {
                    content = content.push(section_title("Ostatnio słuchane"));
                    for (n, i) in self.recent.iter().take(6).enumerate() {
                        content = content.push(self.track_row(i, n));
                    }
                    content = content.push(section_title("Twoje playlisty"));
                    content = content.push(self.playlist_grid());
                }
            }
            Page::Search => {
                content = content.push(
                    text("Szukaj muzyki")
                        .size(34)
                        .font(heading_font())
                        .color(WHITE),
                );
                let mut filters = row![].spacing(8);
                for (kind, label) in [
                    ("track", "Utwory"),
                    ("album", "Albumy"),
                    ("artist", "Artyści"),
                    ("playlist", "Playlisty"),
                ] {
                    filters = filters.push(choice_button(
                        label,
                        Message::SearchKind(kind.into()),
                        self.search_kind == kind,
                    ));
                }
                content = content.push(filters);
                if self.results.is_empty() {
                    content = content.push(empty_state(
                        "search",
                        "Znajdź coś dla siebie",
                        "Wpisz tytuł, wykonawcę lub album w wyszukiwarce u góry i naciśnij Enter.",
                    ));
                }
                for (n, i) in self.results.iter().enumerate() {
                    content = content.push(self.track_row(i, n));
                }
            }
            Page::Library => {
                content = content
                    .push(text("Twoja biblioteka").size(34).color(WHITE))
                    .push(
                        row![
                            text_input("Nazwa nowej playlisty", &self.playlist_name)
                                .on_input(Message::PlaylistName)
                                .style(input_style)
                                .on_submit(Message::CreatePlaylist)
                                .padding(10),
                            action_button("Utwórz playlistę", Message::CreatePlaylist)
                        ]
                        .spacing(8),
                    )
                    .push(self.playlist_grid())
                    .push(section_title("Polubione utwory"));
                for (n, i) in self.saved.iter().enumerate() {
                    content = content.push(self.track_row(i, n));
                }
                if self.next_pages.contains_key("saved") {
                    content = content.push(action_button(
                        "Więcej utworów",
                        Message::More("saved".into()),
                    ));
                }
                if self.next_pages.contains_key("playlists") {
                    content = content.push(action_button(
                        "Więcej playlist",
                        Message::More("playlists".into()),
                    ));
                }
            }
            Page::AddToPlaylist(uri) => {
                content = content.push(text("Dodaj do playlisty").size(34).color(WHITE));
                for p in &self.playlists {
                    content = content.push(action_button(
                        &p.name,
                        Message::AddTrack(p.id.clone(), uri.clone()),
                    ));
                }
            }
            Page::Playlist(_, name) => {
                content = content
                    .push(text("PLAYLISTA").size(11).color(ACCENT))
                    .push(text(name.clone()).size(32).color(WHITE));
                for (n, i) in self.playlist_tracks.iter().enumerate() {
                    content = content.push(self.track_row(i, n));
                }
                if self.next_pages.contains_key("playlist") {
                    content = content.push(action_button(
                        "Więcej utworów",
                        Message::More("playlist".into()),
                    ));
                }
            }
            Page::Album(_, name) | Page::Artist(_, name) => {
                let (label, key) = if matches!(self.page, Page::Album(..)) {
                    ("ALBUM", "album")
                } else {
                    ("ARTYSTA", "artist")
                };
                content = content
                    .push(text(label).size(11).color(ACCENT))
                    .push(text(name.clone()).size(32).color(WHITE));
                for (n, i) in self.playlist_tracks.iter().enumerate() {
                    content = content.push(self.track_row(i, n));
                }
                if self.next_pages.contains_key(key) {
                    content = content.push(action_button("Więcej", Message::More(key.into())));
                }
            }
            Page::Devices => {
                content = content
                    .push(text("Spotify Connect").size(34).color(WHITE))
                    .push(
                        text(
                            "Wybierz urządzenie odtwarzające. Odtwarzanie wymaga Spotify Premium.",
                        )
                        .size(15)
                        .color(MUTED),
                    )
                    .push(action_button(
                        if self.local_starting || self.soloist_busy {
                            "Uruchamianie…"
                        } else {
                            "Uruchom Sonvyr Desktop"
                        },
                        Message::Local,
                    ));
                if self.devices.is_empty() {
                    content = content.push(empty_state(
                        "devices",
                        "Brak dostępnych urządzeń",
                        "Uruchom Soloist lub Spotify, a następnie odśwież listę.",
                    ));
                }
                content = content.push(action_button(
                    "Odśwież urządzenia",
                    Message::Go(Page::Devices),
                ));
                for d in &self.devices {
                    if !d.id.is_empty() {
                        content = content.push(
                            row![
                                text(format!("{}  ·  {}", d.name, d.subtitle))
                                    .color(WHITE)
                                    .width(FILL),
                                action_button("Przełącz", Message::Device(d.id.clone()))
                            ]
                            .spacing(12)
                            .align_y(Vertical::Center),
                        );
                    }
                }
            }
            Page::Queue => {
                content = content
                    .push(text("Kolejka odtwarzania").size(34).color(WHITE))
                    .push(text("Następne utwory na aktywnym urządzeniu Connect.").color(MUTED));
                if self.queue.is_empty() {
                    content = content.push(empty_state(
                        "queue",
                        "Kolejka jest pusta",
                        "Dodaj utwór przyciskiem kolejki obok jego tytułu.",
                    ));
                }
                for (n, i) in self.queue.iter().enumerate() {
                    content = content.push(self.track_row(i, n));
                }
            }
            Page::Settings => {
                content = content
                    .push(text("Ustawienia").size(34).color(WHITE))
                    .push(
                        text("Dostosuj Sonvyr do swojego sposobu słuchania.")
                            .size(15)
                            .color(MUTED),
                    )
                    .push(
                        row![
                            self.settings_tab_button("Konto", SettingsTab::Account),
                            self.settings_tab_button("Odtwarzanie", SettingsTab::Playback),
                            self.settings_tab_button("Wygląd", SettingsTab::Appearance),
                            self.settings_tab_button("Aktualizacje", SettingsTab::Updates),
                            self.settings_tab_button("O aplikacji", SettingsTab::About)
                        ]
                        .spacing(8),
                    );
                let panel: Element<'_, Message> = match self.settings_tab {
                    SettingsTab::Account => settings_card("Konto Spotify", column![
                        text(if self.client.is_some() { format!("Połączono · {}", if self.user.is_empty() {"Spotify"} else {&self.user}) } else {"Konto nie jest połączone".into()}).color(ACCENT),
                        text("Autoryzacja odbywa się bezpiecznie w przeglądarce Spotify.").color(MUTED),
                        action_button(if self.client.is_some() {"Wyloguj się"} else if self.busy {"Logowanie…"} else {"Zaloguj się przez Spotify"},
                            if self.client.is_some() {Message::Logout} else {Message::Login})
                    ].spacing(12).into()),
                    SettingsTab::Playback => settings_card("Odtwarzanie", column![
                        toggler(self.preferences.local_fallback).label("Automatycznie uruchamiaj lokalny odtwarzacz, gdy brak urządzenia")
                            .on_toggle(Message::LocalFallback),
                        row![icons::element("devices", "#a5f2c8", 22.0), text(local_player::status()).color(ACCENT)].spacing(12).align_y(Vertical::Center),
                        text("Soloist jest pobierany bezpośrednio od Spotify. Wygeneruj własny klucz na koncie Premium.").color(MUTED),
                        setup_button(if self.soloist_busy { "Pobieranie lub zapisywanie…" } else { "Zainstaluj / zaktualizuj Soloist" }, Message::SoloistInstall, !self.soloist_busy && !self.local_starting),
                        action_button("Uzyskaj klucz Soloist", Message::SoloistDashboard),
                        text_input("Wklej prywatny klucz API Soloist", &self.soloist_key).secure(true).on_input(Message::SoloistKey).style(input_style).padding(12),
                        setup_button("Zapisz klucz", Message::SoloistSave, !self.soloist_busy && !self.soloist_key.trim().is_empty() && !self.local_starting),
                        text("Po zapisaniu klucza uruchom Soloist i wybierz Sonvyr Desktop w Spotify Connect. Kolejne uruchomienia zachowują parowanie.").color(MUTED),
                        row![setup_button("Uruchom Soloist", Message::Local, !self.soloist_busy && !self.local_starting), setup_button("Zatrzymaj Soloist", Message::LocalStop, !self.soloist_busy)].spacing(8),
                        toggler(self.preferences.normalization).label("Normalizacja głośności").on_toggle(Message::Normalization),
                        text("Zmiana normalizacji wymaga zatrzymania i uruchomienia Soloist.").size(13).color(MUTED),
                        action_button("Urządzenia Spotify Connect", Message::Go(Page::Devices))
                    ].spacing(12).into()),
                    SettingsTab::Appearance => settings_card("Wygląd interfejsu", column![
                        toggler(self.preferences.compact).label("Zwarta lista utworów").on_toggle(Message::Compact),
                        toggler(self.preferences.animations).label("Animacje i płynne przejścia").on_toggle(Message::Animations),
                        text("Kolor akcentu").color(WHITE),
                        row![action_button("Miętowy", Message::Accent("mint".into())),
                            action_button("Fioletowy", Message::Accent("violet".into())),
                            action_button("Niebieski", Message::Accent("blue".into()))].spacing(8),
                        text(format!("Wybrany akcent: {}", match self.preferences.accent.as_str() {"violet" => "fioletowy", "blue" => "niebieski", _ => "miętowy"})).color(MUTED),
                        action_button("Przywróć ustawienia domyślne", Message::ResetSettings)
                    ].spacing(12).into()),
                    SettingsTab::Updates => settings_card("Aktualizacje", column![
                        text(format!("Zainstalowana wersja {}", env!("CARGO_PKG_VERSION"))).color(MUTED),
                        toggler(self.preferences.check_updates).label("Sprawdzaj aktualizacje przy uruchomieniu").on_toggle(Message::CheckUpdates),
                        action_button("Sprawdź aktualizacje", Message::CheckUpdate),
                        if self.update.is_some() { action_button("Zainstaluj aktualizację", Message::Install) } else { text("Aktualizacje pochodzą z wydań GitHub.").size(13).color(MUTED).into() }
                    ].spacing(12).into()),
                    SettingsTab::About => settings_card("Sonvyr", column![
                        text("Niezależny, otwartoźródłowy klient muzyczny na Windows.").color(MUTED),
                        text(format!("Wersja {} · Rust / Iced / Soloist / rspotify", env!("CARGO_PKG_VERSION"))).color(WHITE),
                        text("Sonvyr nie jest powiązany ze Spotify.").color(MUTED)
                    ].spacing(12).into()),
                };
                content = content.push(panel);
            }
        }
        let header = container(
            row![
                row![
                    icons::element("search", "#a1abc1", 19.0),
                    text_input("Szukaj w Spotify…", &self.query)
                        .on_input(Message::Query)
                        .style(input_style)
                        .on_submit(Message::Search)
                        .padding(10)
                ]
                .spacing(8)
                .align_y(Vertical::Center)
                .width(Length::FillPortion(3)),
                setup_button(
                    "Szukaj",
                    Message::Search,
                    self.client.is_some() && !self.query.trim().is_empty()
                ),
                Space::new().width(FILL),
                button(
                    row![
                        icons::element("settings", "#a1abc1", 18.0),
                        text(
                            if self.user.is_empty() {
                                "Konto"
                            } else {
                                &self.user
                            }
                            .to_owned()
                        )
                        .size(14)
                        .color(WHITE)
                    ]
                    .spacing(8)
                    .align_y(Vertical::Center)
                )
                .padding([9, 12])
                .style(|_, s| button_style(CARD, s))
                .on_press(Message::Go(Page::Settings))
            ]
            .spacing(12)
            .align_y(Vertical::Center),
        )
        .padding([10, 24])
        .width(FILL)
        .style(|_| surface(SIDE, 0.0));
        let body = container(
            scrollable(container(content).padding(iced::Padding {
                top: 24.0 + 6.0 * (1.0 - self.transition),
                right: 28.0,
                bottom: 24.0,
                left: 28.0,
            }))
            .height(FILL),
        )
        .width(FILL)
        .height(FILL)
        .style(|_| surface(BG, 0.0));
        let main = column![header, body].width(FILL).height(FILL);
        row![side, main].height(FILL).into()
    }
    fn view(&self) -> Element<'_, Message> {
        let browser = lazy(self.browser_revision, |_| self.browser());
        let current = self.current.clone().unwrap_or_default();
        let info = row![
            self.art(&current, 64.0),
            column![
                text(if current.name.is_empty() {
                    "Nic nie gra".into()
                } else {
                    current.name.clone()
                })
                .size(15)
                .color(WHITE),
                text(current.subtitle.clone()).size(12).color(MUTED)
            ]
            .spacing(3),
        ]
        .spacing(10)
        .align_y(Vertical::Center)
        .width(Length::FillPortion(2));
        let controls = row![
            icon_button("shuffle", "Losowo", Message::Shuffle, self.shuffle),
            icon_button("previous", "Poprzedni", Message::Previous, false),
            icon_button(
                if self.playing { "pause" } else { "play" },
                if self.playing {
                    "Wstrzymaj"
                } else {
                    "Odtwórz"
                },
                Message::Toggle,
                true
            ),
            icon_button("next", "Następny", Message::Next, false),
            icon_button(
                "repeat",
                if self.repeat == "track" {
                    "Powtarzaj utwór"
                } else {
                    "Powtarzaj"
                },
                Message::Repeat,
                self.repeat != "off"
            ),
            icon_button("heart", "Polub utwór", Message::Like, false)
        ]
        .spacing(6)
        .align_y(Vertical::Center);
        let fraction = if current.duration == 0 {
            0.0
        } else {
            (self.progress as f32 / current.duration as f32).clamp(0.0, 1.0)
        };
        let timeline = column![
            controls,
            row![
                text(backend::duration(self.progress)).size(11).color(MUTED),
                slider(0.0..=1.0, fraction, Message::Seek)
                    .step(0.001_f32)
                    .on_release(Message::CommitSeek)
                    .style(slider_style),
                text(backend::duration(current.duration))
                    .size(11)
                    .color(MUTED)
            ]
            .spacing(8)
            .align_y(Vertical::Center)
        ]
        .spacing(5)
        .align_x(Horizontal::Center)
        .width(Length::FillPortion(3));
        let volume = column![
            row![
                icons::element("volume", "#a4b3b3", 16.0),
                text(format!("{}%", (self.volume * 100.0).round() as u32))
                    .size(11)
                    .color(MUTED)
            ]
            .spacing(8),
            slider(0.0..=1.0, self.volume, Message::Volume)
                .step(0.01_f32)
                .on_release(Message::CommitVolume)
                .style(slider_style)
        ]
        .spacing(4)
        .width(Length::FillPortion(1));
        let output = column![
            button(
                row![
                    icons::element("devices", "#a5f2c8", 15.0),
                    text(
                        if self.sync_error {
                            "Brak połączenia"
                        } else if self.play_pending || self.transport.pending() {
                            "Łączenie…"
                        } else if self.device_name.is_empty() {
                            "Wybierz urządzenie"
                        } else {
                            &self.device_name
                        }
                        .to_owned()
                    )
                    .size(11)
                    .color(MUTED)
                ]
                .spacing(7)
                .align_y(Vertical::Center)
            )
            .padding([3, 0])
            .style(|_, s| button_style(Color::TRANSPARENT, s))
            .on_press(Message::Go(Page::Devices)),
            volume,
        ]
        .spacing(8)
        .width(Length::FillPortion(1));
        let bottom = container(
            row![info, timeline, output]
                .spacing(20)
                .align_y(Vertical::Center),
        )
        .padding([16, 24])
        .width(FILL)
        .style(|_| surface(SIDE, 0.0));
        column![browser, bottom].height(FILL).into()
    }
    fn settings_tab_button(&self, label: &str, tab: SettingsTab) -> Element<'static, Message> {
        let active = self.settings_tab == tab;
        button(
            text(label.to_owned())
                .size(14)
                .color(if active { self.accent() } else { MUTED }),
        )
        .padding([10, 14])
        .style(move |_, s| button_style(if active { CARD } else { Color::TRANSPARENT }, s))
        .on_press(Message::SettingsTab(tab))
        .into()
    }
    fn playlist_grid(&self) -> Element<'static, Message> {
        let mut grid = column![].spacing(10);
        for chunk in self.playlists.chunks(3) {
            let mut line = row![].spacing(10);
            for p in chunk {
                let card = column![
                    self.art(p, 140.0),
                    text(p.name.clone()).size(15).color(WHITE)
                ]
                .spacing(8);
                line = line.push(
                    button(card)
                        .width(Length::FillPortion(1))
                        .padding(12)
                        .style(|_, s| button_style(CARD, s))
                        .on_press(Message::Go(Page::Playlist(p.id.clone(), p.name.clone()))),
                );
            }
            for _ in chunk.len()..3 {
                line = line.push(Space::new().width(Length::FillPortion(1)));
            }
            grid = grid.push(line);
        }
        grid.into()
    }
}

fn empty_state<'a>(icon: &str, title: &str, detail: &str) -> Element<'a, Message> {
    container(
        column![
            icons::element(icon, "#a5f2c8", 32.0),
            text(title.to_owned()).size(22).color(WHITE),
            text(detail.to_owned()).size(14).color(MUTED)
        ]
        .spacing(14)
        .align_x(Horizontal::Center),
    )
    .padding(40)
    .width(FILL)
    .align_x(Horizontal::Center)
    .into()
}
fn input_style(theme: &Theme, status: text_input::Status) -> text_input::Style {
    let mut style = text_input::default(theme, status);
    style.border.radius = 10.0.into();
    style.background = Background::Color(PANEL);
    style.value = WHITE;
    style.placeholder = MUTED;
    style
}
fn heading_font() -> iced::Font {
    iced::Font {
        weight: iced::font::Weight::Semibold,
        ..iced::Font::with_name("Inter Variable")
    }
}
fn section_title(label: &str) -> Element<'static, Message> {
    container(
        text(label.to_owned())
            .size(22)
            .font(heading_font())
            .color(WHITE),
    )
    .padding(iced::Padding {
        top: 18.0,
        bottom: 6.0,
        ..Default::default()
    })
    .into()
}
fn choice_button(label: &str, message: Message, selected: bool) -> Element<'static, Message> {
    button(
        text(label.to_owned())
            .size(14)
            .color(if selected { BG } else { WHITE }),
    )
    .padding([9, 18])
    .style(move |_, status| {
        let mut style = button_style(if selected { ACCENT } else { PANEL }, status);
        style.border.radius = 24.0.into();
        style
    })
    .on_press(message)
    .into()
}
fn slider_style(theme: &Theme, status: slider::Status) -> slider::Style {
    let accent = theme.palette().primary;
    let mut style = slider::default(theme, status).with_circular_handle(
        if matches!(status, slider::Status::Active) {
            4.0
        } else {
            6.0
        },
    );
    style.rail.backgrounds = (accent.into(), CARD.into());
    style.rail.width = 3.0;
    style.handle.background = accent.into();
    style
}
fn surface(color: Color, radius: f32) -> container::Style {
    container::Style {
        background: Some(Background::Color(color)),
        border: Border::default().rounded(radius),
        ..Default::default()
    }
}
fn hero_surface() -> container::Style {
    let gradient = iced::gradient::Linear::new(0.35)
        .add_stop(0.0, Color::from_rgb(0.09, 0.20, 0.17))
        .add_stop(1.0, Color::from_rgb(0.075, 0.11, 0.12));
    container::Style {
        background: Some(Background::Gradient(gradient.into())),
        border: Border::default().rounded(20),
        ..Default::default()
    }
}
fn settings_card<'a>(title: &str, content: Element<'a, Message>) -> Element<'a, Message> {
    container(column![text(title.to_owned()).size(23).color(WHITE), content].spacing(18))
        .width(FILL)
        .padding(24)
        .style(|_| surface(PANEL, 16.0))
        .into()
}
fn icon_button(
    icon: &str,
    label: &str,
    msg: Message,
    highlighted: bool,
) -> Element<'static, Message> {
    let transport = matches!(icon, "play" | "pause");
    let b = button(icons::element(
        icon,
        if highlighted && transport {
            "#10251f"
        } else if highlighted {
            "#a5f2c8"
        } else {
            "#dce4f2"
        },
        if transport { 22.0 } else { 18.0 },
    ))
    .padding(if transport { 13 } else { 10 })
    .style(move |_, s| {
        let mut style = button_style(
            if highlighted && transport {
                ACCENT
            } else if highlighted {
                PANEL
            } else {
                Color::TRANSPARENT
            },
            s,
        );
        if transport {
            style.border.radius = 32.0.into();
        }
        style
    })
    .on_press(msg);
    tooltip(
        b,
        container(text(label.to_owned()).size(12).color(WHITE))
            .padding(8)
            .style(|_| surface(CARD, 8.0)),
        tooltip::Position::Top,
    )
    .gap(5)
    .into()
}
fn button_style(color: Color, status: button::Status) -> button::Style {
    let c = if matches!(status, button::Status::Pressed) {
        Color::from_rgba(
            (color.r + 0.035).min(1.0),
            (color.g + 0.035).min(1.0),
            (color.b + 0.035).min(1.0),
            1.0,
        )
    } else if matches!(status, button::Status::Hovered) {
        Color::from_rgb(
            (color.r + 0.07).min(1.0),
            (color.g + 0.07).min(1.0),
            (color.b + 0.07).min(1.0),
        )
    } else {
        color
    };
    button::Style {
        background: Some(Background::Color(c)),
        text_color: WHITE,
        border: Border {
            color: if matches!(status, button::Status::Hovered) {
                Color::from_rgba(0.65, 0.95, 0.78, 0.30)
            } else {
                Color::TRANSPARENT
            },
            width: 1.0,
            radius: 11.0.into(),
        },
        ..Default::default()
    }
}
fn action_button(label: &str, msg: Message) -> Element<'static, Message> {
    setup_button(label, msg, true)
}
fn setup_button(label: &str, msg: Message, enabled: bool) -> Element<'static, Message> {
    let (icon, primary) = match &msg {
        Message::Login => ("user", true),
        Message::SoloistInstall | Message::Install => ("download", true),
        Message::SoloistSave | Message::SoloistDashboard => ("key", false),
        Message::Local => ("play", true),
        Message::LocalStop => ("pause", false),
        Message::Search => ("search", true),
        Message::Play(_) => ("play", true),
        Message::CreatePlaylist => ("plus", true),
        Message::Go(Page::Devices) => ("devices", false),
        _ => ("arrow", false),
    };
    let foreground = if !enabled {
        MUTED
    } else if primary {
        BG
    } else {
        WHITE
    };
    button(
        row![
            icons::element(
                icon,
                if !enabled {
                    "#a4b3b3"
                } else if primary {
                    "#101b1a"
                } else {
                    "#dce4e4"
                },
                17.0
            ),
            text(label.to_owned()).size(14).color(foreground)
        ]
        .spacing(9)
        .align_y(Vertical::Center),
    )
    .padding([11, 16])
    .style(move |_, status| {
        let mut style = button_style(if primary { ACCENT } else { CARD }, status);
        if matches!(status, button::Status::Disabled) {
            style.background = Some(Background::Color(PANEL));
            style.text_color = MUTED;
        }
        style
    })
    .on_press_maybe(enabled.then_some(msg))
    .into()
}

impl Drop for App {
    fn drop(&mut self) {
        local_player::stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn connected() -> App {
        let mut app = App::default();
        app.client = Some(AuthCodePkceSpotify::default());
        app.preferences = backend::Settings::default();
        app.current = Some(Item {
            uri: "spotify:track:one".into(),
            duration: 180_000,
            ..Default::default()
        });
        app.playing = true;
        app.progress = 10_000;
        app.playback_anchor = Some((Instant::now(), 10_000));
        app
    }

    fn snapshot(playing: bool) -> Value {
        json!({"is_playing":playing,"progress_ms":12_000,
            "item":{"uri":"spotify:track:one","duration_ms":180_000,"name":"One"},
            "repeat_state":"off","device":{"name":"Sonvyr Desktop","volume_percent":50}})
    }

    #[test]
    fn pause_and_resume_change_ui_before_network_completion() {
        let mut app = connected();
        let _ = app.update(Message::Toggle);
        assert!(!app.playing);
        assert!(app.playback_anchor.is_none());
        let _ = app.update(Message::Toggle);
        assert!(app.playing);
        assert!(app.playback_anchor.is_some());
        let _ = app.update(Message::TransportDone(1, Ok(())));
        assert!(app.playing);
        assert!(app.transport.pending());
        let _ = app.update(Message::TransportDone(2, Ok(())));
        assert!(!app.transport.pending());
    }

    #[test]
    fn poll_started_before_pause_cannot_restore_playing_state() {
        let mut app = connected();
        let revision = app.playback_revision;
        let _ = app.update(Message::Toggle);
        let _ = app.update(Message::PlaybackPolled(revision, Ok(snapshot(true))));
        assert!(!app.playing);
        assert_eq!(app.progress, 10_000);
    }

    #[test]
    fn failed_pause_restores_ui_and_exposes_error() {
        let mut app = connected();
        let _ = app.update(Message::Toggle);
        let _ = app.update(Message::TransportDone(1, Err("Offline".into())));
        assert!(app.playing);
        assert_eq!(app.notice, "Offline");
        assert!(!app.transport.pending());
    }

    #[test]
    fn failed_rapid_toggles_restore_last_confirmed_state() {
        let mut app = connected();
        let _ = app.update(Message::Toggle);
        let _ = app.update(Message::Toggle);
        let _ = app.update(Message::TransportDone(1, Err("Offline".into())));
        let _ = app.update(Message::TransportDone(2, Err("Offline".into())));
        assert!(app.playing);
        assert!(!app.transport.pending());
    }

    #[test]
    fn external_pause_stops_progress_and_empty_playback_clears_track() {
        let mut app = connected();
        let _ = app.update(Message::PlaybackPolled(0, Ok(snapshot(false))));
        assert!(!app.playing);
        assert!(app.playback_anchor.is_none());
        let _ = app.update(Message::PlaybackPolled(0, Ok(Value::Null)));
        assert!(app.current.is_none());
        assert_eq!(app.repeat, "off");
    }

    #[test]
    fn dragging_seek_is_not_overwritten_by_frames_or_polling() {
        let mut app = connected();
        let _ = app.update(Message::Seek(0.5));
        let position = app.progress;
        let _ = app.update(Message::Frame);
        let _ = app.update(Message::PlaybackPolled(
            app.playback_revision,
            Ok(snapshot(true)),
        ));
        assert_eq!(app.progress, position);
        let _ = app.update(Message::CommitSeek);
        assert!(!app.seek_dragging);
    }

    #[test]
    fn progress_and_identical_polls_do_not_rebuild_library() {
        let mut app = connected();
        let before = app.browser_revision;
        for _ in 0..120 {
            let _ = app.update(Message::Frame);
        }
        let _ = app.update(Message::PlaybackPolled(0, Ok(snapshot(true))));
        assert_eq!(app.browser_revision, before);
        let _ = app.update(Message::PlaybackPolled(0, Ok(snapshot(false))));
        assert!(app.browser_revision > before);
    }

    #[test]
    fn stale_transport_completion_after_reset_cannot_change_ui() {
        let mut app = connected();
        let _ = app.update(Message::Toggle);
        app.transport.reset();
        let _ = app.update(Message::TransportDone(1, Err("Old session".into())));
        assert!(!app.playing);
        assert!(app.notice.is_empty());
    }
}
