#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

mod backend;
mod local_player;
mod session_store;
mod updater;

use iced::{
    Background, Border, Color, Element, Length, Task, Theme,
    alignment::{Horizontal, Vertical},
    widget::{Space, button, column, container, image, row, scrollable, slider, text, text_input},
};
use rspotify::AuthCodePkceSpotify;
use serde_json::{Value, json};
use std::{collections::HashMap, time::Duration};

const BG: Color = Color::from_rgb(0.055, 0.065, 0.10);
const SIDE: Color = Color::from_rgb(0.075, 0.085, 0.13);
const PANEL: Color = Color::from_rgb(0.105, 0.12, 0.18);
const CARD: Color = Color::from_rgb(0.14, 0.16, 0.23);
const ACCENT: Color = Color::from_rgb(0.57, 0.96, 0.81);
const MUTED: Color = Color::from_rgb(0.63, 0.67, 0.75);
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

#[derive(Debug, Clone, Default)]
struct Item {
    name: String,
    subtitle: String,
    uri: String,
    id: String,
    art: String,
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
        .and_then(|a| a.first())
        .and_then(|x| x["url"].as_str())
        .unwrap_or("")
        .to_string();
    Item {
        name: string(v, "name"),
        subtitle: artists,
        uri: string(v, "uri"),
        id: string(v, "id"),
        art,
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
    client_id: String,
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
    update: Option<String>,
    volume: f32,
    shuffle: bool,
    repeat: String,
    queue: Vec<Item>,
    search_kind: String,
    playlist_name: String,
}

#[derive(Clone)]
enum Message {
    Go(Page),
    Query(String),
    ClientId(String),
    Save,
    Login,
    Logged(Result<AuthCodePkceSpotify, String>),
    Restored(Option<AuthCodePkceSpotify>),
    Logout,
    Search,
    SearchKind(String),
    Response(String, Result<Value, String>),
    Action(String, reqwest::Method, String, Option<Value>),
    Play(Item),
    Toggle,
    Next,
    Previous,
    Seek(f32),
    Volume(f32),
    Like,
    Device(String),
    Local,
    LocalReady(Result<(), String>),
    Tick,
    Art(String, Option<Vec<u8>>),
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
            client_id: backend::settings().client_id,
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
            update: None,
            volume: 0.5,
            shuffle: false,
            repeat: "off".into(),
            queue: vec![],
            search_kind: "track".into(),
            playlist_name: String::new(),
        }
    }
}

fn main() -> iced::Result {
    iced::application(
        || {
            let app = App::default();
            let restore = Task::perform(backend::restore(app.client_id.clone()), Message::Restored);
            (
                app,
                Task::batch([
                    restore,
                    Task::perform(updater::check(), Message::UpdateChecked),
                ]),
            )
        },
        App::update,
        App::view,
    )
    .title("Sonvyr")
    .theme(|_: &App| Theme::Dark)
    .subscription(|_: &App| iced::time::every(Duration::from_secs(3)).map(|_| Message::Tick))
    .window_size((1200.0, 780.0))
    .run()
}

