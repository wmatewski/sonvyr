//! The one dropdown menu of the app: track and collection actions (three dots
//! or right click), the account menu and the device picker.
use crate::{
    App, Message, Modal, Page, SettingsTab, icons,
    model::{Device, Item},
    theme,
};
use iced::{
    Element, Point,
    alignment::Vertical,
    widget::{Space, button, column, container, row, scrollable, text},
};
use std::time::Instant;

pub const WIDTH: f32 = 288.0;
const ROW: f32 = 36.0;
const DEVICE_ROW: f32 = 52.0;

#[derive(Debug, Clone, PartialEq)]
pub enum Target {
    Track(Item),
    /// A playlist, album or artist.
    Collection(Item),
    Account,
    Devices,
}

pub struct Menu {
    pub target: Target,
    pub at: Point,
    /// The second level listing playlists to add a track to.
    pub playlists: bool,
}

#[allow(clippy::large_enum_variant)] // A menu holds a handful of entries.
enum Entry {
    Title(String),
    Divider,
    Device(Device),
    Action {
        icon: &'static str,
        label: String,
        message: Message,
        checked: bool,
    },
}

fn action(icon: &'static str, label: impl Into<String>, message: Message) -> Entry {
    Entry::Action {
        icon,
        label: label.into(),
        message,
        checked: false,
    }
}

/// Where a playlist, album or artist opens.
pub fn page_of(item: &Item) -> Page {
    let id = item.id.clone();
    let name = item.name.clone();
    if item.uri.starts_with("spotify:artist:") {
        Page::Artist(id, name)
    } else if item.uri.starts_with("spotify:album:") {
        Page::Album(id, name)
    } else {
        Page::Playlist(id, name)
    }
}

impl App {
    fn entries(&self, menu: &Menu) -> Vec<Entry> {
        let mut list = Vec::new();
        match &menu.target {
            Target::Track(item) if menu.playlists => {
                list.push(action("back", "Wróć", Message::MenuPlaylists(false)));
                list.push(Entry::Divider);
                list.push(action(
                    "plus",
                    "Nowa playlista",
                    Message::Show(Modal::NewPlaylist),
                ));
                for playlist in &self.playlists {
                    list.push(action(
                        "library",
                        playlist.name.clone(),
                        Message::AddTrack(playlist.id.clone(), item.uri.clone()),
                    ));
                }
            }
            Target::Track(item) => {
                list.push(action("play", "Odtwórz", Message::Play(item.clone())));
                // Tracks that follow from the playlist itself cannot be taken out.
                let queued = self
                    .queue
                    .iter()
                    .any(|next| next.queued && next.uri == item.uri);
                list.push(if queued {
                    action(
                        "close",
                        "Usuń z kolejki",
                        Message::Dequeue(item.uri.clone()),
                    )
                } else {
                    action(
                        "queue",
                        "Dodaj do kolejki",
                        Message::Enqueue(item.uri.clone()),
                    )
                });
                list.push(Entry::Divider);
                let liked = self.liked.contains(&item.uri);
                list.push(action(
                    if liked { "heart_on" } else { "heart" },
                    if liked {
                        "Usuń z ulubionych"
                    } else {
                        "Dodaj do ulubionych"
                    },
                    Message::Like(item.clone()),
                ));
                list.push(action(
                    "plus",
                    "Dodaj do playlisty  ›",
                    Message::MenuPlaylists(true),
                ));
                list.push(Entry::Divider);
                if let Some(id) = item.album_uri.strip_prefix("spotify:album:") {
                    list.push(action(
                        "album",
                        "Przejdź do albumu",
                        Message::Go(Page::Album(id.into(), item.album.clone())),
                    ));
                }
                if !item.artist_id.is_empty() {
                    list.push(action(
                        "profile",
                        "Przejdź do wykonawcy",
                        Message::Go(Page::Artist(item.artist_id.clone(), item.artist.clone())),
                    ));
                }
                if let Some(link) = item.link() {
                    list.push(action("link", "Kopiuj link", Message::Copy(link)));
                }
            }
            Target::Collection(item) => {
                list.push(action("play", "Odtwórz", Message::Play(item.clone())));
                list.push(action("library", "Otwórz", Message::Go(page_of(item))));
                if let Some(link) = item.link() {
                    list.push(action("link", "Kopiuj link", Message::Copy(link)));
                }
                if self.mixes.contains(&item.id) {
                    list.push(action(
                        "close",
                        "Usuń z „Od Spotify”",
                        Message::RemoveMix(item.id.clone()),
                    ));
                }
            }
            Target::Account => {
                list.push(Entry::Title(if self.user.is_empty() {
                    "Gość".into()
                } else {
                    self.user.clone()
                }));
                list.push(action(
                    "settings",
                    "Ustawienia",
                    Message::Go(Page::Settings),
                ));
                list.push(action(
                    "repeat",
                    "Sprawdź aktualizacje",
                    Message::OpenSettings(SettingsTab::About),
                ));
                list.push(Entry::Divider);
                list.push(if self.signed_in() {
                    action("logout", "Wyloguj", Message::Logout)
                } else {
                    action("profile", "Połącz Spotify", Message::Show(Modal::Connect))
                });
            }
            Target::Devices => {
                list.push(Entry::Title("Wybierz urządzenie".into()));
                if self.devices.is_empty() {
                    list.push(Entry::Title("Brak dostępnych urządzeń".into()));
                }
                // The device that is playing comes first.
                let mut devices: Vec<&Device> =
                    self.devices.iter().filter(|d| !d.id.is_empty()).collect();
                devices.sort_by_key(|d| !d.active);
                list.extend(devices.into_iter().cloned().map(Entry::Device));
                list.push(Entry::Divider);
                list.push(action(
                    "",
                    "Uruchom odtwarzacz na tym komputerze",
                    Message::Local,
                ));
                list.push(action("", "Odśwież listę", Message::RefreshDevices));
            }
        }
        list
    }

