#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

mod backend;
mod icons;
mod local_player;
mod lyrics;
mod media;
mod menu;
mod mixes;
mod model;
mod playback;
mod private;
mod resume;
mod session_store;
mod soloist_events;
mod theme;
mod ui;
mod updater;
mod visuals;

use iced::{
    Animation, Point, Size, Task,
    animation::Easing,
    widget::{image, operation, scrollable},
    window,
};
use model::{Device, Item, items, parse_item, string};
use rspotify::AuthCodePkceSpotify;
use serde_json::{Value, json};
use souvlaki::{MediaControlEvent, MediaPosition, SeekDirection};
use std::{
    collections::{HashMap, HashSet},
    sync::atomic::{AtomicU32, Ordering},
    time::{Duration, Instant},
};

const SEARCH_ID: &str = "search";
/// Stands for the liked songs as the list being played.
const LIKED: &str = "sonvyr:liked";
const MAIN_ID: &str = "main";
/// How long to wait for Spotify to report a requested track as playing.
const LOAD_LIMIT: Duration = Duration::from_secs(10);
/// After this long, any newly sounding track counts: Spotify sometimes plays a
/// regional copy of the requested one under another address.
const LOAD_SETTLE: Duration = Duration::from_millis(2500);

/// Last pointer position, kept outside the app so that moving the mouse does
/// not redraw it. Menus open here.
static POINTER_X: AtomicU32 = AtomicU32::new(0);
static POINTER_Y: AtomicU32 = AtomicU32::new(0);

fn pointer() -> Point {
    Point::new(
        f32::from_bits(POINTER_X.load(Ordering::Relaxed)),
        f32::from_bits(POINTER_Y.load(Ordering::Relaxed)),
    )
}

