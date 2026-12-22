//! The one dropdown menu of the app: track and collection actions (three dots
//! or right click), the account menu and the device picker.
use crate::{App, Message, Modal, Page, SettingsTab, icons, model::Item, theme};
use iced::{
    Element, Point,
    alignment::Vertical,
    widget::{Space, button, column, container, row, scrollable, text},
};
use std::time::Instant;

pub const WIDTH: f32 = 252.0;
const ROW: f32 = 36.0;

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
                list.push(action(
                    "queue",
                    "Dodaj do kolejki",
                    Message::Enqueue(item.uri.clone()),
                ));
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
                    Message::OpenSettings(SettingsTab::Updates),
                ));
                list.push(Entry::Divider);
                list.push(if self.signed_in() {
                    action("logout", "Wyloguj", Message::Logout)
                } else {
                    action("profile", "Połącz Spotify", Message::Show(Modal::Connect))
                });
            }
            Target::Devices => {
                list.push(Entry::Title("Spotify Connect".into()));
                if self.devices.is_empty() {
                    list.push(Entry::Title("Brak urządzeń".into()));
                }
                for device in self.devices.iter().filter(|d| !d.id.is_empty()) {
                    list.push(Entry::Action {
                        icon: "devices",
                        label: device.name.clone(),
                        message: Message::Device(device.id.clone()),
                        checked: device.name == self.device_name,
                    });
                }
                list.push(Entry::Divider);
                list.push(action("play", "Uruchom Sonvyr Desktop", Message::Local));
                list.push(action("repeat", "Odśwież listę", Message::RefreshDevices));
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
            })
            .sum();
        (content + 14.0).min(420.0)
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
                    let mut content = row![
                        icons::element(icon, &theme::hex(color), 16.0),
                        container(text(label).size(13).wrapping(text::Wrapping::None))
                            .width(iced::Fill)
                            .clip(true)
                    ]
                    .spacing(11)
                    .align_y(Vertical::Center);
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
            .style(|_| theme::raised(14.0))
            .into()
    }

    /// How far the menu has opened, from 0 to 1.
    pub(crate) fn menu_progress(&self, now: Instant) -> f32 {
        self.menu_anim.interpolate(0.0, 1.0, now)
    }
}