impl App {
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
    fn refresh(&self) -> Task<Message> {
        Task::batch([
            self.get("profile", "/me"),
            self.get("saved", "/me/tracks?limit=50"),
            self.get("playlists", "/me/playlists?limit=50"),
            self.get("recent", "/me/player/recently-played?limit=30"),
            self.get("playback", "/me/player"),
            self.get("devices", "/me/player/devices"),
        ])
    }
    fn fetch_art(&self, list: &[Item]) -> Task<Message> {
        Task::batch(
            list.iter()
                .filter(|i| i.art.starts_with("https://") && !self.art.contains_key(&i.art))
                .map(|i| {
                    let url = i.art.clone();
                    Task::perform(
                        async move {
                            let result = async {
                                let r = reqwest::Client::builder()
                                    .timeout(Duration::from_secs(12))
                                    .build()
                                    .ok()?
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
                                Some(b.to_vec())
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
        match msg {
            Message::Go(page) => {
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
            Message::ClientId(id) => {
                self.client_id = id;
                Task::none()
            }
            Message::Save => {
                self.notice = match backend::save_settings(self.client_id.trim()) {
                    Ok(()) => "Settings saved.".into(),
                    Err(e) => e,
                };
                Task::none()
            }
            Message::Login => {
                if self.busy {
                    return Task::none();
                }
                self.busy = true;
                self.notice = "Complete authorization in your browser.".into();
                let id = self.client_id.clone();
                Task::perform(backend::login(id), Message::Logged)
            }
            Message::Logged(r) => {
                self.busy = false;
                match r {
                    Ok(c) => {
                        self.client = Some(c);
                        self.notice.clear();
                        self.page = Page::Home;
                        let _ = backend::save_settings(self.client_id.trim());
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
                self.notice = "Signed out.".into();
                Task::none()
            }
            Message::Search => {
                let q = self.query.trim();
                if q.is_empty() {
                    return Task::none();
                }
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
            Message::Action(key, method, path, body) => self.request(&key, method, path, body),
            Message::Response(key, result) => {
                let v = match result {
                    Ok(v) => v,
                    Err(e) => {
                        if key != "playback" {
                            self.notice = e;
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
                    if let Ok(url) = url::Url::parse(next) {
                        if url.scheme() == "https" && url.host_str() == Some("api.spotify.com") {
                            if let Some(path) =
                                url.as_str().strip_prefix("https://api.spotify.com/v1")
                            {
                                self.next_pages.insert(base_key.into(), path.into());
                            }
                        }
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
                            "Playlist created."
                        } else {
                            "Track added to playlist."
                        }
                        .into();
                        self.page = Page::Library;
                        if key == "created" {
                            self.playlist_name.clear();
                            return self.get("playlists", "/me/playlists?limit=50");
                        }
                    }
                    "playback" => {
                        self.playing = v["is_playing"].as_bool().unwrap_or(false);
                        self.progress = v["progress_ms"].as_u64().unwrap_or(0);
                        self.shuffle = v["shuffle_state"].as_bool().unwrap_or(false);
                        self.repeat = string(&v, "repeat_state");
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
                    }
                    "command" => return self.get("playback", "/me/player"),
                    _ => {}
                }
                self.fetch_art(&art_list)
            }
            Message::Play(i) => {
                if i.uri.starts_with("spotify:playlist:") || i.uri.starts_with("spotify:album:") {
                    return self.command(
                        reqwest::Method::PUT,
                        "/me/player/play",
                        Some(json!({"context_uri":i.uri})),
                    );
                }
                self.command(
                    reqwest::Method::PUT,
                    "/me/player/play",
                    Some(json!({"uris":[i.uri]})),
                )
            }
            Message::Toggle => self.command(
                reqwest::Method::PUT,
                if self.playing {
                    "/me/player/pause"
                } else {
                    "/me/player/play"
                },
                None,
            ),
            Message::Next => self.command(reqwest::Method::POST, "/me/player/next", None),
            Message::Previous => self.command(reqwest::Method::POST, "/me/player/previous", None),
            Message::Seek(p) => {
                let ms = (self.current.as_ref().map_or(0, |i| i.duration) as f32
                    * p.clamp(0.0, 1.0)) as u64;
                self.progress = ms;
                self.command(
                    reqwest::Method::PUT,
                    &format!("/me/player/seek?position_ms={ms}"),
                    None,
                )
            }
            Message::Volume(p) => {
                self.volume = p;
                self.command(
                    reqwest::Method::PUT,
                    &format!("/me/player/volume?volume_percent={}", (p * 100.0) as u32),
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
            Message::Local => {
                if self.local_starting {
                    return Task::none();
                }
                self.local_starting = true;
                self.notice = "Starting local player. A browser authorization may open.".into();
                Task::perform(local_player::start(), Message::LocalReady)
            }
            Message::LocalReady(r) => {
                self.local_starting = false;
                self.notice = match r {
                    Ok(()) => "Sonvyr Desktop is available in Connect.".into(),
                    Err(e) => format!("Local player: {e}"),
                };
                self.get("devices", "/me/player/devices")
            }
            Message::Tick => {
                if self.playing {
                    self.progress = self
                        .progress
                        .saturating_add(3000)
                        .min(self.current.as_ref().map_or(0, |i| i.duration));
                }
                if self.client.is_some() {
                    self.get("playback", "/me/player")
                } else {
                    Task::none()
                }
            }
            Message::Art(url, Some(bytes)) => {
                self.art.insert(url, image::Handle::from_bytes(bytes));
                Task::none()
            }
            Message::Art(_, None) => Task::none(),
            Message::CheckUpdate => Task::perform(updater::check(), Message::UpdateChecked),
            Message::UpdateChecked(r) => {
                match r {
                    Ok(Some(v)) => {
                        self.notice = format!("Update {v} is available.");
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
                Ok(()) => std::process::exit(0),
                Err(e) => {
                    self.notice = e;
                    Task::none()
                }
            },
        }
    }

    fn art<'a>(&'a self, i: &Item, size: f32) -> Element<'a, Message> {
        if let Some(h) = self.art.get(&i.art) {
            image(h.clone())
                .width(size)
                .height(size)
                .content_fit(iced::ContentFit::Cover)
                .into()
        } else {
            container(text("♪").size(size * 0.43).color(ACCENT))
                .width(size)
                .height(size)
                .align_x(Horizontal::Center)
                .align_y(Vertical::Center)
                .style(|_| surface(CARD, 8.0))
                .into()
        }
    }
    fn nav<'a>(&self, label: &'a str, page: Page) -> Element<'a, Message> {
        let active = self.page == page;
        button(
            text(label)
                .size(15)
                .color(if active { ACCENT } else { MUTED }),
        )
        .width(FILL)
        .padding([11, 14])
        .style(move |_, s| button_style(if active { CARD } else { SIDE }, s))
        .on_press(Message::Go(page))
        .into()
    }
    fn track_row<'a>(&'a self, i: &Item, n: usize) -> Element<'a, Message> {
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
            return container(
                row![
                    self.art(i, 44.0),
                    column![
                        text(i.name.clone()).size(15).color(WHITE),
                        text(i.subtitle.clone()).size(12).color(MUTED)
                    ]
                    .width(FILL),
                    action_button("Open", Message::Go(page))
                ]
                .spacing(12)
                .align_y(Vertical::Center),
            )
            .padding([7, 10])
            .style(|_| surface(PANEL, 8.0))
            .width(FILL)
            .into();
        }
        let item = i.clone();
        let line = row![
            container(text(format!("{:02}", n + 1)).size(12).color(MUTED)).width(30),
            self.art(i, 44.0),
            column![
                text(i.name.clone()).size(15).color(WHITE),
                text(i.subtitle.clone()).size(12).color(MUTED)
            ]
            .spacing(3)
            .width(FILL),
            text(backend::duration(i.duration)).size(12).color(MUTED),
            action_button("▶", Message::Play(item)),
            action_button("+", Message::Enqueue(i.uri.clone())),
            action_button("Add to…", Message::Go(Page::AddToPlaylist(i.uri.clone()))),
        ]
        .spacing(12)
        .align_y(Vertical::Center);
        container(line)
            .padding([7, 10])
            .style(|_| surface(PANEL, 8.0))
            .width(FILL)
            .into()
    }
    fn view(&self) -> Element<'_, Message> {
        let mut sidebar = column![
            text("◈  SONVYR").size(23).color(ACCENT),
            text("NATIVE MUSIC DESK").size(10).color(MUTED),
            Space::new().height(22),
            self.nav("⌂   Home", Page::Home),
            self.nav("⌕   Search", Page::Search),
            self.nav("▤   Your library", Page::Library),
            self.nav("◉   Devices", Page::Devices),
            self.nav("≡   Queue", Page::Queue),
            self.nav("⚙   Settings", Page::Settings),
            Space::new().height(15),
            text("PLAYLISTS").size(10).color(MUTED),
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
            .width(215)
            .height(FILL)
            .style(|_| surface(SIDE, 0.0));
        let mut content = column![].spacing(16);
        if self.update.is_some() {
            content = content.push(
                row![
                    text("A Sonvyr update is available.")
                        .color(ACCENT)
                        .width(FILL),
                    action_button("Install update", Message::Install)
                ]
                .align_y(Vertical::Center),
            );
        }
        if !self.notice.is_empty() {
            content = content.push(
                container(text(self.notice.clone()).size(14).color(ACCENT))
                    .padding(12)
                    .width(FILL)
                    .style(|_| surface(PANEL, 8.0)),
            );
        }
        match &self.page {
            Page::Home => {
                let greeting = if self.user.is_empty() {
                    "Your music desk".into()
                } else {
                    format!("Welcome, {}", self.user)
                };
                let hero = column![
                    text("SONVYR  /  HOME").size(11).color(ACCENT),
                    text(greeting).size(35).color(WHITE),
                    text("A quiet place for your Spotify library and playback.")
                        .size(15)
                        .color(MUTED),
                ]
                .spacing(8);
                content = content.push(
                    container(hero)
                        .padding(24)
                        .width(FILL)
                        .style(|_| surface(CARD, 16.0)),
                );
                if self.client.is_none() {
                    content = content
                        .push(
                            text("Connect your Spotify account to get started.")
                                .size(17)
                                .color(WHITE),
                        )
                        .push(action_button(
                            "Set up Spotify login",
                            Message::Go(Page::Settings),
                        ));
                } else {
                    content = content.push(text("Recently played").size(22).color(WHITE));
                    for (n, i) in self.recent.iter().take(6).enumerate() {
                        content = content.push(self.track_row(i, n));
                    }
                    content = content.push(text("Your playlists").size(22).color(WHITE));
                    content = content.push(self.playlist_grid());
                }
            }
            Page::Search => {
                content = content.push(text("Search").size(32).color(WHITE)).push(
                    row![
                        text_input("Artists, tracks, albums…", &self.query)
                            .on_input(Message::Query)
                            .on_submit(Message::Search)
                            .padding(12),
                        action_button("Search", Message::Search)
                    ]
                    .spacing(10),
                );
                content = content.push(
                    row![
                        action_button("Tracks", Message::SearchKind("track".into())),
                        action_button("Albums", Message::SearchKind("album".into())),
                        action_button("Artists", Message::SearchKind("artist".into())),
                        action_button("Playlists", Message::SearchKind("playlist".into()))
                    ]
                    .spacing(8),
                );
                for (n, i) in self.results.iter().enumerate() {
                    content = content.push(self.track_row(i, n));
                }
            }
            Page::Library => {
                content = content
                    .push(text("Your library").size(32).color(WHITE))
                    .push(
                        row![
                            text_input("New playlist name", &self.playlist_name)
                                .on_input(Message::PlaylistName)
                                .on_submit(Message::CreatePlaylist)
                                .padding(10),
                            action_button("Create playlist", Message::CreatePlaylist)
                        ]
                        .spacing(8),
                    )
                    .push(self.playlist_grid())
                    .push(text("Saved tracks").size(21).color(WHITE));
                for (n, i) in self.saved.iter().enumerate() {
                    content = content.push(self.track_row(i, n));
                }
                if self.next_pages.contains_key("saved") {
                    content = content.push(action_button(
                        "More saved tracks",
                        Message::More("saved".into()),
                    ));
                }
                if self.next_pages.contains_key("playlists") {
                    content = content.push(action_button(
                        "More playlists",
                        Message::More("playlists".into()),
                    ));
                }
            }
            Page::AddToPlaylist(uri) => {
                content = content.push(text("Add to playlist").size(32).color(WHITE));
                for p in &self.playlists {
                    content = content.push(action_button(
                        &p.name,
                        Message::AddTrack(p.id.clone(), uri.clone()),
                    ));
                }
            }
            Page::Playlist(_, name) => {
                content = content
                    .push(text("PLAYLIST").size(11).color(ACCENT))
                    .push(text(name.clone()).size(32).color(WHITE));
                for (n, i) in self.playlist_tracks.iter().enumerate() {
                    content = content.push(self.track_row(i, n));
                }
                if self.next_pages.contains_key("playlist") {
                    content = content.push(action_button(
                        "More tracks",
                        Message::More("playlist".into()),
                    ));
                }
            }
            Page::Album(_, name) | Page::Artist(_, name) => {
                let (label, key) = if matches!(self.page, Page::Album(..)) {
                    ("ALBUM", "album")
                } else {
                    ("ARTIST", "artist")
                };
                content = content
                    .push(text(label).size(11).color(ACCENT))
                    .push(text(name.clone()).size(32).color(WHITE));
                for (n, i) in self.playlist_tracks.iter().enumerate() {
                    content = content.push(self.track_row(i, n));
                }
                if self.next_pages.contains_key(key) {
                    content = content.push(action_button("More", Message::More(key.into())));
                }
            }
            Page::Devices => {
                content = content.push(text("Spotify Connect").size(32).color(WHITE))
                    .push(text("Choose an available playback device. Local playback requires Spotify Premium.").size(15).color(MUTED))
                    .push(action_button(if self.local_starting {"Starting…"} else {"Enable Sonvyr Desktop"},Message::Local));
                for d in &self.devices {
                    if !d.id.is_empty() {
                        content = content.push(
                            row![
                                text(format!("{}  ·  {}", d.name, d.subtitle))
                                    .color(WHITE)
                                    .width(FILL),
                                action_button("Transfer", Message::Device(d.id.clone()))
                            ]
                            .spacing(12)
                            .align_y(Vertical::Center),
                        );
                    }
                }
            }
            Page::Queue => {
                content = content
                    .push(text("Play queue").size(32).color(WHITE))
                    .push(text("Upcoming tracks on the active Connect device.").color(MUTED));
                for (n, i) in self.queue.iter().enumerate() {
                    content = content.push(self.track_row(i, n));
                }
            }
            Page::Settings => {
                content = content.push(text("Settings").size(32).color(WHITE))
                    .push(text("Spotify authorization").size(21).color(WHITE))
                    .push(text("Create an app in the Spotify Developer Dashboard. Register http://127.0.0.1:8898/callback as its redirect URI.").size(14).color(MUTED))
                    .push(text_input("Spotify Client ID",&self.client_id).on_input(Message::ClientId).padding(12))
                    .push(row![action_button("Save",Message::Save),
                        action_button(if self.client.is_some() {"Sign out"} else {"Sign in with Spotify"},
                            if self.client.is_some() {Message::Logout} else {Message::Login})].spacing(10))
                    .push(Space::new().height(15)).push(text("Updates").size(21).color(WHITE))
                    .push(text(format!("Installed version {}",env!("CARGO_PKG_VERSION"))).color(MUTED))
                    .push(action_button("Check for updates",Message::CheckUpdate));
                if self.update.is_some() {
                    content = content.push(action_button("Install update", Message::Install));
                }
            }
        }
        let main = container(scrollable(container(content).padding(24)).height(FILL))
            .width(FILL)
            .height(FILL)
            .style(|_| surface(BG, 0.0));
        let current = self.current.clone().unwrap_or_default();
        let info = row![
            self.art(&current, 50.0),
            column![
                text(if current.name.is_empty() {
                    "Nothing playing".into()
                } else {
                    current.name.clone()
                })
                .size(15)
                .color(WHITE),
                text(current.subtitle.clone()).size(12).color(MUTED)
            ]
            .spacing(3)
        ]
        .spacing(10)
        .align_y(Vertical::Center)
        .width(Length::FillPortion(2));
        let controls = row![
            action_button("◀", Message::Previous),
            action_button(if self.playing { "Ⅱ" } else { "▶" }, Message::Toggle),
            action_button("▶|", Message::Next),
            action_button("♡", Message::Like),
            action_button(
                if self.shuffle {
                    "Shuffle ✓"
                } else {
                    "Shuffle"
                },
                Message::Shuffle
            ),
            action_button(
                if self.repeat == "track" {
                    "Repeat 1"
                } else if self.repeat == "context" {
                    "Repeat ✓"
                } else {
                    "Repeat"
                },
                Message::Repeat
            )
        ]
        .spacing(7);
        let fraction = if current.duration == 0 {
            0.0
        } else {
            (self.progress as f32 / current.duration as f32).clamp(0.0, 1.0)
        };
        let timeline = column![
            controls,
            row![
                text(backend::duration(self.progress)).size(11).color(MUTED),
                slider(0.0..=1.0, fraction, Message::Seek).step(0.01_f32),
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
            text("Volume").size(11).color(MUTED),
            slider(0.0..=1.0, self.volume, Message::Volume).step(0.05_f32)
        ]
        .spacing(4)
        .width(Length::FillPortion(1));
        let bottom = container(
            row![info, timeline, volume]
                .spacing(20)
                .align_y(Vertical::Center),
        )
        .padding([12, 20])
        .width(FILL)
        .style(|_| surface(SIDE, 0.0));
        column![row![side, main].height(FILL), bottom]
            .height(FILL)
            .into()
    }
    fn playlist_grid(&self) -> Element<'_, Message> {
        let mut grid = column![].spacing(10);
        for chunk in self.playlists.chunks(3) {
            let mut line = row![].spacing(10);
            for p in chunk {
                let card = column![
                    self.art(p, 90.0),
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
            grid = grid.push(line);
        }
        grid.into()
    }
}

fn surface(color: Color, radius: f32) -> container::Style {
    container::Style {
        background: Some(Background::Color(color)),
        border: Border::default().rounded(radius),
        ..Default::default()
    }
}
fn button_style(color: Color, status: button::Status) -> button::Style {
    let c = if matches!(status, button::Status::Hovered | button::Status::Pressed) {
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
        border: Border::default().rounded(9),
        ..Default::default()
    }
}
fn action_button(label: &str, msg: Message) -> Element<'_, Message> {
    button(text(label).size(14))
        .padding([9, 13])
        .style(|_, s| button_style(CARD, s))
        .on_press(msg)
        .into()
}