#[derive(Debug, Clone, PartialEq)]
enum Page {
    Home,
    Search,
    Library,
    Liked,
    Recent,
    Settings,
    Playlist(String, String),
    Album(String, String),
    Artist(String, String),
    Lyrics,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SettingsTab {
    Appearance,
    Playback,
    Device,
    Account,
    About,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Filter {
    All,
    Playlists,
    Albums,
    Artists,
}

/// Dialogs drawn over the whole window, for text and sign-in only.
#[derive(Debug, Clone, PartialEq)]
enum Modal {
    Connect,
    Key,
    NewPlaylist,
    DeviceName,
    AddMix,
}

#[derive(Debug, Clone, Copy)]
enum WindowAction {
    Drag,
    Minimize,
    Maximize,
    Close,
    Resize(window::Direction),
}

/// A track that was asked for and has not started sounding yet. Until Spotify
/// reports it, older playback states must not move the interface back.
struct Loading {
    expect: Option<String>,
    previous: Option<String>,
    previous_progress: u64,
    since: Instant,
}

impl Loading {
    fn satisfied_by(&self, state: &Value) -> bool {
        let uri = state["item"]["uri"].as_str();
        let progress = state["progress_ms"].as_u64().unwrap_or(0);
        if state["is_playing"].as_bool() != Some(true) || progress == 0 || uri.is_none() {
            return false;
        }
        match &self.expect {
            Some(expect) => {
                uri == Some(expect)
                    || state["item"]["linked_from"]["uri"].as_str() == Some(expect)
                    || (self.since.elapsed() > LOAD_SETTLE && uri != self.previous.as_deref())
            }
            None => uri != self.previous.as_deref() || progress < self.previous_progress,
        }
    }
}

#[derive(Debug, Clone)]
enum Pref {
    Compact(bool),
    LocalFallback(bool),
    Accent(&'static str),
    Theme(&'static str),
    Normalization(bool),
    CheckUpdates(bool),
    ReduceMotion(bool),
    Autostart(bool),
    AudioDevice(String),
    Exclusive(bool),
    ResumeLast(bool),
}

#[derive(Clone)]
enum Message {
    Go(Page),
    Query(String),
    SearchLater(u64),
    Search,
    SearchKind(&'static str),
    LibraryFilter(Filter),
    SettingsTab(SettingsTab),
    OpenSettings(SettingsTab),
    Set(Pref),
    ClearData,
    Login,
    Logged(Result<AuthCodePkceSpotify, String>),
    Restored(Option<AuthCodePkceSpotify>),
    Logout,
    Response(String, Result<Value, String>),
    Play(Item),
    PlayFirst,
    PlaybackStarted(Result<(), String>),
    TransportDone(u64, Result<(), String>),
    PlaybackPolled(u64, Result<Value, String>),
    Toggle,
    Next,
    Previous,
    Seek(f32),
    CommitSeek,
    Volume(f32),
    CommitVolume,
    Mute,
    Shuffle,
    Repeat,
    Like(Item),
    Enqueue(String),
    More(&'static str),
    Show(Modal),
    Dismiss,
    OpenMenu(menu::Target),
    MenuPlaylists(bool),
    RefreshDevices,
    Copy(String),
    Back,
    PlayLiked,
    Window(WindowAction),
    Opened(window::Id),
    Handle(Option<isize>),
    Maximized(bool),
    Media(MediaControlEvent),
    PlaylistName(String),
    CreatePlaylist,
    AddTrack(String, String),
    Device(String),
    DeviceNameInput(String),
    SaveDeviceName,
    SoloistKey(String),
    SoloistSave,
    SoloistInstall,
    SoloistDone(Result<(), String>),
    SoloistDashboard,
    LocalStop,
    Local,
    LocalReady(Result<(), String>),
    HistoryTab(bool),
    Panel,
    Hover(String),
    Unhover(String),
    Resized(Size),
    FocusSearch,
    Escape,
    Space,
    Tick,
    Frame,
    Art(String, Option<(u32, u32, Vec<u8>)>),
    CheckUpdate,
    UpdateChecked(Result<Option<String>, String>),
    Install,
    Installed(Result<(), String>),
    Outputs(Vec<local_player::Output>),
    Dequeue(String),
    MixLink(String),
    AddMix,
    /// The flag says that the user asked for this playlist by its link.
    MixResolved(String, bool, Result<Item, String>),
    RemoveMix(String),
    /// Ids of Spotify's playlists saved in the library.
    SavedMixes(Result<Vec<String>, String>),
    MixTracks(String, Result<Value, String>),
    LyricsLoaded(String, Result<Option<lyrics::Lyrics>, String>),
    LyricsRetry,
    ToggleLyrics,
    SeekTo(u64),
    Scrolled(f32),
    Wheel,
    Pressed,
    SyncLyrics,
}

/// The words of one track, and how far the page has followed them.
struct Words {
    uri: String,
    /// `None` while they are being fetched.
    result: Option<Result<Option<lyrics::Lyrics>, String>>,
    /// The sung line.
    line: Option<usize>,
    /// When the sung line last changed, for fading between lines.
    changed: Instant,
    /// The page scrolls along; scrolling by hand stops that.
    following: bool,
    /// The page has to be brought to the sung line.
    moving: bool,
    glide: Option<Glide>,
}

/// An eased scroll from one position to another.
#[derive(Debug, Clone, Copy)]
struct Glide {
    from: f32,
    to: f32,
    since: Instant,
}

impl Glide {
    const TIME: Duration = Duration::from_millis(650);

    fn at(&self, now: Instant) -> f32 {
        let t = (now.saturating_duration_since(self.since).as_secs_f32()
            / Self::TIME.as_secs_f32())
        .min(1.0);
        // Slow at both ends.
        let eased = if t < 0.5 {
            4.0 * t * t * t
        } else {
            1.0 - (-2.0 * t + 2.0).powi(3) / 2.0
        };
        self.from + (self.to - self.from) * eased
    }

    fn done(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.since) >= Self::TIME
    }
}

struct App {
    page: Page,
    client: Option<AuthCodePkceSpotify>,
    preferences: backend::Settings,
    settings_tab: SettingsTab,
    filter: Filter,
    search_kind: &'static str,
    query: String,
    query_version: u64,
    saved: Vec<Item>,
    playlists: Vec<Item>,
    /// Playlists made by Spotify, which the library listing leaves out.
    mixes: mixes::Mixes,
    mix_pending: HashSet<String>,
    mix_link: String,
    albums: Vec<Item>,
    recent: Vec<Item>,
    results: Vec<Item>,
    playlist_tracks: Vec<Item>,
    queue: Vec<Item>,
    /// Tracks taken out of the queue. Spotify cannot remove them, so they are
    /// hidden and skipped when their turn comes.
    skipped: Vec<String>,
    artist_top: Vec<Item>,
    artist_art: String,
    /// The volume was changed while no device held the track.
    volume_unsent: bool,
    /// The position a resumed track has to start from.
    resume_at: Option<(String, u64)>,
    devices: Vec<Device>,
    /// The playlist or album the current track plays from.
    context: String,
    /// The shown track is not loaded on any device; playing it starts it anew.
    detached: bool,
    saved_at: Instant,
    queue_at: Instant,
    /// Soloist should be running, so it is restarted if it exits.
    player_wanted: bool,
    player_restarted: Instant,
    /// Continue the current track once Soloist has restarted.
    resume_after_restart: bool,
    muted_volume: f32,
    device_kind: String,
    next_pages: HashMap<String, String>,
    liked: HashSet<String>,
    art: HashMap<String, image::Handle>,
    art_pending: HashSet<String>,
    hero: image::Handle,
    /// Address of the Spotify profile picture.
    photo: String,
    /// A saved session is being restored.
    restoring: bool,
    /// What an empty playlist, album or artist page says.
    detail_note: &'static str,
    outputs: Vec<local_player::Output>,
    backdrop: Option<image::Handle>,
    current: Option<Item>,
    playing: bool,
    progress: u64,
    play_pending: bool,
    busy: bool,
    notice: String,
    notice_until: Instant,
    user: String,
    local_starting: bool,
    soloist_key: String,
    soloist_busy: bool,
    device_name_input: String,
    playlist_name: String,
    update: Option<String>,
    volume: f32,
    shuffle: bool,
    repeat: String,
    history_tab: bool,
    panel_open: bool,
    menu: Option<menu::Menu>,
    menu_anim: Animation<bool>,
    modal_anim: Animation<bool>,
    toast_anim: Animation<bool>,
    panel_anim: Animation<bool>,
    hover_anim: Animation<bool>,
    page_anim: Animation<bool>,
    /// The time animations are drawn at.
    now: Instant,
    history: Vec<Page>,
    loading: Option<Loading>,
    detail_loading: bool,
    searching: bool,
    window_id: Option<window::Id>,
    maximized: bool,
    media: Option<media::Media>,
    modal: Option<Modal>,
    hover: Option<String>,
    words: Option<Words>,
    /// How far the main panel is scrolled.
    main_scroll: f32,
    window: Size,
    phase: f32,
    playback_anchor: Option<(Instant, u64)>,
    transport: playback::Transport,
    playback_revision: u64,
    poll_pending: bool,
    poll_after: Instant,
    seek_dragging: bool,
    volume_dragging: bool,
    device_name: String,
    sync_error: bool,
}

impl Default for App {
    fn default() -> Self {
        let now = Instant::now();
        Self {
            page: Page::Home,
            client: None,
            preferences: backend::settings(),
            settings_tab: SettingsTab::Appearance,
            filter: Filter::All,
            search_kind: "all",
            query: String::new(),
            query_version: 0,
            saved: vec![],
            playlists: vec![],
            mixes: Default::default(),
            mix_pending: HashSet::new(),
            mix_link: String::new(),
            albums: vec![],
            recent: vec![],
            results: vec![],
            playlist_tracks: vec![],
            queue: vec![],
            skipped: vec![],
            artist_top: vec![],
            artist_art: String::new(),
            volume_unsent: false,
            resume_at: None,
            devices: vec![],
            context: String::new(),
            detached: false,
            saved_at: now,
            queue_at: now,
            player_wanted: false,
            player_restarted: now,
            resume_after_restart: false,
            muted_volume: 0.7,
            device_kind: String::new(),
            next_pages: HashMap::new(),
            liked: HashSet::new(),
            art: HashMap::new(),
            art_pending: HashSet::new(),
            hero: visuals::hero(),
            photo: String::new(),
            restoring: false,
            detail_note: "",
            outputs: vec![],
            backdrop: None,
            current: None,
            playing: false,
            progress: 0,
            play_pending: false,
            busy: false,
            notice: String::new(),
            notice_until: Instant::now(),
            user: String::new(),
            local_starting: false,
            soloist_key: String::new(),
            soloist_busy: false,
            device_name_input: String::new(),
            playlist_name: String::new(),
            update: None,
            volume: 0.7,
            shuffle: false,
            repeat: "off".into(),
            history_tab: false,
            panel_open: true,
            menu: None,
            menu_anim: tween(false, 130),
            modal_anim: tween(false, 220),
            toast_anim: tween(false, 260),
            panel_anim: tween(true, 260),
            hover_anim: tween(false, 160),
            page_anim: tween(true, 280),
            now,
            history: vec![],
            loading: None,
            detail_loading: false,
            searching: false,
            window_id: None,
            maximized: false,
            media: None,
            modal: None,
            hover: None,
            words: None,
            main_scroll: 0.0,
            window: Size::new(1280.0, 820.0),
            phase: 0.0,
            playback_anchor: None,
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

/// An ease-out animation between two states.
fn tween(state: bool, millis: u64) -> Animation<bool> {
    Animation::new(state)
        .duration(Duration::from_millis(millis))
        .easing(Easing::EaseOutCubic)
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

    std::thread::spawn(media::register_identity);

    #[cfg(windows)]
    unsafe {
        #[link(name = "shell32")]
        unsafe extern "system" {
            fn SetCurrentProcessExplicitAppUserModelID(id: *const u16) -> i32;
        }
        let id: Vec<u16> = media::APP_ID.encode_utf16().chain(Some(0)).collect();
        SetCurrentProcessExplicitAppUserModelID(id.as_ptr());
    }
    iced::application(App::boot, App::update, App::view)
        .title("Sonvyr")
        .font(include_bytes!("../assets/InterVariable.ttf").as_slice())
        .default_font(theme::regular())
        .antialiasing(true)
        .theme(|app: &App| {
            iced::Theme::custom(
                "Sonvyr",
                iced::theme::Palette {
                    background: theme::palette().base,
                    text: theme::TEXT,
                    primary: app.accent(),
                    success: theme::accent("mint"),
                    warning: theme::rgba(240, 196, 110, 255),
                    danger: theme::rgba(245, 122, 122, 255),
                },
            )
        })
        .subscription(App::subscription)
        .window(iced::window::Settings {
            size: Size::new(1280.0, 820.0),
            min_size: Some(Size::new(900.0, 640.0)),
            // The interface draws its own title bar.
            decorations: false,
            platform_specific: window_platform(),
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

#[cfg(windows)]
fn window_platform() -> window::settings::PlatformSpecific {
    window::settings::PlatformSpecific {
        undecorated_shadow: true,
        corner_preference: window::settings::platform::CornerPreference::Round,
        ..Default::default()
    }
}

#[cfg(not(windows))]
fn window_platform() -> window::settings::PlatformSpecific {
    Default::default()
}

/// The native window handle that the Windows media controls attach to.
fn native_handle(window: &dyn window::Window) -> Option<isize> {
    use raw_window_handle::RawWindowHandle;
    match window.window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(handle) => Some(handle.hwnd.get()),
        _ => None,
    }
}

impl App {
    fn boot() -> (Self, Task<Message>) {
        let mut app = App::default();
        app.volume = app.preferences.volume;
        app.apply_theme();
        app.panel_open = app.preferences.show_panel;
        app.panel_anim = tween(app.panel_open, 260);
        app.restoring = backend::data_dir().join("session.bin").is_file();
        let cover = if app.restoring {
            app.restore_last()
        } else {
            Task::none()
        };
        if std::env::args().any(|arg| arg == "--setup-soloist") {
            app.page = Page::Settings;
            app.settings_tab = SettingsTab::Device;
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
        let player = if app.preferences.autostart_player && local_player::ready() {
            app.local_starting = true;
            Task::perform(local_player::start(), Message::LocalReady)
        } else {
            Task::none()
        };
        (app, Task::batch([restore, update, player, cover]))
    }

    fn subscription(&self) -> iced::Subscription<Message> {
        let tick = if self.client.is_some() {
            let every = if self.loading.is_some() { 700 } else { 3000 };
            iced::time::every(Duration::from_millis(every)).map(|_| Message::Tick)
        } else {
            iced::Subscription::none()
        };
        let interval = if self.animating() {
            Some(16)
        } else if self.playing && self.preferences.animations {
            Some(50)
        } else if self.playing || !self.notice.is_empty() {
            Some(250)
        } else {
            None
        };
        let frame = match interval {
            Some(ms) => iced::time::every(Duration::from_millis(ms)).map(|_| Message::Frame),
            None => iced::Subscription::none(),
        };
        let input = iced::event::listen_with(|event, status, _| {
            use iced::keyboard::{Event as Key, Key as Code, key::Named};
            use iced::mouse::{Button, Event as Mouse};
            let (key, modifiers) = match event {
                iced::Event::Mouse(Mouse::CursorMoved { position }) => {
                    POINTER_X.store(position.x.to_bits(), Ordering::Relaxed);
                    POINTER_Y.store(position.y.to_bits(), Ordering::Relaxed);
                    return None;
                }
                iced::Event::Mouse(Mouse::ButtonPressed(Button::Back)) => {
                    return Some(Message::Back);
                }
                iced::Event::Mouse(Mouse::ButtonPressed(Button::Left)) => {
                    return Some(Message::Pressed);
                }
                iced::Event::Mouse(Mouse::WheelScrolled { .. }) => return Some(Message::Wheel),
                iced::Event::Keyboard(Key::KeyPressed { key, modifiers, .. }) => (key, modifiers),
                _ => return None,
            };
            let free = status == iced::event::Status::Ignored;
            match key.as_ref() {
                Code::Character("k" | "l") if modifiers.command() => Some(Message::FocusSearch),
                Code::Named(Named::Escape) => Some(Message::Escape),
                Code::Named(Named::Space) if free => Some(Message::Space),
                Code::Named(Named::ArrowRight) if free && modifiers.command() => {
                    Some(Message::Next)
                }
                Code::Named(Named::ArrowLeft) if free && modifiers.command() => {
                    Some(Message::Previous)
                }
                Code::Named(Named::ArrowLeft) if modifiers.alt() => Some(Message::Back),
                _ => None,
            }
        });
        iced::Subscription::batch([
            tick,
            frame,
            input,
            window::resize_events().map(|(_, size)| Message::Resized(size)),
            window::open_events().map(Message::Opened),
            iced::Subscription::run(media::events).map(Message::Media),
        ])
    }

    /// Whether something on screen is still moving.
    fn animating(&self) -> bool {
        let now = self.now;
        self.words
            .as_ref()
            .is_some_and(|words| words.glide.is_some() || words.changed.elapsed() < Glide::TIME)
            && self.page == Page::Lyrics
            || self.loading.is_some()
            || self.play_pending
            || self.restoring
            || self.detail_loading
            || self.searching
            || [
                &self.menu_anim,
                &self.modal_anim,
                &self.toast_anim,
                &self.panel_anim,
                &self.hover_anim,
                &self.page_anim,
            ]
            .iter()
            .any(|animation| animation.is_animating(now))
    }

    /// Angle of the loading spinner.
    fn spin(&self) -> f32 {
        self.phase
    }

    /// Restarts an animation from its beginning, unless motion is reduced.
    fn replay(animation: &mut Animation<bool>, millis: u64, animate: bool, now: Instant) {
        *animation = tween(!animate, millis);
        animation.go_mut(true, now);
    }

    fn signed_in(&self) -> bool {
        self.client.is_some()
    }

    fn accent(&self) -> iced::Color {
        theme::accent(&self.preferences.accent)
    }

    fn clear_library(&mut self) {
        self.saved.clear();
        self.playlists.clear();
        self.mixes = Default::default();
        self.mix_pending.clear();
        self.albums.clear();
        self.recent.clear();
        self.results.clear();
        self.playlist_tracks.clear();
        self.queue.clear();
        self.skipped.clear();
        self.artist_top.clear();
        self.devices.clear();
        self.next_pages.clear();
        self.liked.clear();
        self.art.clear();
        self.art_pending.clear();
        self.history.clear();
        self.loading = None;
        self.current = None;
        self.playing = false;
        self.progress = 0;
        self.playback_anchor = None;
        self.context.clear();
        self.detached = false;
    }

    /// Every control that needs Spotify offers to connect the account instead.
    fn ask_to_connect(&mut self) -> Task<Message> {
        self.menu = None;
        self.open(Modal::Connect);
        Task::none()
    }

    fn open(&mut self, modal: Modal) {
        if self.modal.as_ref() != Some(&modal) {
            let now = Instant::now();
            self.now = now;
            Self::replay(&mut self.modal_anim, 220, self.preferences.animations, now);
        }
        self.modal = Some(modal);
    }

    /// Freezes the progress bar until Spotify reports the change.
    fn start_loading(&mut self, expect: Option<String>) {
        self.loading = Some(Loading {
            expect,
            previous: self.current.as_ref().map(|i| i.uri.clone()),
            previous_progress: self.progress,
            since: Instant::now(),
        });
        self.playback_anchor = None;
    }

    fn poll_soon(&mut self) -> Task<Message> {
        self.poll_after = Instant::now() + Duration::from_millis(450);
        Task::perform(
            async { tokio::time::sleep(Duration::from_millis(500)).await },
            |_| Message::Tick,
        )
    }

    /// Shows the player's state in Windows.
    fn update_media(&mut self) {
        let playing = self.playing && self.loading.is_none();
        if let Some(media) = &mut self.media {
            media.show(self.current.as_ref(), playing, self.progress);
        }
    }

    fn apply_theme(&mut self) {
        theme::set(&self.preferences.theme, &self.preferences.accent);
        self.backdrop = theme::palette()
            .glass
            .then(|| visuals::backdrop(self.preferences.theme == "plum"));
    }

    /// Settings that Soloist only reads at launch apply by restarting it.
    /// `name` is the device name the running player was started with.
    fn restart_player(&mut self, name: &str) -> Task<Message> {
        if !local_player::running() || self.local_starting {
            return Task::none();
        }
        if self.device_name == name {
            self.resume_after_restart = self.playing;
            self.set_playing(false);
            self.loading = None;
            self.detached = true;
            self.persist();
        }
        self.local_starting = true;
        self.player_restarted = Instant::now();
        self.notice = "Przełączanie odtwarzacza…".into();
        Task::perform(local_player::restart(), Message::LocalReady)
    }

    /// Shows the track from the previous launch, paused.
    fn restore_last(&mut self) -> Task<Message> {
        if !self.preferences.resume_last {
            return Task::none();
        }
        let Some(last) = resume::load() else {
            return Task::none();
        };
        self.progress = last.progress;
        self.context = last.context;
        self.playing = false;
        self.playback_anchor = None;
        self.detached = true;
        self.current = Some(last.item.clone());
        self.fetch_art(&[last.item])
    }

    fn last(&self) -> Option<resume::Last> {
        let item = self.current.clone().filter(Item::is_track)?;
        Some(resume::Last {
            item,
            progress: self.progress,
            context: self.context.clone(),
            volume: self.volume,
        })
    }

    fn persist(&mut self) {
        self.saved_at = Instant::now();
        if self.preferences.resume_last
            && self.signed_in()
            && let Some(last) = self.last()
        {
            resume::save(&last);
        }
    }

    /// Continues the shown track from its position, on the active device or,
    /// with `local`, on Sonvyr's own player.
    fn resume_playback(&mut self, local: bool) -> Task<Message> {
        if self.play_pending {
            return Task::none();
        }
        let (Some(client), Some(last)) = (self.client.clone(), self.last()) else {
            return Task::none();
        };
        self.invalidate_playback();
        self.transport.reset();
        self.start_loading(Some(last.item.uri.clone()));
        self.resume_at = Some((last.item.uri.clone(), last.progress));
        self.playing = true;
        self.detached = false;
        self.play_pending = true;
        let body = last.request();
        if local {
            Task::perform(
                playback::start_local(client, body),
                Message::PlaybackStarted,
            )
        } else {
            Task::perform(
                playback::start(client, body, self.preferences.local_fallback),
                Message::PlaybackStarted,
            )
        }
    }

    /// Makes the freshly started player Spotify's active device, so that the
    /// first track does not have to wait for that.
    fn warm_up(&self) -> Task<Message> {
        let Some(client) = self.client.clone() else {
            return Task::none();
        };
        let name = self.preferences.device_name.clone();
        Task::perform(
            async move { playback::claim(client, name).await },
            |result| Message::Response("warmed".into(), result),
        )
    }

    /// Asks Spotify which of the listed tracks are in the library.
    fn check_liked(&self, list: &[Item]) -> Task<Message> {
        let uris: Vec<&str> = list
            .iter()
            .filter(|item| item.is_track() && !self.liked.contains(&item.uri))
            .map(|item| item.uri.as_str())
            .collect();
        // The endpoint accepts at most 40 addresses at a time.
        Task::batch(uris.chunks(40).map(|chunk| {
            let joined = chunk.join(",");
            self.get(
                &format!("contains:{joined}"),
                &format!("/me/library/contains?uris={}", encode(&joined)),
            )
        }))
    }

    fn animate_navigation(&mut self) {
        let now = Instant::now();
        self.now = now;
        Self::replay(&mut self.page_anim, 280, self.preferences.animations, now);
    }

    fn save_preferences(&mut self) {
        if let Err(e) = backend::save_settings(&self.preferences) {
            self.notice = format!("Nie udało się zapisać ustawień: {e}");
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
        // Spotify changes the covers of its playlists, so they are asked again.
        let known: Vec<String> = self.mixes.list.iter().map(|mix| mix.id.clone()).collect();
        let mixes = Task::batch(known.into_iter().map(|id| self.fetch_mix(id, false)));
        let covers = self.fetch_art(&self.mixes.list.clone());
        let saved = match self.client.clone() {
            Some(client) => Task::perform(private::playlists(client), Message::SavedMixes),
            None => Task::none(),
        };
        Task::batch([
            saved,
            mixes,
            covers,
            self.get("profile", "/me"),
            self.get("saved", "/me/tracks?limit=50"),
            self.get("playlists", "/me/playlists?limit=50"),
            self.get("albums", "/me/albums?limit=50"),
            self.get("recent", "/me/player/recently-played?limit=30"),
            self.poll_playback(),
            self.get("devices", "/me/player/devices"),
            self.fetch_queue(0),
        ])
    }
    fn fetch_mix(&mut self, id: String, asked: bool) -> Task<Message> {
        if !self.mix_pending.insert(id.clone()) && !asked {
            return Task::none();
        }
        Task::perform(mixes::fetch(id.clone()), move |result| {
            Message::MixResolved(id.clone(), asked, result)
        })
    }

    /// Remembers the playlists made by Spotify that something was played from.
    fn discover_mixes<'a>(&mut self, contexts: impl Iterator<Item = &'a str>) -> Task<Message> {
        let found: Vec<String> = contexts
            .filter_map(mixes::id_of_uri)
            .filter(|id| {
                mixes::made_by_spotify(id)
                    && !self.mixes.contains(id)
                    && !self.mixes.hidden.contains(id)
                    && !self.playlists.iter().any(|known| known.id == *id)
            })
            .collect();
        Task::batch(found.into_iter().map(|id| self.fetch_mix(id, false)))
    }

    /// Asks the local player while it is the one playing, otherwise Spotify.
    /// `delay` gives a just added track time to arrive.
    fn fetch_queue(&self, delay: u64) -> Task<Message> {
        let Some(client) = self.client.clone() else {
            return Task::none();
        };
        Task::perform(
            async move {
                tokio::time::sleep(Duration::from_millis(delay)).await;
                match soloist_events::queue().await {
                    Some(queue) => Ok(queue),
                    None => {
                        backend::api(&client, reqwest::Method::GET, "/me/player/queue", None).await
                    }
                }
            },
            |result| Message::Response("queue".into(), result),
        )
    }
    /// Data that follows the track which is playing.
    fn track_changed(&self) -> Task<Message> {
        let Some(item) = self.current.as_ref().filter(|item| item.is_track()) else {
            return Task::none();
        };
        Task::batch([
            self.fetch_queue(0),
            self.get("recent", "/me/player/recently-played?limit=30"),
            self.get(
                &format!("contains:{}", item.uri),
                &format!("/me/library/contains?uris={}", encode(&item.uri)),
            ),
        ])
    }
    fn search(&mut self) -> Task<Message> {
        let q = self.query.trim().to_owned();
        if q.is_empty() {
            self.results.clear();
            return Task::none();
        }
        let kind = match self.search_kind {
            "all" => "track,artist,album,playlist",
            kind => kind,
        };
        self.get(
            "search",
            &format!("/search?q={}&type={}&limit=10", encode(&q), encode(kind)),
        )
    }
    fn fetch_art(&mut self, list: &[Item]) -> Task<Message> {
        let mut urls = HashSet::new();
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
                    Task::perform(download_art(url), |(url, pixels)| Message::Art(url, pixels))
                }),
        )
    }

    /// Whether a request failed because the sign-in is no longer valid.
    fn lost_session(msg: &Message) -> bool {
        matches!(
            msg,
            Message::Response(_, Err(error))
            | Message::PlaybackStarted(Err(error))
            | Message::TransportDone(_, Err(error))
            | Message::PlaybackPolled(_, Err(error))
                if error.contains(backend::SIGNED_OUT)
        )
    }

    /// Signs out and offers to sign in again.
    fn expire_session(&mut self) -> Task<Message> {
        let task = self.handle(Message::Logout);
        self.play_pending = false;
        self.notice = backend::SIGNED_OUT.into();
        self.open(Modal::Connect);
        task
    }

    fn update(&mut self, msg: Message) -> Task<Message> {
        let before = self.notice.clone();
        self.now = Instant::now();
        let task = if self.signed_in() && Self::lost_session(&msg) {
            self.expire_session()
        } else {
            self.handle(msg)
        };
        let task = Task::batch([task, self.follow_lyrics()]);
        self.update_media();
        if self.notice != before {
            if before.is_empty() {
                Self::replay(
                    &mut self.toast_anim,
                    260,
                    self.preferences.animations,
                    self.now,
                );
            }
            let seconds = 3.5 + self.notice.len() as f32 / 60.0;
            self.notice_until = Instant::now() + Duration::from_secs_f32(seconds);
        }
        task
    }

    /// Fetches the words of the track now shown and keeps the sung line in view.
    fn follow_lyrics(&mut self) -> Task<Message> {
        if self.page != Page::Lyrics {
            // Coming back scrolls to the sung line again.
            if let Some(words) = &mut self.words {
                words.line = None;
                words.following = true;
                words.moving = false;
                words.glide = None;
            }
            return Task::none();
        }
        let (Some(client), Some(item)) = (&self.client, &self.current) else {
            return Task::none();
        };
        if !item.is_track() {
            return Task::none();
        }
        if self
            .words
            .as_ref()
            .is_none_or(|words| words.uri != item.uri)
        {
            self.words = Some(Words {
                uri: item.uri.clone(),
                result: None,
                line: None,
                changed: self.now,
                following: true,
                moving: false,
                glide: None,
            });
            self.main_scroll = 0.0;
            let uri = item.uri.clone();
            return Task::batch([
                operation::snap_to(MAIN_ID, scrollable::RelativeOffset::START),
                Task::perform(lyrics::fetch(client.clone(), item.clone()), move |result| {
                    Message::LyricsLoaded(uri.clone(), result)
                }),
            ]);
        }
        let position = self.progress;
        let Some(words) = &mut self.words else {
            return Task::none();
        };
        let Some(Ok(Some(found))) = &words.result else {
            return Task::none();
        };
        if !found.synced {
            return Task::none();
        }
        let line = found.line_at(position);
        if line != words.line {
            words.line = line;
            words.changed = self.now;
            words.moving = true;
        }
        if !words.following {
            return Task::none();
        }
        let moving = std::mem::take(&mut words.moving);
        let (line, glide) = (words.line, words.glide);
        let now = self.now;
        let mut glide = glide;
        if moving {
            // A new target is approached from wherever the page is by now.
            let from = glide.map_or(self.main_scroll, |glide| glide.at(now));
            let to = self.lyrics_offset(line.unwrap_or(0));
            glide = Some(if self.preferences.animations {
                Glide {
                    from,
                    to,
                    since: now,
                }
            } else {
                Glide {
                    from: to,
                    to,
                    since: now,
                }
            });
        }
        let Some(active) = glide else {
            return Task::none();
        };
        let y = active.at(now);
        let finished = active.done(now) || active.from == active.to;
        self.main_scroll = y;
        if let Some(words) = &mut self.words {
            words.glide = (!finished).then_some(active);
        }
        operation::scroll_to(MAIN_ID, scrollable::AbsoluteOffset { x: 0.0, y })
    }

    /// The user took over the scrolling of the lyrics.
    fn stop_following(&mut self) {
        if self.page == Page::Lyrics
            && self.menu.is_none()
            && self.modal.is_none()
            && let Some(words) = &mut self.words
        {
            words.following = false;
            words.glide = None;
        }
    }

    fn handle(&mut self, msg: Message) -> Task<Message> {
        match msg {
            Message::LyricsLoaded(uri, result) => {
                if let Some(words) = self.words.as_mut().filter(|words| words.uri == uri) {
                    words.result = Some(result);
                }
                Task::none()
            }
            Message::LyricsRetry => {
                self.words = None;
                Task::none()
            }
            Message::ToggleLyrics => {
                if self.page == Page::Lyrics {
                    self.handle(Message::Back)
                } else {
                    self.handle(Message::Go(Page::Lyrics))
                }
            }
            Message::Scrolled(y) => {
                self.main_scroll = y;
                Task::none()
            }
            Message::Wheel => {
                if self.over_main(pointer()) {
                    self.stop_following();
                }
                Task::none()
            }
            Message::Pressed => {
                // Pressing the scrollbar takes over as the wheel does.
                if self.over_scrollbar(pointer()) {
                    self.stop_following();
                }
                Task::none()
            }
            Message::SyncLyrics => {
                if let Some(words) = &mut self.words {
                    words.following = true;
                    words.moving = true;
                }
                Task::none()
            }
            Message::SeekTo(position) => {
                if self.loading.is_some() || self.current.is_none() {
                    return Task::none();
                }
                if let Some(words) = &mut self.words {
                    words.following = true;
                    words.moving = true;
                }
                self.invalidate_playback();
                self.progress = position;
                self.playback_anchor =
                    (self.playing && self.signed_in()).then(|| (Instant::now(), position));
                self.handle(Message::CommitSeek)
            }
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
                self.handle(Message::Response("playback".into(), result))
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
                    // The device that held the track is gone.
                    if self.playing && playback::device_lost(&error) {
                        self.set_playing(false);
                        return self.resume_playback(false);
                    }
                    self.set_playing(self.transport.confirmed.unwrap_or(false));
                    self.notice = error;
                    self.poll_after = Instant::now();
                    return self.poll_playback();
                }
                self.poll_after = Instant::now() + Duration::from_millis(1200);
                self.refresh_playback_soon()
            }
            Message::Back => match self.history.pop() {
                Some(page) => {
                    let task = self.handle(Message::Go(page));
                    // Going back must not add the page that was just left.
                    self.history.pop();
                    task
                }
                None => Task::none(),
            },
            Message::Go(page) => {
                let changed = self.page != page;
                if changed {
                    self.animate_navigation();
                    self.history.push(self.page.clone());
                    if self.history.len() > 50 {
                        self.history.remove(0);
                    }
                }
                self.menu = None;
                self.modal = None;
                self.hover = None;
                if matches!(
                    page,
                    Page::Playlist(..) | Page::Album(..) | Page::Artist(..)
                ) {
                    self.playlist_tracks.clear();
                    self.next_pages.remove("playlist");
                    self.next_pages.remove("album");
                    self.next_pages.remove("artist");
                    self.detail_note = "";
                    self.detail_loading = self.signed_in();
                    self.artist_top.clear();
                    self.artist_art.clear();
                }
                let task = match &page {
                    // The Web API keeps the tracks of Spotify's playlists to itself.
                    Page::Playlist(id, _)
                        if self.mixes.contains(id) || mixes::made_by_spotify(id) =>
                    {
                        match self.client.clone() {
                            Some(client) => {
                                let id = id.clone();
                                Task::perform(private::tracks(client, id.clone()), move |result| {
                                    Message::MixTracks(id.clone(), result)
                                })
                            }
                            None => Task::none(),
                        }
                    }
                    Page::Playlist(id, _) => {
                        self.get("playlist", &format!("/playlists/{id}/items?limit=50"))
                    }
                    Page::Album(id, _) => {
                        self.get("album", &format!("/albums/{id}/tracks?limit=50"))
                    }
                    Page::Artist(id, name) => Task::batch([
                        self.get("artist", &format!("/artists/{id}/albums?limit=50")),
                        self.get("artist_info", &format!("/artists/{id}")),
                        // Spotify no longer offers an artist's top tracks; search
                        // returns the most popular ones.
                        self.get(
                            "artist_top",
                            &format!(
                                "/search?q={}&type=track&limit=10",
                                encode(&format!("artist:\"{name}\""))
                            ),
                        ),
                    ]),
                    // Lists are fetched again so they match the account.
                    Page::Home | Page::Recent => {
                        self.get("recent", "/me/player/recently-played?limit=30")
                    }
                    Page::Library => Task::batch([
                        self.get("playlists", "/me/playlists?limit=50"),
                        self.get("albums", "/me/albums?limit=50"),
                    ]),
                    Page::Liked => self.get("saved", "/me/tracks?limit=50"),
                    _ => Task::none(),
                };
                self.page = page;
                if changed {
                    Task::batch([
                        task,
                        operation::snap_to(MAIN_ID, scrollable::RelativeOffset::START),
                    ])
                } else {
                    task
                }
            }
            Message::Query(q) => {
                self.query = q;
                self.searching = self.signed_in() && !self.query.trim().is_empty();
                if self.page != Page::Search {
                    self.history.push(self.page.clone());
                    self.animate_navigation();
                    self.page = Page::Search;
                }
                self.query_version += 1;
                let version = self.query_version;
                if !self.signed_in() || self.query.trim().is_empty() {
                    return self.search();
                }
                Task::perform(
                    async { tokio::time::sleep(Duration::from_millis(350)).await },
                    move |_| Message::SearchLater(version),
                )
            }
            Message::SearchLater(version) => {
                if version == self.query_version {
                    self.search()
                } else {
                    Task::none()
                }
            }
            Message::Search => {
                if self.page != Page::Search {
                    self.animate_navigation();
                    self.page = Page::Search;
                }
                self.query_version += 1;
                self.search()
            }
            Message::SearchKind(kind) => {
                self.search_kind = kind;
                self.results.clear();
                self.searching = self.signed_in() && !self.query.trim().is_empty();
                self.search()
            }
            Message::LibraryFilter(filter) => {
                self.filter = filter;
                Task::none()
            }
            Message::SettingsTab(tab) => {
                self.settings_tab = tab;
                if tab != SettingsTab::Playback {
                    return Task::none();
                }
                // Reading the Windows registry takes long enough to freeze the page.
                Task::perform(
                    async {
                        tokio::task::spawn_blocking(local_player::audio_outputs)
                            .await
                            .unwrap_or_default()
                    },
                    Message::Outputs,
                )
            }
            Message::OpenSettings(tab) => {
                let outputs = self.handle(Message::SettingsTab(tab));
                Task::batch([outputs, self.handle(Message::Go(Page::Settings))])
            }
            Message::Set(pref) => {
                let old = self.preferences.clone();
                match pref {
                    Pref::Compact(value) => self.preferences.compact = value,
                    Pref::LocalFallback(value) => self.preferences.local_fallback = value,
                    Pref::Accent(value) => self.preferences.accent = value.into(),
                    Pref::Theme(value) => self.preferences.theme = value.into(),
                    Pref::Normalization(value) => self.preferences.normalization = value,
                    Pref::CheckUpdates(value) => self.preferences.check_updates = value,
                    Pref::ReduceMotion(value) => {
                        self.preferences.animations = !value;
                        if value {
                            self.page_anim = tween(true, 280);
                        }
                    }
                    Pref::Autostart(value) => self.preferences.autostart_player = value,
                    Pref::AudioDevice(value) => self.preferences.audio_device = value,
                    Pref::Exclusive(value) => self.preferences.exclusive_audio = value,
                    Pref::ResumeLast(value) => {
                        self.preferences.resume_last = value;
                        if !value {
                            resume::clear();
                        }
                    }
                }
                self.save_preferences();
                if old.theme != self.preferences.theme || old.accent != self.preferences.accent {
                    self.apply_theme();
                }
                // Choosing the value already in use must not interrupt the music.
                if old.normalization != self.preferences.normalization
                    || old.audio_device != self.preferences.audio_device
                    || old.exclusive_audio != self.preferences.exclusive_audio
                {
                    self.restart_player(&old.device_name)
                } else {
                    Task::none()
                }
            }
            Message::ClearData => {
                self.preferences = backend::Settings::default();
                self.volume = self.preferences.volume;
                self.apply_theme();
                resume::clear();
                // Downloaded covers are fetched again when they are next shown.
                self.art.clear();
                self.notice = "Wyczyszczono lokalne ustawienia i pamięć okładek.".into();
                self.save_preferences();
                if self.signed_in() {
                    self.refresh()
                } else {
                    Task::none()
                }
            }
            Message::PlaybackStarted(result) => {
                self.play_pending = false;
                // Starting the player can take long; the wait for sound begins now.
                if result.is_ok()
                    && let Some(loading) = &mut self.loading
                {
                    loading.since = Instant::now();
                }
                self.poll_after = if result.is_ok() {
                    Instant::now() + Duration::from_millis(1200)
                } else {
                    Instant::now()
                };
                match result {
                    Ok(()) if std::mem::take(&mut self.volume_unsent) => {
                        let volume = self.handle(Message::CommitVolume);
                        Task::batch([volume, self.poll_soon()])
                    }
                    Ok(()) => self.poll_soon(),
                    Err(e) => {
                        self.loading = None;
                        self.set_playing(false);
                        self.notice = e;
                        self.poll_playback()
                    }
                }
            }
            Message::Login => {
                if self.busy {
                    return Task::none();
                }
                self.busy = true;
                self.modal = None;
                self.menu = None;
                self.notice = "Dokończ logowanie w otwartej karcie przeglądarki.".into();
                let id = backend::CLIENT_ID.into();
                Task::perform(backend::login(id), Message::Logged)
            }
            Message::Logged(r) => {
                self.busy = false;
                match r {
                    Ok(c) => {
                        self.clear_library();
                        self.mixes = mixes::load();
                        self.client = Some(c);
                        self.notice = "Konto Spotify połączone. Miłego słuchania!".into();
                        self.page = Page::Home;
                        self.animate_navigation();
                        self.refresh()
                    }
                    Err(e) => {
                        self.notice = e;
                        Task::none()
                    }
                }
            }
            Message::Restored(Some(client)) if self.client.is_none() && !self.busy => {
                self.restoring = false;
                self.clear_library();
                self.mixes = mixes::load();
                self.client = Some(client);
                let cover = self.restore_last();
                let warm = if self.player_wanted {
                    self.warm_up()
                } else {
                    Task::none()
                };
                Task::batch([cover, self.refresh(), warm])
            }
            Message::Restored(client) => {
                // A refused session is deleted while being restored.
                if client.is_none()
                    && self.restoring
                    && !backend::data_dir().join("session.bin").is_file()
                {
                    self.restoring = false;
                    return self.expire_session();
                }
                if client.is_none() && self.restoring {
                    self.notice = "Nie udało się przywrócić sesji Spotify. Połącz konto ponownie albo uruchom Sonvyr później.".into();
                }
                self.restoring = false;
                Task::none()
            }
            Message::Logout => {
                local_player::stop();
                self.player_wanted = false;
                self.resume_after_restart = false;
                resume::clear();
                mixes::clear();
                private::forget();
                session_store::clear();
                self.client = None;
                self.invalidate_playback();
                self.transport.reset();
                self.device_name.clear();
                self.user.clear();
                self.menu = None;
                self.modal = None;
                self.photo.clear();
                self.words = None;
                self.clear_library();
                self.page = Page::Home;
                self.notice = "Wylogowano z konta Spotify.".into();
                Task::none()
            }
            Message::Response(key, result) => self.response(key, result),
            Message::Play(i) => self.play(i),
            Message::PlayFirst => {
                if !self.signed_in() {
                    return self.ask_to_connect();
                }
                let context = |uri: String| Item {
                    uri,
                    ..Default::default()
                };
                let item = match &self.page {
                    Page::Playlist(id, _) => Some(context(format!("spotify:playlist:{id}"))),
                    Page::Album(id, _) => Some(context(format!("spotify:album:{id}"))),
                    Page::Artist(id, _) => Some(context(format!("spotify:artist:{id}"))),
                    Page::Liked => return self.handle(Message::PlayLiked),
                    _ => self.featured().or_else(|| self.recent.first()).cloned(),
                };
                match item {
                    Some(item) => self.play(item),
                    None => {
                        self.notice = "Nie ma jeszcze czego odtworzyć.".into();
                        Task::none()
                    }
                }
            }
            Message::PlayLiked => {
                if !self.signed_in() {
                    return self.ask_to_connect();
                }
                match self.saved.first().cloned() {
                    Some(first) => self.play_listed(first, true),
                    None => {
                        self.notice = "Nie masz jeszcze polubionych utworów.".into();
                        Task::none()
                    }
                }
            }
            Message::Space => {
                if self.modal.is_some() {
                    Task::none()
                } else {
                    self.handle(Message::Toggle)
                }
            }
            Message::Toggle => {
                if self.client.is_none() {
                    if self.restoring {
                        self.notice = "Jeszcze łączę się ze Spotify…".into();
                        return Task::none();
                    }
                    return self.ask_to_connect();
                }
                if self.play_pending {
                    return Task::none();
                }
                if self.detached && !self.playing && self.current.is_some() {
                    return self.resume_playback(false);
                }
                if self.current.is_none() && !self.playing {
                    if let Some(track) = self.recent.first().cloned() {
                        return self.play(track);
                    }
                    return self.handle(Message::OpenMenu(menu::Target::Devices));
                }
                self.invalidate_playback();
                self.loading = None;
                let command = self.transport.toggle(self.playing);
                self.set_playing(!self.playing);
                self.persist();
                if let Some((id, playing)) = command {
                    self.send_transport(id, playing)
                } else {
                    Task::none()
                }
            }
            Message::Next | Message::Previous => {
                let forward = matches!(msg, Message::Next);
                if !self.signed_in() {
                    return self.ask_to_connect();
                }
                if self.play_pending || self.transport.pending() {
                    return Task::none();
                }
                if self.detached {
                    self.notice = "Najpierw wznów odtwarzanie.".into();
                    return Task::none();
                }
                self.invalidate_playback();
                self.start_loading(None);
                self.command(
                    reqwest::Method::POST,
                    if forward {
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
                self.playback_anchor =
                    (self.playing && self.signed_in()).then(|| (Instant::now(), ms));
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
                if self.detached {
                    self.persist();
                    return Task::none();
                }
                self.command(
                    reqwest::Method::PUT,
                    &format!("/me/player/seek?position_ms={}", self.progress),
                    None,
                )
            }
            Message::CommitVolume => {
                self.volume_dragging = false;
                self.invalidate_playback();
                self.preferences.volume = self.volume;
                self.save_preferences();
                if self.detached || !self.signed_in() {
                    self.volume_unsent = true;
                    return Task::none();
                }
                self.command(
                    reqwest::Method::PUT,
                    &format!(
                        "/me/player/volume?volume_percent={}",
                        (self.volume * 100.0).round() as u32
                    ),
                    None,
                )
            }
            Message::Mute => {
                let level = if self.volume > 0.0 {
                    self.muted_volume = self.volume;
                    0.0
                } else {
                    self.muted_volume.max(0.1)
                };
                let _ = self.handle(Message::Volume(level));
                self.handle(Message::CommitVolume)
            }
            Message::Shuffle => {
                if !self.signed_in() {
                    return self.ask_to_connect();
                }
                self.invalidate_playback();
                self.shuffle = !self.shuffle;
                self.command(
                    reqwest::Method::PUT,
                    &format!("/me/player/shuffle?state={}", self.shuffle),
                    None,
                )
            }
            Message::Repeat => {
                let state = match self.repeat.as_str() {
                    "off" => "context",
                    "context" => "track",
                    _ => "off",
                };
                if !self.signed_in() {
                    return self.ask_to_connect();
                }
                self.invalidate_playback();
                self.repeat = state.into();
                self.command(
                    reqwest::Method::PUT,
                    &format!("/me/player/repeat?state={state}"),
                    None,
                )
            }
            Message::Like(item) => {
                self.menu = None;
                if !self.signed_in() {
                    return self.ask_to_connect();
                }
                let add = !self.liked.contains(&item.uri);
                self.set_liked(&item.uri, add);
                self.request(
                    &format!("like:{add}:{}", item.uri),
                    if add {
                        reqwest::Method::PUT
                    } else {
                        reqwest::Method::DELETE
                    },
                    format!("/me/library?uris={}", encode(&item.uri)),
                    None,
                )
            }
            Message::Dequeue(uri) => {
                self.menu = None;
                if let Some(n) = self
                    .queue
                    .iter()
                    .position(|item| item.queued && item.uri == uri)
                {
                    self.queue.remove(n);
                    self.skipped.push(uri);
                    self.notice = "Usunięto z kolejki.".into();
                }
                Task::none()
            }
            Message::Enqueue(uri) => {
                self.menu = None;
                self.skipped.retain(|skipped| *skipped != uri);
                if !self.signed_in() {
                    return self.ask_to_connect();
                }
                self.request(
                    "enqueued",
                    reqwest::Method::POST,
                    format!("/me/player/queue?uri={}", encode(&uri)),
                    None,
                )
            }
            Message::More(key) => match self.next_pages.get(key) {
                Some(path) => self.request(
                    &format!("{key}_more"),
                    reqwest::Method::GET,
                    path.clone(),
                    None,
                ),
                None => Task::none(),
            },
            Message::Show(modal) => {
                self.menu = None;
                if !self.signed_in() && matches!(modal, Modal::NewPlaylist | Modal::AddMix) {
                    return self.ask_to_connect();
                }
                match &modal {
                    Modal::DeviceName => {
                        self.device_name_input = self.preferences.device_name.clone();
                    }
                    Modal::NewPlaylist => self.playlist_name.clear(),
                    Modal::AddMix => self.mix_link.clear(),
                    _ => {}
                }
                self.open(modal);
                Task::none()
            }
            Message::Dismiss => {
                self.modal = None;
                self.menu = None;
                self.soloist_key.clear();
                Task::none()
            }
            Message::Escape => self.handle(Message::Dismiss),
            Message::OpenMenu(target) => {
                if target == menu::Target::Devices && !self.signed_in() {
                    return self.ask_to_connect();
                }
                let fetch = if target == menu::Target::Devices {
                    self.get("devices", "/me/player/devices")
                } else {
                    Task::none()
                };
                Self::replay(
                    &mut self.menu_anim,
                    130,
                    self.preferences.animations,
                    self.now,
                );
                self.menu = Some(menu::Menu {
                    target,
                    at: pointer(),
                    playlists: false,
                });
                fetch
            }
            Message::MenuPlaylists(open) => {
                if !self.signed_in() {
                    return self.ask_to_connect();
                }
                if let Some(menu) = &mut self.menu {
                    menu.playlists = open;
                }
                Task::none()
            }
            Message::RefreshDevices => self.get("devices", "/me/player/devices"),
            Message::Copy(link) => {
                self.menu = None;
                self.notice = "Skopiowano link.".into();
                iced::clipboard::write(link)
            }
            Message::Window(action) => {
                let Some(id) = self.window_id else {
                    return Task::none();
                };
                match action {
                    WindowAction::Drag => window::drag(id),
                    WindowAction::Minimize => window::minimize(id, true),
                    WindowAction::Maximize => window::toggle_maximize(id),
                    WindowAction::Close => {
                        self.persist();
                        window::close(id)
                    }
                    WindowAction::Resize(direction) => window::drag_resize(id, direction),
                }
            }
            Message::Opened(id) => {
                self.window_id = Some(id);
                window::run(id, native_handle).map(Message::Handle)
            }
            Message::Handle(handle) => {
                self.media = handle.and_then(media::Media::new);
                Task::none()
            }
            Message::Maximized(maximized) => {
                self.maximized = maximized;
                Task::none()
            }
            Message::Media(event) => self.media_event(event),
            Message::MixLink(link) => {
                self.mix_link = link;
                Task::none()
            }
            Message::AddMix => {
                let Some(id) = mixes::id_of_link(&self.mix_link) else {
                    self.notice = "To nie jest link do playlisty Spotify.".into();
                    return Task::none();
                };
                self.modal = None;
                self.fetch_mix(id, true)
            }
            Message::MixResolved(id, asked, result) => {
                self.mix_pending.remove(&id);
                if !self.signed_in() || (!asked && self.mixes.hidden.contains(&id)) {
                    return Task::none();
                }
                match result {
                    Ok(mix) => {
                        self.mixes.hidden.retain(|hidden| *hidden != id);
                        self.mixes.put(mix.clone());
                        mixes::save(&self.mixes);
                        let cover = self.fetch_art(std::slice::from_ref(&mix));
                        if asked {
                            Task::batch([cover, self.handle(Message::Go(menu::page_of(&mix)))])
                        } else {
                            cover
                        }
                    }
                    Err(error) => {
                        if asked {
                            self.notice = error;
                        }
                        Task::none()
                    }
                }
            }
            Message::RemoveMix(id) => {
                self.menu = None;
                self.mixes.remove(&id);
                mixes::save(&self.mixes);
                Task::none()
            }
            Message::SavedMixes(result) => {
                if !self.signed_in() {
                    return Task::none();
                }
                match result {
                    Ok(ids) => {
                        let new: Vec<String> = ids
                            .into_iter()
                            .filter(|id| {
                                !self.mixes.contains(id) && !self.mixes.hidden.contains(id)
                            })
                            .collect();
                        // New ones go to the front, so the last is asked first.
                        Task::batch(new.into_iter().rev().map(|id| self.fetch_mix(id, false)))
                    }
                    Err(error) => {
                        self.notice = format!("Playlisty od Spotify: {error}");
                        Task::none()
                    }
                }
            }
            Message::MixTracks(id, result) => {
                // The user may have moved on while the tracks were loading.
                if !matches!(&self.page, Page::Playlist(shown, _) if *shown == id) {
                    return Task::none();
                }
                match result {
                    Ok(tracks) => self.response("playlist".into(), Ok(tracks)),
                    Err(error) => {
                        self.detail_loading = false;
                        self.detail_note =
                            "Nie udało się pobrać listy utworów. Playlistę nadal można odtworzyć.";
                        self.notice = format!("Playlisty od Spotify: {error}");
                        Task::none()
                    }
                }
            }
            Message::PlaylistName(name) => {
                self.playlist_name = name;
                Task::none()
            }
            Message::CreatePlaylist => {
                let name = self.playlist_name.trim().to_owned();
                if name.is_empty() {
                    return Task::none();
                }
                self.modal = None;
                self.request(
                    "created",
                    reqwest::Method::POST,
                    "/me/playlists".into(),
                    Some(json!({"name":name,"public":false})),
                )
            }
            Message::AddTrack(playlist, uri) => {
                self.menu = None;
                self.request(
                    "added",
                    reqwest::Method::POST,
                    format!("/playlists/{playlist}/items"),
                    Some(json!({"uris":[uri]})),
                )
            }
            Message::Device(id) => {
                self.menu = None;
                // Keep the music going on the newly chosen device.
                if self.detached
                    && let Some(last) = self.last()
                    && let Some(client) = self.client.clone()
                {
                    self.detached = false;
                    self.play_pending = true;
                    self.start_loading(Some(last.item.uri.clone()));
                    self.resume_at = Some((last.item.uri.clone(), last.progress));
                    self.playing = true;
                    let body = last.request();
                    return Task::perform(
                        async move {
                            backend::api(
                                &client,
                                reqwest::Method::PUT,
                                &format!("/me/player/play?device_id={}", encode(&id)),
                                Some(body),
                            )
                            .await
                            .map(|_| ())
                        },
                        Message::PlaybackStarted,
                    );
                }
                let play = self.playing;
                self.invalidate_playback();
                self.command(
                    reqwest::Method::PUT,
                    "/me/player",
                    Some(json!({"device_ids":[id],"play":play})),
                )
            }
            Message::DeviceNameInput(name) => {
                self.device_name_input = name.chars().take(40).collect();
                Task::none()
            }
            Message::SaveDeviceName => {
                let name = self.device_name_input.trim();
                // The name is passed to the player as one argument.
                if name.is_empty() || name.starts_with('-') {
                    return Task::none();
                }
                let old = std::mem::replace(&mut self.preferences.device_name, name.into());
                self.modal = None;
                self.notice = "Zapisano nazwę urządzenia.".into();
                self.save_preferences();
                if old == self.preferences.device_name {
                    return Task::none();
                }
                self.restart_player(&old)
            }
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
                if self.soloist_busy || self.soloist_key.trim().is_empty() {
                    return Task::none();
                }
                self.soloist_busy = true;
                self.modal = None;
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
                self.notice = match result {
                    Ok(()) => "Gotowe. Uruchom Soloist i wybierz Sonvyr w Spotify Connect.".into(),
                    Err(e) => e,
                };
                Task::none()
            }
            Message::LocalStop => {
                local_player::stop();
                self.player_wanted = false;
                self.resume_after_restart = false;
                self.notice = "Zatrzymano Soloist.".into();
                Task::none()
            }
            Message::Local => {
                self.menu = None;
                if self.local_starting || self.soloist_busy {
                    return Task::none();
                }
                self.local_starting = true;
                self.notice = "Uruchamianie Soloist…".into();
                Task::perform(local_player::start(), Message::LocalReady)
            }
            Message::LocalReady(r) => {
                self.local_starting = false;
                let resume = std::mem::take(&mut self.resume_after_restart);
                let devices = self.get("devices", "/me/player/devices");
                match r {
                    Ok(()) => {
                        self.player_wanted = true;
                        if resume {
                            self.notice = "Wznawiam utwór…".into();
                            return Task::batch([devices, self.resume_playback(true)]);
                        }
                        self.notice = "Odtwarzacz Sonvyr działa.".into();
                        return Task::batch([devices, self.warm_up()]);
                    }
                    Err(e) => {
                        self.player_wanted = false;
                        self.notice = format!("Soloist — {e}");
                    }
                }
                devices
            }
            Message::HistoryTab(history) => {
                self.history_tab = history;
                Task::none()
            }
            Message::Panel => {
                self.panel_open = !self.panel_open;
                self.panel_anim.go_mut(self.panel_open, self.now);
                self.preferences.show_panel = self.panel_open;
                self.save_preferences();
                Task::none()
            }
            Message::Hover(key) => {
                if self.hover.as_ref() != Some(&key) {
                    Self::replay(
                        &mut self.hover_anim,
                        160,
                        self.preferences.animations,
                        self.now,
                    );
                    self.hover = Some(key);
                }
                Task::none()
            }
            Message::Unhover(key) => {
                if self.hover.as_ref() == Some(&key) {
                    self.hover = None;
                }
                Task::none()
            }
            Message::Resized(size) => {
                self.window = size;
                match self.window_id {
                    Some(id) => window::is_maximized(id).map(Message::Maximized),
                    None => Task::none(),
                }
            }
            Message::FocusSearch => iced::widget::operation::focus(SEARCH_ID),
            Message::Tick => {
                // Soloist can exit on its own, for example when its audio
                // device disappears. Bring it back, but not in a loop.
                if self.player_wanted
                    && !self.local_starting
                    && !self.soloist_busy
                    && self.player_restarted.elapsed() > Duration::from_secs(60)
                    && !local_player::running()
                {
                    self.player_restarted = Instant::now();
                    self.local_starting = true;
                    if self.device_name == self.preferences.device_name {
                        self.resume_after_restart = self.playing;
                        self.set_playing(false);
                        self.detached = true;
                    }
                    return Task::perform(local_player::restart(), Message::LocalReady);
                }
                // Tracks can be queued from a phone too.
                if self.panel_open && self.queue_at.elapsed() >= Duration::from_secs(5) {
                    self.queue_at = Instant::now();
                    return Task::batch([self.poll_playback(), self.fetch_queue(0)]);
                }
                self.poll_playback()
            }
            Message::Frame => {
                self.frame(Instant::now());
                Task::none()
            }
            Message::Outputs(outputs) => {
                self.outputs = outputs;
                Task::none()
            }
            Message::Art(url, pixels) => {
                self.art_pending.remove(&url);
                if let Some((width, height, pixels)) = pixels {
                    if self.art.len() >= 200
                        && let Some(old) = self
                            .art
                            .keys()
                            .find(|key| {
                                key.starts_with("https://")
                                    && self.current.as_ref().is_none_or(|item| item.art != **key)
                            })
                            .cloned()
                    {
                        self.art.remove(&old);
                    }
                    self.art
                        .insert(url, image::Handle::from_rgba(width, height, pixels));
                }
                Task::none()
            }
            Message::CheckUpdate => {
                self.notice = "Sprawdzanie aktualizacji…".into();
                Task::perform(updater::check(), |r| {
                    Message::UpdateChecked(r.map(|v| Some(v.unwrap_or_default())))
                })
            }
            Message::UpdateChecked(r) => {
                match r {
                    Ok(Some(v)) if v.is_empty() => {
                        self.update = None;
                        self.notice = "Masz najnowszą wersję Sonvyr.".into();
                    }
                    Ok(Some(v)) => {
                        self.notice = format!("Dostępna aktualizacja {v}.");
                        self.update = Some(v);
                    }
                    Ok(None) => self.update = None,
                    Err(e) => self.notice = e,
                }
                Task::none()
            }
            Message::Install => {
                self.notice = "Pobieranie i weryfikowanie aktualizacji…".into();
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

    fn frame(&mut self, now: Instant) {
        self.now = now;
        if self.animating() || (self.playing && self.preferences.animations) {
            self.phase = (self.phase + 0.16) % std::f32::consts::TAU;
        }
        if let Some((anchor, position)) = self.playback_anchor.filter(|_| !self.seek_dragging) {
            self.progress = position
                .saturating_add(now.duration_since(anchor).as_millis() as u64)
                .min(self.current.as_ref().map_or(0, |i| i.duration));
        }
        if self
            .loading
            .as_ref()
            .is_some_and(|loading| !self.play_pending && loading.since.elapsed() >= LOAD_LIMIT)
        {
            self.loading = None;
            self.playback_anchor = self.playing.then_some((now, self.progress));
        }
        if self.playing && self.saved_at.elapsed() >= Duration::from_secs(5) {
            self.persist();
        }
        if !self.notice.is_empty() && now >= self.notice_until {
            self.notice.clear();
        }
    }

    fn set_liked(&mut self, uri: &str, liked: bool) {
        if liked {
            self.liked.insert(uri.into());
            let known = self.saved.iter().any(|i| i.uri == uri);
            if !known
                && let Some(item) = self
                    .current
                    .iter()
                    .chain(&self.recent)
                    .chain(&self.results)
                    .chain(&self.playlist_tracks)
                    .find(|i| i.uri == uri)
                    .cloned()
            {
                self.saved.insert(0, item);
            }
        } else {
            self.liked.remove(uri);
            self.saved.retain(|i| i.uri != uri);
        }
    }

    fn play(&mut self, i: Item) -> Task<Message> {
        self.play_listed(i, self.page == Page::Liked)
    }

    /// `liked` continues through the liked songs after the chosen one.
    fn play_listed(&mut self, i: Item, liked: bool) -> Task<Message> {
        self.menu = None;
        if !self.signed_in() {
            return self.ask_to_connect();
        }
        if self.play_pending || self.transport.pending() {
            return Task::none();
        }
        let Some(client) = self.client.clone() else {
            return Task::none();
        };
        self.modal = None;
        self.invalidate_playback();
        self.start_loading(i.is_track().then(|| i.uri.clone()));
        if i.is_track() {
            self.current = Some(i.clone());
        }
        self.detached = false;
        self.progress = 0;
        self.playing = true;
        let in_page = self.playlist_tracks.iter().any(|t| t.uri == i.uri);
        let saved = self.saved.iter().position(|t| t.uri == i.uri);
        let body = if ["spotify:playlist:", "spotify:album:", "spotify:artist:"]
            .iter()
            .any(|context| i.uri.starts_with(context))
        {
            json!({"context_uri":i.uri})
        } else if liked && let Some(start) = saved {
            let uris: Vec<&str> = self.saved[start..]
                .iter()
                .take(100)
                .map(|t| t.uri.as_str())
                .collect();
            json!({"uris":uris})
        } else if let Page::Playlist(id, _) = &self.page
            && in_page
        {
            json!({"context_uri":format!("spotify:playlist:{id}"),"offset":{"uri":i.uri}})
        } else if let Page::Album(id, _) = &self.page
            && in_page
        {
            json!({"context_uri":format!("spotify:album:{id}"),"offset":{"uri":i.uri}})
        } else if i.album_uri.starts_with("spotify:album:") {
            json!({"context_uri":i.album_uri,"offset":{"uri":i.uri}})
        } else {
            json!({"uris":[i.uri]})
        };
        self.context = match body["context_uri"].as_str() {
            Some(context) => context.into(),
            None if liked => LIKED.into(),
            None => String::new(),
        };
        self.skipped.clear();
        self.resume_at = None;
        self.play_pending = true;
        self.notice.clear();
        let fallback = self.preferences.local_fallback;
        Task::perform(
            playback::start(client, body, fallback),
            Message::PlaybackStarted,
        )
    }

    fn media_event(&mut self, event: MediaControlEvent) -> Task<Message> {
        let duration = self.current.as_ref().map_or(0, |i| i.duration);
        let seek = |app: &mut Self, ms: u64| {
            if duration == 0 {
                return Task::none();
            }
            let fraction = ms.min(duration) as f32 / duration as f32;
            let _ = app.handle(Message::Seek(fraction));
            app.handle(Message::CommitSeek)
        };
        match event {
            MediaControlEvent::Toggle => self.handle(Message::Toggle),
            MediaControlEvent::Play if !self.playing => self.handle(Message::Toggle),
            MediaControlEvent::Pause | MediaControlEvent::Stop if self.playing => {
                self.handle(Message::Toggle)
            }
            MediaControlEvent::Next => self.handle(Message::Next),
            MediaControlEvent::Previous => self.handle(Message::Previous),
            MediaControlEvent::SetPosition(MediaPosition(position)) => {
                seek(self, position.as_millis() as u64)
            }
            MediaControlEvent::Seek(direction) => {
                let ms = match direction {
                    SeekDirection::Forward => self.progress.saturating_add(10_000),
                    SeekDirection::Backward => self.progress.saturating_sub(10_000),
                };
                seek(self, ms)
            }
            _ => Task::none(),
        }
    }

    /// Whether the shown track plays from this playlist, album or artist.
    fn plays(&self, uri: &str) -> bool {
        if self.current.is_none() || self.context.is_empty() {
            return false;
        }
        // Spotify also writes playlists as `spotify:user:…:playlist:…`.
        self.context == uri
            || uri
                .strip_prefix("spotify:playlist:")
                .is_some_and(|id| self.context.ends_with(&format!(":playlist:{id}")))
    }

    /// The playlist promoted on the home screen.
    fn featured(&self) -> Option<&Item> {
        self.playlists.first()
    }

    fn response(&mut self, key: String, result: Result<Value, String>) -> Task<Message> {
        if !self.signed_in() {
            return Task::none();
        }
        if let Some(rest) = key.strip_prefix("like:") {
            if let Err(error) = result
                && let Some((added, uri)) = rest.split_once(':')
            {
                self.set_liked(uri, added != "true");
                self.notice = error;
            }
            return Task::none();
        }
        if let Some(uris) = key.strip_prefix("contains:") {
            if let Ok(v) = result {
                for (n, uri) in uris.split(',').enumerate() {
                    match v[n].as_bool() {
                        Some(true) => {
                            self.liked.insert(uri.into());
                        }
                        Some(false) => {
                            self.liked.remove(uri);
                        }
                        None => {}
                    }
                }
            }
            return Task::none();
        }
        let v = match result {
            Ok(v) => v,
            Err(e) => {
                if key == "command" {
                    self.loading = None;
                }
                if key == "search" {
                    self.searching = false;
                }
                if matches!(key.as_str(), "playlist" | "album" | "artist") {
                    self.detail_loading = false;
                    self.detail_note = "Spotify nie udostępnia zawartości tej pozycji.";
                }
                // Warming up is only a head start; playing still works without it.
                if key == "warmed" {
                    return Task::none();
                }
                if key == "playback" {
                    self.sync_error = true;
                    self.playback_anchor = None;
                    self.poll_after = Instant::now() + Duration::from_secs(10);
                } else if key != "queue" {
                    self.notice = e;
                }
                return Task::none();
            }
        };
        let mut art_list = Vec::new();
        let mut tracks_shown = false;
        let discovered = if key == "recent" {
            let contexts = v["items"].as_array().into_iter().flatten();
            self.discover_mixes(contexts.filter_map(|item| item["context"]["uri"].as_str()))
        } else {
            Task::none()
        };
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
            "profile" => {
                self.user = string(&v, "display_name");
                self.photo = string(&v["images"][0], "url");
                art_list = vec![Item {
                    art: self.photo.clone(),
                    ..Default::default()
                }];
            }
            "saved" | "saved_more" => {
                art_list = items(&v);
                if key == "saved" {
                    self.saved.clear();
                }
                self.liked.extend(art_list.iter().map(|i| i.uri.clone()));
                self.saved.extend(art_list.clone());
            }
            "playlists" => {
                self.playlists = items(&v);
                art_list = self.playlists.clone();
            }
            "playlists_more" => {
                art_list = items(&v);
                self.playlists.extend(art_list.clone());
            }
            "albums" => {
                self.albums = items(&v);
                art_list = self.albums.clone();
            }
            "albums_more" => {
                art_list = items(&v);
                self.albums.extend(art_list.clone());
            }
            "recent" => {
                self.recent = items(&v);
                let mut seen = HashSet::new();
                self.recent.retain(|i| seen.insert(i.uri.clone()));
                art_list = self.recent.clone();
                tracks_shown = true;
                // Nothing saved from an earlier launch: offer Spotify's last track.
                if self.current.is_none()
                    && self.preferences.resume_last
                    && let Some(last) = self.recent.first()
                {
                    self.current = Some(last.clone());
                    self.progress = 0;
                    self.detached = true;
                }
            }
            "search" => {
                self.searching = false;
                self.results = if self.search_kind == "all" {
                    // Kept in this order; the page splits them into sections.
                    ["tracks", "artists", "albums", "playlists"]
                        .iter()
                        .flat_map(|kind| items(&v[*kind]))
                        .collect()
                } else {
                    items(&v[&search_plural])
                };
                art_list = self.results.clone();
                tracks_shown = true;
            }
            "playlist" | "album" | "artist" => {
                self.playlist_tracks = items(&v);
                // Album track listings carry no artwork or album of their own.
                if key == "album"
                    && let Page::Album(id, name) = &self.page
                {
                    let cover = self
                        .albums
                        .iter()
                        .chain(&self.results)
                        .chain(&self.recent)
                        .find(|i| i.id == *id || i.album_uri.ends_with(id.as_str()))
                        .map(|i| i.art.clone())
                        .unwrap_or_default();
                    for track in &mut self.playlist_tracks {
                        track.album = name.clone();
                        track.art = cover.clone();
                    }
                }
                art_list = self.playlist_tracks.clone();
                tracks_shown = true;
                self.detail_note = "Ta lista jest pusta.";
                self.detail_loading = false;
            }
            "playlist_more" | "album_more" | "artist_more" => {
                art_list = items(&v);
                self.playlist_tracks.extend(art_list.clone());
                tracks_shown = true;
            }
            "artist_info" => {
                let artist = parse_item(&v);
                if matches!(&self.page, Page::Artist(id, _) if *id == artist.id) {
                    self.artist_art = artist.art.clone();
                    art_list = vec![artist];
                }
            }
            "artist_top" => {
                if let Page::Artist(id, _) = &self.page {
                    self.artist_top = items(&v["tracks"])
                        .into_iter()
                        .filter(|track| track.artists.iter().any(|artist| artist.id == *id))
                        .collect();
                    art_list = self.artist_top.clone();
                    tracks_shown = true;
                }
            }
            "warmed" => return self.get("devices", "/me/player/devices"),
            "devices" => {
                self.devices = v["devices"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|d| Device {
                        name: string(d, "name"),
                        id: string(d, "id"),
                        kind: string(d, "type"),
                        active: d["is_active"].as_bool() == Some(true),
                    })
                    .collect();
            }
            "queue" => {
                self.queue = v["queue"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(parse_item)
                    .filter(|i| !i.uri.is_empty())
                    .collect();
                for uri in &self.skipped {
                    if let Some(n) = self.queue.iter().position(|item| item.uri == *uri) {
                        self.queue.remove(n);
                    }
                }
                art_list = self.queue.iter().take(10).cloned().collect();
            }
            "created" => {
                self.notice = "Playlista została utworzona.".into();
                self.playlist_name.clear();
                return self.get("playlists", "/me/playlists?limit=50");
            }
            "added" => self.notice = "Utwór został dodany do playlisty.".into(),
            "enqueued" => {
                self.notice = "Dodano do kolejki.".into();
                return self.fetch_queue(700);
            }
            "playback" => return self.apply_playback(&v),
            "command" => {
                self.invalidate_playback();
                return if self.loading.is_some() {
                    self.poll_soon()
                } else {
                    self.refresh_playback_soon()
                };
            }
            _ => {}
        }
        let liked = if tracks_shown {
            self.check_liked(&art_list)
        } else {
            Task::none()
        };
        // The sidebar lists every playlist, not only the first page.
        let rest = if base_key == "playlists" {
            self.handle(Message::More("playlists"))
        } else {
            Task::none()
        };
        Task::batch([self.fetch_art(&art_list), liked, rest, discovered])
    }

    fn apply_playback(&mut self, v: &Value) -> Task<Message> {
        self.sync_error = false;
        if let Some(loading) = &self.loading {
            if !loading.satisfied_by(v) && loading.since.elapsed() < LOAD_LIMIT {
                return self.poll_soon();
            }
            self.loading = None;
        }
        // Until the restored track is played again, a paused report about it, or
        // about one that never started, says less than what was saved.
        if self.detached
            && self.loading.is_none()
            && v["is_playing"].as_bool() != Some(true)
            && let Some(current) = &self.current
            && (v["item"]["uri"].as_str() == Some(current.uri.as_str())
                || v["progress_ms"].as_u64().unwrap_or(0) == 0)
        {
            self.set_playing(false);
            return Task::none();
        }
        // Nothing is loaded anywhere: keep showing the last track, paused.
        if v["item"].is_null() && v["is_playing"].as_bool() != Some(true) && self.current.is_some()
        {
            self.set_playing(false);
            self.detached = true;
            self.device_name.clear();
            self.device_kind.clear();
            return Task::none();
        }
        let old_uri = self.current.as_ref().map(|i| i.uri.clone());
        let was_playing = self.playing && self.playback_anchor.is_some();
        self.playing = v["is_playing"].as_bool().unwrap_or(false);
        let reported = v["progress_ms"].as_u64().unwrap_or(0);
        // The answer is a moment old: small differences must not move the bar back.
        let same = v["item"]["uri"].as_str() == old_uri.as_deref();
        if !(same && was_playing && self.playing && reported.abs_diff(self.progress) < 1500) {
            self.progress = reported;
        }
        self.playback_anchor = self.playing.then(|| (Instant::now(), self.progress));
        self.shuffle = v["shuffle_state"].as_bool().unwrap_or(false);
        self.repeat = string(v, "repeat_state");
        if self.repeat.is_empty() {
            self.repeat = "off".into();
        }
        self.device_name = string(&v["device"], "name");
        self.device_kind = string(&v["device"], "type");
        // Liked songs play as a plain list, which Spotify reports without a name.
        let context = string(&v["context"], "uri");
        if !(self.context == LIKED && (context.is_empty() || context.ends_with(":collection"))) {
            self.context = context;
        }
        self.detached = false;
        if let Some(vol) = v["device"]["volume_percent"].as_f64() {
            self.volume = vol as f32 / 100.0;
        }
        self.current = (!v["item"].is_null()).then(|| parse_item(&v["item"]));
        let art: Vec<Item> = self.current.iter().cloned().collect();
        let changed = old_uri != self.current.as_ref().map(|i| i.uri.clone());
        if changed || was_playing != self.playing {
            self.persist();
        }
        let follow = if changed {
            self.track_changed()
        } else {
            Task::none()
        };
        // A player that has only just started may begin the track from zero.
        let mut rewind = Task::none();
        if self.playing
            && let Some((uri, position)) = self.resume_at.take()
            && self.current.as_ref().is_some_and(|item| item.uri == uri)
            && self.progress + 5000 < position
        {
            self.invalidate_playback();
            self.progress = position;
            self.playback_anchor = Some((Instant::now(), position));
            rewind = self.command(
                reqwest::Method::PUT,
                &format!("/me/player/seek?position_ms={position}"),
                None,
            );
        }
        // A track removed from the queue has reached its turn.
        let skip = changed
            && self.playing
            && self
                .current
                .as_ref()
                .is_some_and(|item| self.skipped.contains(&item.uri));
        let skip = if skip {
            let uri = self.current.as_ref().map(|item| item.uri.clone());
            self.skipped.retain(|skipped| Some(skipped) != uri.as_ref());
            self.handle(Message::Next)
        } else {
            Task::none()
        };
        Task::batch([self.fetch_art(&art), follow, skip, rewind])
    }
}

fn encode(value: &str) -> String {
    url::form_urlencoded::byte_serialize(value.as_bytes()).collect()
}

/// Downloads and scales a cover away from the interface thread.
async fn download_art(url: String) -> (String, Option<(u32, u32, Vec<u8>)>) {
    let result = async {
        static LIMIT: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(6);
        let _permit = LIMIT.acquire().await.ok()?;
        static HTTP: std::sync::OnceLock<reqwest::Client> = std::sync::OnceLock::new();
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
        tokio::task::spawn_blocking(move || {
            let mut reader = ::image::ImageReader::new(std::io::Cursor::new(b))
                .with_guessed_format()
                .ok()?;
            let mut limits = ::image::Limits::default();
            limits.max_image_width = Some(4096);
            limits.max_image_height = Some(4096);
            limits.max_alloc = Some(64 * 1024 * 1024);
            reader.limits(limits);
            let decoded = reader.decode().ok()?.thumbnail(384, 384).into_rgba8();
            Some((decoded.width(), decoded.height(), decoded.into_raw()))
        })
        .await
        .ok()?
    }
    .await;
    (url, result)
}

impl Drop for App {
    fn drop(&mut self) {
        self.persist();
        self.preferences.volume = self.volume;
        let _ = backend::save_settings(&self.preferences);
        local_player::stop();
    }
}

#[cfg(test)]
mod tests;