    /// Size the menu will take, so that it can be kept inside the window.
    pub(crate) fn menu_height(&self, menu: &Menu) -> f32 {
        let content: f32 = self
            .entries(menu)
            .iter()
            .map(|entry| match entry {
                Entry::Divider => 9.0,
                Entry::Title(_) => 30.0,
                Entry::Action { .. } => ROW,
                Entry::Device(_) => DEVICE_ROW,
            })
            .sum();
        (content + 14.0).min(460.0)
    }

    pub(crate) fn dropdown<'a>(&'a self, menu: &'a Menu) -> Element<'a, Message> {
        let accent = self.accent();
        let mut list = column![];
        for entry in self.entries(menu) {
            list = list.push(match entry {
                Entry::Title(label) => Element::from(
                    container(
                        text(label)
                            .size(12)
                            .font(theme::semibold())
                            .color(theme::MUTED)
                            .wrapping(text::Wrapping::None),
                    )
                    .height(30)
                    .padding([0, 10])
                    .align_y(Vertical::Center)
                    .clip(true),
                ),
                Entry::Divider => container(
                    container(Space::new().width(iced::Fill).height(1))
                        .style(|_| theme::fill(theme::LINE.into(), Default::default())),
                )
                .padding([4, 6])
                .into(),
                Entry::Device(device) => {
                    let (color, name_color) = if device.active {
                        (accent, accent)
                    } else {
                        (theme::SOFT, theme::TEXT)
                    };
                    let note = if device.active {
                        format!("{} · teraz gra", device.label())
                    } else {
                        device.label().to_string()
                    };
                    let mut content = row![
                        icons::element(device.icon(), &theme::hex(color), 24.0),
                        column![
                            container(
                                text(device.name.clone())
                                    .size(13)
                                    .font(theme::semibold())
                                    .color(name_color)
                                    .wrapping(text::Wrapping::None)
                            )
                            .width(iced::Fill)
                            .clip(true),
                            text(note).size(11).color(theme::MUTED)
                        ]
                        .width(iced::Fill)
                    ]
                    .spacing(13)
                    .align_y(Vertical::Center);
                    if device.active {
                        content = content.push(icons::element("check", &theme::hex(accent), 16.0));
                    }
                    button(content)
                        .width(iced::Fill)
                        .height(DEVICE_ROW)
                        .padding([8, 10])
                        .style(theme::ghost(8.0))
                        .on_press(Message::Device(device.id))
                        .into()
                }
                Entry::Action {
                    icon,
                    label,
                    message,
                    checked,
                } => {
                    let color = if checked || icon == "heart_on" {
                        accent
                    } else {
                        theme::SOFT
                    };
                    let mut content = row![].spacing(11).align_y(Vertical::Center);
                    if !icon.is_empty() {
                        content = content.push(icons::element(icon, &theme::hex(color), 16.0));
                    }
                    content = content.push(
                        container(text(label).size(13).wrapping(text::Wrapping::None))
                            .width(iced::Fill)
                            .clip(true),
                    );
                    if checked {
                        content = content.push(icons::element("check", &theme::hex(accent), 15.0));
                    }
                    button(content)
                        .width(iced::Fill)
                        .height(ROW)
                        .padding([8, 10])
                        .style(theme::ghost(8.0))
                        .on_press(message)
                        .into()
                }
            });
        }
        container(scrollable(list).style(theme::scroll))
            .width(WIDTH)
            .max_height(self.menu_height(menu))
            .padding(7)
            .style(|_| theme::raised(10.0))
            .into()
    }

    /// How far the menu has opened, from 0 to 1.
    pub(crate) fn menu_progress(&self, now: Instant) -> f32 {
        self.menu_anim.interpolate(0.0, 1.0, now)
    }
}
