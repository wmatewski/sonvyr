//! The window: title bar, library sidebar, content, now-playing column and
//! player bar, laid out like the official Spotify desktop client.
use crate::{
    App, Filter, MAIN_ID, Message, Modal, Page, Pref, SEARCH_ID, SettingsTab, WindowAction,
    backend, icons, local_player,
    menu::{self, Target, page_of},
    model::{Device, Item},
    theme::{self, rgba},
};
use iced::{
    Color, ContentFit, Element, Length, Padding, Point, Radians,
    alignment::{Horizontal, Vertical},
    font::Weight,
    mouse,
    widget::{
        Column, Space, button, column, container, image, mouse_area, opaque, pick_list, row,
        scrollable, slider, stack, text, text_input,
    },
    window::Direction,
};

type View<'a> = Element<'a, Message>;

const FILL: Length = Length::Fill;
const TOPBAR: f32 = 56.0;
const FOOTER: f32 = 90.0;
const GAP: f32 = 8.0;
/// Size of a lyrics line, and the height of the note above the first one.
const LYRIC: f32 = 26.0;
const LYRICS_HEAD: f32 = 32.0;
const DIM: Color = rgba(185, 193, 211, 255);

/// Column sizes for the current window.
#[derive(Clone, Copy)]
struct Metrics {
    width: f32,
    height: f32,
    side: f32,
    /// Current width of the now-playing column; it slides open and shut.
    right: f32,
}

impl Metrics {
    /// The sidebar shows only icons in narrow windows.
    fn rail(self) -> bool {
        self.width <= 1100.0
    }
    /// Width available to a page inside the main panel.
    fn content(self) -> f32 {
        let right = if self.right > 0.0 {
            self.right + GAP
        } else {
            0.0
        };
        (self.width - self.side - right - 3.0 * GAP - 40.0).max(320.0)
    }
}

/// Emulates CSS letter spacing with hair spaces.
fn spaced(value: &str) -> String {
    let mut out = String::new();
    for c in value.chars() {
        if !out.is_empty() {
            out.push('\u{200A}');
        }
        out.push(c);
    }
    out
}

fn blend(from: Color, to: Color, t: f32) -> Color {
    let mix = |a: f32, b: f32| a + (b - a) * t;
    Color {
        r: mix(from.r, to.r),
        g: mix(from.g, to.g),
        b: mix(from.b, to.b),
        a: mix(from.a, to.a),
    }
}

fn label<'a>(value: impl text::IntoFragment<'a>, size: f32, color: Color) -> text::Text<'a> {
    text(value).size(size).color(color)
}

fn strong<'a>(
    value: impl text::IntoFragment<'a>,
    size: f32,
    weight: Weight,
    color: Color,
) -> text::Text<'a> {
    text(value)
        .size(size)
        .color(color)
        .font(theme::font(weight))
}

/// One line of text clipped to its cell.
fn line<'a>(value: &'a str, size: f32, color: Color) -> container::Container<'a, Message> {
    container(label(value, size, color).wrapping(text::Wrapping::None))
        .width(FILL)
        .clip(true)
}

fn title<'a>(value: &'a str, size: f32, color: Color) -> container::Container<'a, Message> {
    container(strong(value, size, Weight::Semibold, color).wrapping(text::Wrapping::None))
        .width(FILL)
        .clip(true)
}

fn divider<'a>() -> View<'a> {
    container(Space::new().width(FILL).height(1))
        .style(|_| theme::fill(theme::LINE.into(), Default::default()))
        .into()
}

fn icon_button<'a>(icon: &str, color: Color, size: f32, box_size: f32, on: Message) -> View<'a> {
    button(
        container(icons::element(icon, &theme::hex(color), size))
            .center_x(FILL)
            .center_y(FILL),
    )
    .width(box_size)
    .height(box_size)
    .padding(0)
    .style(theme::ghost(box_size / 2.0))
    .on_press(on)
    .into()
}

fn primary_button<'a>(value: &'a str, accent: Color, on: Option<Message>) -> View<'a> {
    button(text(value).size(12).font(theme::semibold()))
        .padding([10, 20])
        .style(theme::primary(accent, 24.0))
        .on_press_maybe(on)
        .into()
}

fn secondary_button<'a>(value: &'a str, on: Option<Message>) -> View<'a> {
    button(text(value).size(11).font(theme::font(Weight::Medium)))
        .padding([9, 15])
        .style(theme::secondary(16.0))
        .on_press_maybe(on)
        .into()
}

fn chip<'a>(value: &'a str, active: bool, on: Message) -> View<'a> {
    button(text(value).size(12).font(theme::font(Weight::Medium)))
        .padding([6, 13])
        .style(theme::chip(active, theme::TEXT))
        .on_press(on)
        .into()
}

fn heading<'a>(value: &'a str) -> text::Text<'a> {
    strong(value, 21.0, Weight::Bold, theme::TEXT)
}

impl App {
    fn metrics(&self) -> Metrics {
        let width = self.window.width.max(900.0);
        let side = if width <= 1100.0 {
            76.0
        } else if width >= 1500.0 {
            300.0
        } else {
            240.0
        };
        let full = if width >= 1450.0 { 320.0 } else { 280.0 };
        let shown = if width >= 1000.0 {
            self.panel_anim.interpolate(0.0, full, self.now)
        } else {
            0.0
        };
        Metrics {
            width,
            height: self.window.height,
            side,
            right: shown.floor(),
        }
    }

    pub(crate) fn view(&self) -> View<'_> {
        let m = self.metrics();
        let mut columns = row![self.sidebar(m), self.main_panel(m)]
            .spacing(GAP)
            .height(FILL);
        if m.right > 1.0 {
            columns = columns.push(self.right_panel(m));
        }
        let shell = column![
            self.topbar(m),
            container(columns).padding([0.0, GAP]),
            self.footer(m)
        ];

        let background: View<'_> = match &self.backdrop {
            Some(handle) => image(handle.clone())
                .width(FILL)
                .height(FILL)
                .content_fit(ContentFit::Cover)
                .into(),
            None => Space::new().width(FILL).height(FILL).into(),
        };
        let base = container(background)
            .width(FILL)
            .height(FILL)
            .style(|_| theme::fill(theme::palette().base.into(), Default::default()));
        let mut layers = stack![base, shell].width(FILL).height(FILL);

        if let Some(modal) = &self.modal {
            let t = self.modal_anim.interpolate(0.0, 1.0, self.now);
            layers = layers.push(opaque(
                mouse_area(
                    container(opaque(self.dialog(modal)))
                        .center_x(FILL)
                        .center_y(FILL)
                        .padding(Padding {
                            top: 24.0 * (1.0 - t),
                            ..Padding::ZERO
                        })
                        .style(move |_| {
                            theme::fill(
                                rgba(6, 10, 26, (170.0 * t) as u8).into(),
                                Default::default(),
                            )
                        }),
                )
                .on_press(Message::Dismiss),
            ));
        }
        if let Some(menu) = &self.menu {
            layers = layers.push(
                mouse_area(Space::new().width(FILL).height(FILL))
                    .on_press(Message::Dismiss)
                    .on_right_press(Message::Dismiss),
            );
            let height = self.menu_height(menu);
            let x = menu.at.x.min(m.width - menu::WIDTH - 8.0).max(8.0);
            // Open upwards when there is no room below the pointer.
            let y = if menu.at.y + height + 8.0 > m.height {
                (menu.at.y - height).max(8.0)
            } else {
                menu.at.y
            };
            let t = self.menu_progress(self.now);
            layers = layers.push(
                container(opaque(self.dropdown(menu)))
                    .width(FILL)
                    .height(FILL)
                    .padding(Padding {
                        top: (y - 8.0 * (1.0 - t)).max(0.0),
                        left: x,
                        ..Padding::ZERO
                    }),
            );
        }
        if !self.notice.is_empty() {
            let t = self.toast_anim.interpolate(0.0, 1.0, self.now);
            layers = layers.push(
                container(
                    container(label(self.notice.as_str(), 13.0, theme::INK))
                        .padding([11, 18])
                        .max_width(m.width * 0.6)
                        .style(|_| {
                            theme::fill(
                                rgba(236, 230, 250, 250).into(),
                                theme::border(theme::CLEAR, 10.0),
                            )
                        }),
                )
                .width(FILL)
                .height(FILL)
                .align_x(Horizontal::Center)
                .align_y(Vertical::Bottom)
                .padding(Padding {
                    bottom: FOOTER + 14.0 * t,
                    ..Padding::ZERO
                }),
            );
        }
        if !self.maximized {
            for (direction, width, height, x, y) in edges() {
                let pointer = match direction {
                    Direction::North | Direction::South => mouse::Interaction::ResizingVertically,
                    Direction::East | Direction::West => mouse::Interaction::ResizingHorizontally,
                    Direction::NorthEast | Direction::SouthWest => {
                        mouse::Interaction::ResizingDiagonallyUp
                    }
                    _ => mouse::Interaction::ResizingDiagonallyDown,
                };
                layers = layers.push(
                    container(
                        mouse_area(Space::new().width(width).height(height))
                            .on_press(Message::Window(WindowAction::Resize(direction)))
                            .interaction(pointer),
                    )
                    .width(FILL)
                    .height(FILL)
                    .align_x(x)
                    .align_y(y),
                );
            }
        }
        layers.into()
    }

    fn topbar(&self, m: Metrics) -> View<'_> {
        let brand = row![
            icons::element("mark", "#e6dcff", 24.0),
            strong(
                if m.rail() {
                    String::new()
                } else {
                    spaced("SONVYR").replace('\u{200A}', "\u{2009}")
                },
                14.0,
                Weight::Semibold,
                theme::TEXT
            )
        ]
        .spacing(9)
        .align_y(Vertical::Center);
        let back: View<'_> = if self.history.is_empty() {
            container(icons::element("back", "#5d6480", 18.0))
                .center_x(32)
                .center_y(32)
                .into()
        } else {
            icon_button("back", theme::TEXT, 18.0, 32.0, Message::Back)
        };
        let home = button(
            container(icons::element(
                "home",
                if self.page == Page::Home {
                    "#ffffff"
                } else {
                    "#b9bfd2"
                },
                20.0,
            ))
            .center_x(FILL)
            .center_y(FILL),
        )
        .width(40)
        .height(40)
        .padding(0)
        .style(theme::secondary(20.0))
        .on_press(Message::Go(Page::Home));
        let search = container(
            row![
                icons::element("search", "#d5d9e7", 17.0),
                text_input("Czego chcesz posłuchać?", &self.query)
                    .id(SEARCH_ID)
                    .on_input(Message::Query)
                    .on_submit(Message::Search)
                    .size(13)
                    .padding(0)
                    .style(theme::search)
            ]
            .spacing(10)
            .align_y(Vertical::Center),
        )
        .padding([0, 15])
        .height(40)
        .align_y(Vertical::Center)
        .width((m.width * 0.28).clamp(240.0, 440.0))
        .style(|_| {
            theme::fill(
                rgba(255, 255, 255, 24).into(),
                theme::border(theme::CLEAR, 20.0),
            )
        });
        let caption = |icon: &str, action: WindowAction, danger: bool| -> View<'_> {
            button(
                container(icons::element(icon, "#eef0fb", 15.0))
                    .center_x(FILL)
                    .center_y(FILL),
            )
            .width(42)
            .height(32)
            .padding(0)
            .style(theme::caption(danger))
            .on_press(Message::Window(action))
            .into()
        };
        let account = button(self.avatar(32.0))
            .padding(0)
            .style(theme::ghost(16.0))
            .on_press(Message::OpenMenu(Target::Account));
        let side = 250.0_f32.min(m.width * 0.24);
        let bar = row![
            container(row![brand, back].spacing(14).align_y(Vertical::Center)).width(side),
            Space::new().width(FILL),
            home,
            search,
            Space::new().width(FILL),
            container(
                row![
                    account,
                    Space::new().width(10),
                    caption("minimize", WindowAction::Minimize, false),
                    caption(
                        if self.maximized {
                            "restore"
                        } else {
                            "maximize"
                        },
                        WindowAction::Maximize,
                        false
                    ),
                    caption("close", WindowAction::Close, true),
                ]
                .spacing(2)
                .align_y(Vertical::Center)
            )
            .width(side)
            .align_x(Horizontal::Right),
        ]
        .spacing(GAP)
        .align_y(Vertical::Center);
        mouse_area(
            container(bar)
                .padding(Padding {
                    left: 18.0,
                    right: 6.0,
                    ..Padding::ZERO
                })
                .width(FILL)
                .height(TOPBAR)
                .align_y(Vertical::Center),
        )
        .on_press(Message::Window(WindowAction::Drag))
        .on_double_click(Message::Window(WindowAction::Maximize))
        .into()
    }

    /// Highlights a widget on hover and opens its menu on right click.
    fn interactive<'a>(
        &'a self,
        key: String,
        target: Option<Target>,
        content: impl Into<View<'a>>,
    ) -> View<'a> {
        let mut area = mouse_area(content)
            .on_enter(Message::Hover(key.clone()))
            .on_exit(Message::Unhover(key));
        if let Some(target) = target {
            area = area.on_right_press(Message::OpenMenu(target));
        }
        area.into()
    }

    /// 0..1 while `key` is under the pointer.
    fn hover_of(&self, key: &str) -> f32 {
        if self.hover.as_deref() == Some(key) {
            self.hover_anim.interpolate(0.0, 1.0, self.now)
        } else {
            0.0
        }
    }

    fn sidebar(&self, m: Metrics) -> View<'_> {
        let rail = m.rail();
        let nav = |icon: &str, value: &'static str, page: Page| -> View<'_> {
            let active = self.page == page;
            let color = if active { "#ffffff" } else { "#b9bfd2" };
            let mut content = row![icons::element(icon, color, 21.0)]
                .spacing(14)
                .align_y(Vertical::Center);
            if !rail {
                content = content.push(strong(
                    value,
                    13.0,
                    Weight::Semibold,
                    if active { Color::WHITE } else { DIM },
                ));
            }
            button(content)
                .width(FILL)
                .padding(if rail { [11, 19] } else { [10, 14] })
                .style(theme::row_button(active, 8.0))
                .on_press(Message::Go(page))
                .into()
        };
        let links = column![
            nav("library", "Twoja biblioteka", Page::Library),
            nav("heart", "Polubione utwory", Page::Liked),
            nav("clock", "Ostatnio grane", Page::Recent),
        ]
        .spacing(2);
        let mut top = column![links].spacing(8).padding([8, 6]);
        if !rail && self.signed_in() {
            top = top.push(
                row![
                    chip(
                        "Playlisty",
                        self.filter == Filter::Playlists,
                        Message::LibraryFilter(if self.filter == Filter::Playlists {
                            Filter::All
                        } else {
                            Filter::Playlists
                        })
                    ),
                    chip(
                        "Albumy",
                        self.filter == Filter::Albums,
                        Message::LibraryFilter(if self.filter == Filter::Albums {
                            Filter::All
                        } else {
                            Filter::Albums
                        })
                    ),
                    Space::new().width(FILL),
                    button(text("+").size(20).width(FILL).height(FILL).center())
                        .width(30)
                        .height(30)
                        .padding(0)
                        .style(theme::ghost(15.0))
                        .on_press(Message::Show(Modal::NewPlaylist)),
                ]
                .spacing(6)
                .padding([0, 6])
                .align_y(Vertical::Center),
            );
        }
        let mut entries = column![].spacing(2).padding([0, 6]);
        for item in self.shelf() {
            entries = entries.push(self.shelf_row(item, rail));
        }
        let mut bottom = column![nav("settings", "Ustawienia", Page::Settings)].spacing(6);
        if self.update.is_some() {
            bottom = bottom.push(nav_update(rail));
        }
        if !rail {
            bottom = bottom.push(
                container(label(
                    format!(
                        "{} · {}",
                        if self.signed_in() {
                            "Spotify połączone"
                        } else {
                            "Niepołączone"
                        },
                        env!("CARGO_PKG_VERSION")
                    ),
                    10.0,
                    theme::MUTED,
                ))
                .padding([0, 14]),
            );
        }
        container(column![
            top,
            scrollable(entries)
                .height(FILL)
                .direction(thin_bar())
                .style(theme::scroll),
            container(bottom).padding([8, 6]),
        ])
        .width(m.side)
        .height(FILL)
        .clip(true)
        .style(|_| theme::panel(12.0))
        .into()
    }

    /// Playlists and saved albums, narrowed by the library filter.
    fn shelf(&self) -> impl Iterator<Item = &Item> {
        let playlists = matches!(
            self.filter,
            Filter::All | Filter::Playlists | Filter::Artists
        );
        let albums = matches!(self.filter, Filter::All | Filter::Albums | Filter::Artists);
        self.playlists
            .iter()
            .chain(self.own_mixes())
            .filter(move |_| playlists)
            .chain(self.albums.iter().filter(move |_| albums))
    }

    /// Spotify's playlists that are not already among the account's own.
    fn own_mixes(&self) -> impl Iterator<Item = &Item> {
        self.mixes
            .list
            .iter()
            .filter(|mix| !self.playlists.iter().any(|known| known.id == mix.id))
    }

    fn shelf_row<'a>(&'a self, item: &'a Item, rail: bool) -> View<'a> {
        let page = page_of(item);
        let active = self.page == page;
        let mut content = row![self.artwork(item, 44.0, 6.0)]
            .spacing(11)
            .align_y(Vertical::Center);
        if !rail {
            let kind = if item.uri.starts_with("spotify:album:") {
                "Album"
            } else {
                "Playlista"
            };
            let note = if item.subtitle.is_empty() {
                kind.to_string()
            } else {
                format!("{kind} · {}", item.subtitle)
            };
            content = content.push(
                column![
                    line(
                        &item.name,
                        13.0,
                        if active { self.accent() } else { theme::TEXT }
                    ),
                    container(label(note, 11.0, theme::MUTED).wrapping(text::Wrapping::None))
                        .width(FILL)
                        .clip(true)
                ]
                .spacing(1)
                .width(FILL),
            );
        }
        if !rail && self.playing && self.plays(&item.uri) {
            content = content.push(icons::element("volume", &theme::hex(self.accent()), 15.0));
        }
        self.interactive(
            format!("shelf:{}", item.uri),
            Some(Target::Collection(item.clone())),
            button(content)
                .width(FILL)
                .padding(if rail { [5, 10] } else { [5, 7] })
                .style(theme::row_button(active, 8.0))
                .on_press(Message::Go(page)),
        )
    }

    fn first_name(&self) -> &str {
        self.user.split_whitespace().next().unwrap_or("")
    }

    fn avatar<'a>(&'a self, size: f32) -> View<'a> {
        if let Some(photo) = self.art.get(&self.photo) {
            return image(photo.clone())
                .width(size)
                .height(size)
                .content_fit(ContentFit::Cover)
                .border_radius(size / 2.0)
                .into();
        }
        let initial = self
            .first_name()
            .chars()
            .next()
            .map_or_else(|| "S".to_string(), |c| c.to_uppercase().to_string());
        container(strong(initial, 12.0, Weight::Semibold, Color::WHITE))
            .center_x(size)
            .center_y(size)
            .style(move |_| {
                theme::fill(
                    theme::gradient(
                        160.0,
                        &[
                            (0.0, rgba(154, 126, 196, 255)),
                            (1.0, rgba(78, 62, 110, 255)),
                        ],
                    ),
                    theme::border(rgba(238, 227, 255, 112), size / 2.0),
                )
            })
            .into()
    }

    fn main_panel(&self, m: Metrics) -> View<'_> {
        let page = match &self.page {
            Page::Home => self.home(m),
            Page::Search => self.search_page(m),
            Page::Library => self.library(m),
            Page::Liked => self.liked_page(m),
            Page::Recent => self.recent_page(m),
            Page::Settings => self.settings(m),
            Page::Playlist(id, name) | Page::Album(id, name) => self.detail_page(m, id, name),
            Page::Artist(id, name) => self.artist_page(m, id, name),
            Page::Lyrics => self.lyrics_page(m),
        };
        let t = self.page_anim.interpolate(0.0, 1.0, self.now);
        let content = scrollable(container(page).width(FILL).padding(Padding {
            top: 18.0 + 16.0 * (1.0 - t),
            right: 20.0,
            bottom: 24.0,
            left: 20.0,
        }))
        .id(MAIN_ID)
        .on_scroll(|viewport| Message::Scrolled(viewport.absolute_offset().y))
        .width(FILL)
        .height(FILL)
        .direction(thin_bar())
        .style(theme::scroll);
        // A veil in the colour of the panel fades the new page in.
        let mut layers = stack![content].width(FILL).height(FILL);
        if t < 1.0 {
            layers = layers.push(
                container(Space::new().width(FILL).height(FILL))
                    .width(FILL)
                    .height(FILL)
                    .style(move |_| {
                        theme::fill(
                            Color {
                                a: 0.96 * (1.0 - t),
                                ..theme::palette().panel
                            }
                            .into(),
                            theme::border(theme::CLEAR, 12.0),
                        )
                    }),
            );
        }
        if self.lyrics_adrift() {
            layers = layers.push(
                container(
                    button(strong("Synchronizuj", 13.0, Weight::Bold, theme::INK))
                        .padding([10, 22])
                        .style(theme::primary(theme::TEXT, 24.0))
                        .on_press(Message::SyncLyrics),
                )
                .width(FILL)
                .height(FILL)
                .align_x(Horizontal::Center)
                .align_y(Vertical::Bottom)
                .padding(Padding {
                    bottom: 20.0,
                    ..Padding::ZERO
                }),
            );
        }
        container(layers)
            .padding(1)
            .width(FILL)
            .height(FILL)
            .clip(true)
            .style(|_| theme::panel(12.0))
            .into()
    }

    /// The artists of a track or album, each opening their profile.
    fn artists<'a>(&'a self, item: &'a Item, size: f32, color: Color) -> View<'a> {
        if item.artists.is_empty() {
            return line(&item.subtitle, size, color).into();
        }
        let mut names = row![].align_y(Vertical::Center);
        for (n, artist) in item.artists.iter().enumerate() {
            if n > 0 {
                names = names.push(label(", ", size, color));
            }
            names = names.push(
                button(
                    text(artist.name.as_str())
                        .size(size)
                        .wrapping(text::Wrapping::None),
                )
                .padding(0)
                .style(theme::link(color))
                .on_press(Message::Go(Page::Artist(
                    artist.id.clone(),
                    artist.name.clone(),
                ))),
            );
        }
        container(names).width(FILL).clip(true).into()
    }

    /// A track's title, which opens its album.
    fn song<'a>(&'a self, item: &'a Item, size: f32) -> View<'a> {
        let name = text(item.name.as_str())
            .size(size)
            .font(theme::semibold())
            .wrapping(text::Wrapping::None);
        let open = item
            .album_uri
            .strip_prefix("spotify:album:")
            .map(|id| Message::Go(Page::Album(id.into(), item.album.clone())));
        container(
            button(name)
                .padding(0)
                .style(theme::link(theme::TEXT))
                .on_press_maybe(open),
        )
        .width(FILL)
        .clip(true)
        .into()
    }

    fn artwork<'a>(&'a self, item: &Item, size: f32, radius: f32) -> View<'a> {
        self.picture(&item.art, size, size, radius)
    }

    /// A downloaded cover, or a plain tile while there is none.
    fn picture<'a>(&'a self, url: &str, width: f32, height: f32, radius: f32) -> View<'a> {
        match self.art.get(url) {
            Some(handle) => image(handle.clone())
                .width(width)
                .height(height)
                .content_fit(ContentFit::Cover)
                .border_radius(radius)
                .into(),
            None => container(icons::element("mark", "#8b84a8", (width * 0.4).min(46.0)))
                .center_x(width)
                .center_y(height)
                .style(move |_| {
                    theme::fill(
                        rgba(255, 255, 255, 14).into(),
                        theme::border(theme::LINE, radius),
                    )
                })
                .into(),
        }
    }

    /// The liked-songs cover.
    fn heart_tile<'a>(&'a self, size: f32, radius: f32) -> View<'a> {
        container(icons::element("heart", "#ffffff", size * 0.4))
            .center_x(size)
            .center_y(size)
            .style(move |_| {
                theme::fill(
                    theme::gradient(
                        145.0,
                        &[
                            (0.0, rgba(94, 63, 190, 255)),
                            (1.0, rgba(150, 196, 214, 255)),
                        ],
                    ),
                    theme::border(theme::CLEAR, radius),
                )
            })
            .into()
    }

    /// The round accent play button that fades in over hovered covers.
    fn play_badge<'a>(&self, size: f32, opacity: f32, pause: bool, message: Message) -> View<'a> {
        let accent = Color {
            a: opacity,
            ..self.accent()
        };
        button(
            container(
                icons::icon(
                    if pause { "pause" } else { "play" },
                    &theme::hex(theme::INK),
                    size * 0.42,
                )
                .opacity(opacity),
            )
            .center_x(FILL)
            .center_y(FILL),
        )
        .width(size)
        .height(size)
        .padding(0)
        .style(move |_, _| button::Style {
            background: Some(accent.into()),
            border: theme::border(theme::CLEAR, size / 2.0),
            shadow: iced::Shadow {
                color: rgba(0, 0, 0, (110.0 * opacity) as u8),
                offset: iced::Vector::new(0.0, 6.0),
                blur_radius: 14.0,
            },
            ..Default::default()
        })
        .on_press(message)
        .into()
    }

    /// The play button of a list: it pauses and resumes the one being played.
    fn list_badge<'a>(&self, uri: &str, size: f32, opacity: f32, start: Message) -> View<'a> {
        let current = self.current.as_ref().is_some_and(|item| item.uri == uri);
        if current || self.plays(uri) {
            self.play_badge(size, opacity, self.playing, Message::Toggle)
        } else {
            self.play_badge(size, opacity, false, start)
        }
    }

    /// A square card of a shelf or grid: cover, name and note.
    fn card<'a>(&'a self, item: &'a Item, width: f32, scope: &str) -> View<'a> {
        let key = format!("{scope}:{}", item.uri);
        let t = self.hover_of(&key);
        let art = width - 20.0;
        let (press, target) = if item.is_track() {
            (Message::Play(item.clone()), Target::Track(item.clone()))
        } else {
            (Message::Go(page_of(item)), Target::Collection(item.clone()))
        };
        let round = if item.uri.starts_with("spotify:artist:") {
            art / 2.0
        } else {
            8.0
        };
        let mut cover = stack![self.picture(&item.art, art, art, round)]
            .width(art)
            .height(art);
        if t > 0.0 {
            cover = cover.push(
                container(self.list_badge(&item.uri, 44.0, t, Message::Play(item.clone())))
                    .width(art)
                    .height(art)
                    .align_x(Horizontal::Right)
                    .align_y(Vertical::Bottom)
                    .padding(Padding {
                        right: 8.0,
                        bottom: 8.0 * t,
                        ..Padding::ZERO
                    }),
            );
        }
        let note: &str = if item.uri.starts_with("spotify:artist:") {
            "Wykonawca"
        } else if item.subtitle.is_empty() {
            "Playlista"
        } else {
            &item.subtitle
        };
        let content = column![
            cover,
            Space::new().height(10),
            title(&item.name, 14.0, theme::TEXT),
            line(note, 12.0, theme::MUTED),
        ]
        .width(art);
        let card = button(content)
            .padding(10)
            .style(move |_, _| button::Style {
                background: Some(rgba(255, 255, 255, (6.0 + 16.0 * t) as u8).into()),
                text_color: theme::TEXT,
                border: theme::border(theme::CLEAR, 10.0),
                ..Default::default()
            })
            .on_press(press);
        self.interactive(key, Some(target), card)
    }

    /// Cards wrapped into rows; `rows` limits how many rows are shown.
    fn cards<'a>(&'a self, m: Metrics, items: Vec<&'a Item>, rows: usize, scope: &str) -> View<'a> {
        let gap = 12.0;
        let columns = ((m.content() + gap) / (168.0 + gap)).floor().max(2.0) as usize;
        let width = ((m.content() - gap * (columns as f32 - 1.0)) / columns as f32).floor();
        let mut grid = column![].spacing(gap);
        for chunk in items.chunks(columns).take(rows) {
            let mut line = row![].spacing(gap);
            for item in chunk {
                line = line.push(self.card(item, width, scope));
            }
            grid = grid.push(line);
        }
        grid.into()
    }

    /// The wide shortcut tiles at the top of the home page.
    fn shortcut<'a>(&'a self, item: Option<&'a Item>, width: f32) -> View<'a> {
        let key = item.map_or_else(|| "tile:liked".to_string(), |i| format!("tile:{}", i.uri));
        let t = self.hover_of(&key);
        let (art, name, press): (View<'a>, &'a str, Message) = match item {
            Some(item) => (
                self.artwork(item, 56.0, 6.0),
                &item.name,
                Message::Go(page_of(item)),
            ),
            None => (
                self.heart_tile(56.0, 6.0),
                "Polubione utwory",
                Message::Go(Page::Liked),
            ),
        };
        let mut content = row![art, title(name, 13.0, theme::TEXT)]
            .spacing(12)
            .align_y(Vertical::Center);
        if t > 0.0 {
            let play = item.map_or(Message::PlayLiked, |i| Message::Play(i.clone()));
            let uri = item.map_or(crate::LIKED, |i| i.uri.as_str());
            content = content.push(self.list_badge(uri, 34.0, t, play));
        }
        let tile = button(content)
            .width(width)
            .height(56)
            .padding(Padding {
                right: 10.0,
                ..Padding::ZERO
            })
            .style(move |_, _| button::Style {
                background: Some(rgba(255, 255, 255, (16.0 + 22.0 * t) as u8).into()),
                text_color: theme::TEXT,
                border: theme::border(theme::CLEAR, 6.0),
                ..Default::default()
            })
            .on_press(press);
        self.interactive(key, item.map(|i| Target::Collection(i.clone())), tile)
    }

    fn home(&self, m: Metrics) -> View<'_> {
        if !self.signed_in() {
            return self.welcome(m);
        }
        let hour = chrono::Timelike::hour(&chrono::Local::now());
        let greeting = if (5..18).contains(&hour) {
            "Dzień dobry"
        } else {
            "Dobry wieczór"
        };
        let greeting = if self.first_name().is_empty() {
            greeting.to_string()
        } else {
            format!("{greeting}, {}", self.first_name())
        };
        let mut page = column![strong(greeting, 27.0, Weight::Bold, theme::TEXT)].spacing(14);

        let columns = if m.content() >= 900.0 { 4 } else { 2 };
        let width = ((m.content() - GAP * (columns as f32 - 1.0)) / columns as f32).floor();
        let mut tiles: Vec<Option<&Item>> = vec![None];
        tiles.extend(self.playlists.iter().chain(&self.albums).take(7).map(Some));
        let mut grid = column![].spacing(GAP);
        for chunk in tiles.chunks(columns) {
            let mut line = row![].spacing(GAP);
            for item in chunk {
                line = line.push(self.shortcut(*item, width));
            }
            grid = grid.push(line);
        }
        page = page.push(grid);

        if self.recent.is_empty() && self.playlists.is_empty() && self.mixes.list.is_empty() {
            return page.push(self.skeleton()).into();
        }
        if !self.recent.is_empty() {
            page = page.push(Space::new().height(8));
            page = page.push(self.section_head("Ostatnio grane", Page::Recent));
            page = page.push(self.cards(m, self.recent.iter().collect(), 1, "recent"));
        }
        if !self.playlists.is_empty() {
            page = page.push(Space::new().height(8));
            page = page.push(self.section_head("Twoje playlisty", Page::Library));
            page = page.push(self.cards(m, self.playlists.iter().collect(), 2, "mine"));
        }
        let mixes: Vec<&Item> = self.own_mixes().collect();
        if !mixes.is_empty() {
            page = page.push(Space::new().height(8));
            page = page.push(self.section_head("Od Spotify", Page::Library));
            page = page.push(self.cards(m, mixes, 2, "mixes"));
        }
        if !self.albums.is_empty() {
            page = page.push(Space::new().height(8));
            page = page.push(self.section_head("Zapisane albumy", Page::Library));
            page = page.push(self.cards(m, self.albums.iter().collect(), 1, "albums"));
        }
        page.into()
    }

    fn section_head<'a>(&'a self, value: &'a str, page: Page) -> View<'a> {
        row![
            heading(value),
            Space::new().width(FILL),
            button(strong("Pokaż wszystko", 12.0, Weight::Semibold, DIM))
                .padding([4, 8])
                .style(theme::ghost(8.0))
                .on_press(Message::Go(page))
        ]
        .align_y(Vertical::Center)
        .into()
    }

    /// What the home screen shows until a Spotify account is connected.
    fn welcome(&self, m: Metrics) -> View<'_> {
        if self.restoring {
            return column![heading("Łączenie ze Spotify…"), self.skeleton()]
                .spacing(16)
                .into();
        }
        let height = (m.height * 0.36).clamp(230.0, 330.0);
        let connect = primary_button(
            if self.busy {
                "Logowanie…"
            } else {
                "Połącz konto Spotify"
            },
            self.accent(),
            (!self.busy).then_some(Message::Login),
        );
        let content = column![
            strong("Połącz Spotify", 40.0, Weight::Bold, Color::WHITE),
            label(
                "Twoje playlisty, ulubione i kolejka w jednym miejscu.",
                14.0,
                theme::SOFT
            ),
            Space::new().height(10),
            connect
        ]
        .spacing(8);
        stack![
            image(self.hero.clone())
                .width(FILL)
                .height(height)
                .content_fit(ContentFit::Cover)
                .border_radius(14),
            container(Space::new().width(FILL).height(FILL))
                .width(FILL)
                .height(height)
                .style(|_| theme::fill(
                    theme::gradient(
                        90.0,
                        &[
                            (0.0, rgba(13, 10, 19, 200)),
                            (0.8, theme::CLEAR),
                            (1.0, theme::CLEAR)
                        ]
                    ),
                    theme::border(theme::CLEAR, 14.0),
                )),
            container(content)
                .padding(28)
                .width(FILL)
                .height(height)
                .align_y(Vertical::Center),
        ]
        .width(FILL)
        .height(height)
        .into()
    }

    /// Pulsing placeholder rows while Spotify answers.
    fn skeleton<'a>(&self) -> View<'a> {
        let pulse = 14.0 + 12.0 * (self.phase * 1.0).sin().abs();
        let block = |width: f32, height: f32| {
            container(Space::new().width(width).height(height)).style(move |_| {
                theme::fill(
                    rgba(255, 255, 255, pulse as u8).into(),
                    theme::border(theme::CLEAR, 5.0),
                )
            })
        };
        let mut rows = column![].spacing(12);
        for n in 0..7 {
            rows = rows.push(
                row![
                    block(44.0, 44.0),
                    column![
                        block(150.0 + (n % 3) as f32 * 45.0, 11.0),
                        block(90.0 + (n % 2) as f32 * 40.0, 9.0)
                    ]
                    .spacing(8)
                ]
                .spacing(12)
                .align_y(Vertical::Center),
            );
        }
        rows.into()
    }

    /// The three bars of the current track, moving while music plays.
    fn bars<'a>(&self) -> View<'a> {
        let accent = self.accent();
        let moving = self.playing && self.loading.is_none() && self.preferences.animations;
        let mut bars = row![].spacing(2).height(15).align_y(Vertical::Bottom);
        for (n, still) in [7.0f32, 14.0, 10.0].into_iter().enumerate() {
            let height = if moving {
                5.0 + 10.0 * (self.phase + n as f32 * 2.1).sin().abs()
            } else {
                still
            };
            bars = bars.push(
                container(Space::new().width(3).height(height))
                    .style(move |_| theme::fill(accent.into(), theme::border(theme::CLEAR, 1.5))),
            );
        }
        bars.into()
    }

    fn table<'a>(&'a self, m: Metrics, tracks: &'a [Item]) -> View<'a> {
        let albums = m.content() > 620.0;
        let head = |value: &'static str| label(value, 11.0, DIM);
        let mut header = row![
            container(head("#")).width(40).align_x(Horizontal::Center),
            container(head("Tytuł")).width(Length::FillPortion(5)),
        ]
        .spacing(10);
        if albums {
            header = header.push(container(head("Album")).width(Length::FillPortion(3)));
        }
        header = header.push(
            container(head("Czas"))
                .width(116)
                .align_x(Horizontal::Center),
        );
        let mut table = column![
            container(header).padding([0, 8]),
            divider(),
            Space::new().height(4)
        ]
        .spacing(2);
        let thumb = if self.preferences.compact { 28.0 } else { 40.0 };
        for (n, item) in tracks.iter().enumerate() {
            let key = format!("row:{n}:{}", item.uri);
            let hovered = self.hover.as_deref() == Some(key.as_str());
            let current = self.current.as_ref().is_some_and(|c| c.uri == item.uri);
            let press = if current {
                Message::Toggle
            } else {
                Message::Play(item.clone())
            };
            let number: View<'a> = if hovered {
                icons::element(
                    if current && self.playing {
                        "pause"
                    } else {
                        "play"
                    },
                    "#ffffff",
                    15.0,
                )
            } else if current {
                self.bars()
            } else {
                label((n + 1).to_string(), 13.0, DIM).into()
            };
            let name_color = if current { self.accent() } else { theme::TEXT };
            let title = row![
                self.artwork(item, thumb, 5.0),
                column![
                    line(&item.name, 14.0, name_color),
                    self.artists(item, 12.0, if hovered { theme::TEXT } else { theme::MUTED })
                ]
                .spacing(1)
                .width(FILL)
            ]
            .spacing(11)
            .align_y(Vertical::Center);
            let mut cells = row![
                container(number).width(40).align_x(Horizontal::Center),
                container(title).width(Length::FillPortion(5)),
            ]
            .spacing(10)
            .align_y(Vertical::Center);
            if albums {
                cells =
                    cells.push(line(&item.album, 12.0, theme::MUTED).width(Length::FillPortion(3)));
            }
            let liked = self.liked.contains(&item.uri);
            let heart: View<'a> = if liked || hovered {
                icon_button(
                    if liked { "heart_on" } else { "heart" },
                    if liked { self.accent() } else { theme::SOFT },
                    16.0,
                    28.0,
                    Message::Like(item.clone()),
                )
            } else {
                Space::new().width(28).height(28).into()
            };
            let more: View<'a> = if hovered {
                icon_button(
                    "more",
                    theme::SOFT,
                    16.0,
                    28.0,
                    Message::OpenMenu(Target::Track(item.clone())),
                )
            } else {
                Space::new().width(28).height(28).into()
            };
            cells = cells.push(
                row![
                    heart,
                    container(label(backend::duration(item.duration), 12.0, theme::MUTED))
                        .width(48)
                        .align_x(Horizontal::Center),
                    more
                ]
                .spacing(6)
                .width(116)
                .align_y(Vertical::Center),
            );
            let row = button(cells)
                .width(FILL)
                .padding(if self.preferences.compact {
                    [3, 8]
                } else {
                    [6, 8]
                })
                .style(theme::row_button(hovered, 6.0))
                .on_press(press);
            table = table.push(self.interactive(key, Some(Target::Track(item.clone())), row));
        }
        table.into()
    }

    /// Cover, kind, large name and meta line of a list page.
    fn header<'a>(
        &'a self,
        m: Metrics,
        cover: View<'a>,
        kind: &'a str,
        name: &'a str,
        meta: String,
    ) -> View<'a> {
        let size = if name.chars().count() > 22 || m.content() < 620.0 {
            30.0
        } else {
            46.0
        };
        let tint = Color {
            a: 0.30,
            ..self.accent()
        };
        let content = row![
            cover,
            column![
                strong(kind, 12.0, Weight::Semibold, theme::TEXT),
                container(
                    strong(name, size, Weight::Bold, Color::WHITE)
                        .wrapping(text::Wrapping::WordOrGlyph)
                )
                .max_height(size * 2.7)
                .clip(true),
                label(meta, 12.0, DIM)
            ]
            .spacing(6)
            .width(FILL)
        ]
        .spacing(22)
        .align_y(Vertical::Bottom);
        container(content)
            .width(FILL)
            .padding(20)
            .style(move |_| {
                theme::fill(
                    theme::gradient(180.0, &[(0.0, tint), (1.0, theme::CLEAR)]),
                    theme::border(theme::CLEAR, 10.0),
                )
            })
            .into()
    }

    fn actions<'a>(&'a self, menu: Option<Target>, liked: bool, uri: &str) -> View<'a> {
        let play = self.list_badge(
            uri,
            52.0,
            1.0,
            if liked {
                Message::PlayLiked
            } else {
                Message::PlayFirst
            },
        );
        let mut actions = row![play].spacing(16).align_y(Vertical::Center);
        if let Some(target) = menu {
            actions = actions.push(icon_button(
                "more",
                theme::SOFT,
                24.0,
                40.0,
                Message::OpenMenu(target),
            ));
        }
        actions.into()
    }

    fn detail_page<'a>(&'a self, m: Metrics, id: &'a str, name: &'a str) -> View<'a> {
        let album = matches!(self.page, Page::Album(..));
        let known = self
            .playlists
            .iter()
            .chain(&self.mixes.list)
            .chain(&self.albums)
            .chain(&self.results)
            .find(|item| item.id == id && !item.is_track());
        let art = known
            .map(|item| item.art.as_str())
            .or_else(|| self.playlist_tracks.first().map(|item| item.art.as_str()))
            .unwrap_or("");
        let count = self.playlist_tracks.len();
        let more = self
            .next_pages
            .contains_key(if album { "album" } else { "playlist" });
        let total: u64 = self.playlist_tracks.iter().map(|i| i.duration).sum();
        let mut meta = Vec::new();
        if let Some(owner) = known.map(|i| i.subtitle.as_str()).filter(|s| !s.is_empty()) {
            meta.push(owner.to_string());
        }
        if count > 0 {
            meta.push(format!("{count}{} utworów", if more { "+" } else { "" }));
            meta.push(format!("{} min", total / 60_000));
        }
        let mut page = column![
            self.header(
                m,
                self.picture(art, 184.0, 184.0, 8.0),
                if album { "Album" } else { "Playlista" },
                name,
                meta.join(" · ")
            ),
            self.actions(
                known.map(|i| Target::Collection(i.clone())),
                false,
                &format!("spotify:{}:{id}", if album { "album" } else { "playlist" }),
            ),
        ]
        .spacing(20);
        if !self.playlist_tracks.is_empty() {
            page = page.push(self.table(m, &self.playlist_tracks));
        } else if self.detail_loading {
            page = page.push(self.skeleton());
        } else {
            page = page.push(empty(self.detail_note));
        }
        let key = if album { "album" } else { "playlist" };
        if self.next_pages.contains_key(key) {
            page = page.push(secondary_button("Więcej utworów", Some(Message::More(key))));
        }
        page.into()
    }

    fn artist_page<'a>(&'a self, m: Metrics, id: &'a str, name: &'a str) -> View<'a> {
        let uri = format!("spotify:artist:{id}");
        let art = if self.artist_art.is_empty() {
            self.results
                .iter()
                .find(|item| item.id == id)
                .map_or("", |item| item.art.as_str())
        } else {
            &self.artist_art
        };
        let artist = Item {
            name: name.into(),
            uri: uri.clone(),
            id: id.into(),
            ..Default::default()
        };
        let mut page = column![
            self.header(
                m,
                self.picture(art, 184.0, 184.0, 92.0),
                "Wykonawca",
                name,
                String::new()
            ),
            self.actions(Some(Target::Collection(artist)), false, &uri),
        ]
        .spacing(20);
        if !self.artist_top.is_empty() {
            page = page
                .push(heading("Popularne"))
                .push(self.table(m, &self.artist_top));
        }
        page = page.push(heading("Albumy i single"));
        if !self.playlist_tracks.is_empty() {
            page = page.push(self.cards(
                m,
                self.playlist_tracks.iter().collect(),
                usize::MAX,
                "artist",
            ));
        } else if self.detail_loading {
            page = page.push(self.skeleton());
        } else {
            page = page.push(empty(self.detail_note));
        }
        if self.next_pages.contains_key("artist") {
            page = page.push(secondary_button("Więcej", Some(Message::More("artist"))));
        }
        page.into()
    }

    fn liked_page(&self, m: Metrics) -> View<'_> {
        if !self.signed_in() {
            return self.welcome(m);
        }
        let more = self.next_pages.contains_key("saved");
        let mut page = column![
            self.header(
                m,
                self.heart_tile(184.0, 8.0),
                "Playlista",
                "Polubione utwory",
                format!(
                    "{} · {}{} utworów",
                    self.user,
                    self.saved.len(),
                    if more { "+" } else { "" }
                )
            ),
            self.actions(None, true, crate::LIKED),
        ]
        .spacing(20);
        if self.saved.is_empty() {
            page = page.push(empty("Polub utwór, a pojawi się tutaj."));
        } else {
            page = page.push(self.table(m, &self.saved));
        }
        if more {
            page = page.push(secondary_button(
                "Więcej utworów",
                Some(Message::More("saved")),
            ));
        }
        page.into()
    }

    fn recent_page(&self, m: Metrics) -> View<'_> {
        if !self.signed_in() {
            return self.welcome(m);
        }
        let mut page = column![heading("Ostatnio grane")].spacing(14);
        if self.recent.is_empty() {
            page = page.push(empty("Tu pojawią się Twoje ostatnie utwory."));
        } else {
            page = page.push(self.table(m, &self.recent));
        }
        page.into()
    }

    fn search_page(&self, m: Metrics) -> View<'_> {
        let title = if self.query.trim().is_empty() {
            "Wyszukiwanie"
        } else {
            "Wyniki wyszukiwania"
        };
        let mut page = column![heading(title)].spacing(14);
        if !self.signed_in() {
            return page
                .push(empty("Połącz konto Spotify, aby wyszukiwać."))
                .into();
        }
        let mut kinds = row![].spacing(8);
        for (kind, value) in [
            ("all", "Wszystkie"),
            ("track", "Utwory"),
            ("album", "Albumy"),
            ("artist", "Wykonawcy"),
            ("playlist", "Playlisty"),
        ] {
            kinds = kinds.push(chip(
                value,
                self.search_kind == kind,
                Message::SearchKind(kind),
            ));
        }
        page = page.push(kinds);
        if self.searching && self.results.is_empty() {
            page = page.push(self.skeleton());
        } else if self.results.is_empty() {
            page = page.push(empty(if self.query.trim().is_empty() {
                "Wpisz tytuł, wykonawcę lub album w wyszukiwarce u góry."
            } else {
                "Brak wyników. Spróbuj innego wyszukiwania."
            }));
        } else if self.search_kind == "all" {
            // Results arrive grouped by kind, tracks first.
            let tracks = self.results.iter().take_while(|i| i.is_track()).count();
            if tracks > 0 {
                page = page
                    .push(heading("Utwory"))
                    .push(self.table(m, &self.results[..tracks.min(5)]));
            }
            for (kind, value) in [
                ("spotify:artist:", "Wykonawcy"),
                ("spotify:album:", "Albumy"),
                ("spotify:playlist:", "Playlisty"),
            ] {
                let found: Vec<&Item> = self
                    .results
                    .iter()
                    .filter(|i| i.uri.starts_with(kind))
                    .collect();
                if !found.is_empty() {
                    page = page
                        .push(heading(value))
                        .push(self.cards(m, found, 1, "found"));
                }
            }
        } else if self.results[0].is_track() {
            page = page.push(self.table(m, &self.results));
        } else {
            page = page.push(self.cards(m, self.results.iter().collect(), usize::MAX, "found"));
        }
        page.into()
    }

    fn library(&self, m: Metrics) -> View<'_> {
        let mut filters = row![].spacing(8).align_y(Vertical::Center);
        for (filter, value) in [
            (Filter::All, "Wszystko"),
            (Filter::Playlists, "Playlisty"),
            (Filter::Albums, "Albumy"),
            (Filter::Artists, "Wykonawcy"),
        ] {
            filters = filters.push(chip(
                value,
                self.filter == filter,
                Message::LibraryFilter(filter),
            ));
        }
        filters = filters
            .push(Space::new().width(FILL))
            .push(secondary_button(
                "+ Playlista z linku",
                Some(Message::Show(Modal::AddMix)),
            ))
            .push(secondary_button(
                "+ Nowa playlista",
                Some(Message::Show(Modal::NewPlaylist)),
            ));
        let mut page = column![heading("Twoja biblioteka"), filters].spacing(14);
        if self.filter == Filter::Artists {
            // Artists of the liked songs; opening one shows their albums.
            let mut seen = std::collections::HashSet::new();
            let mut list = column![].spacing(2);
            for item in self
                .saved
                .iter()
                .filter(|i| !i.artist_id.is_empty() && seen.insert(i.artist_id.as_str()))
            {
                list = list.push(
                    button(
                        row![
                            self.artwork(item, 44.0, 22.0),
                            label(&item.artist, 14.0, theme::TEXT)
                        ]
                        .spacing(12)
                        .align_y(Vertical::Center),
                    )
                    .width(FILL)
                    .padding([6, 8])
                    .style(theme::row_button(false, 8.0))
                    .on_press(Message::Go(Page::Artist(
                        item.artist_id.clone(),
                        item.artist.clone(),
                    ))),
                );
            }
            page = page.push(list);
        } else {
            let items: Vec<&Item> = self.shelf().collect();
            if items.is_empty() {
                page = page.push(empty("Tu pojawi się Twoja kolekcja."));
            } else {
                page = page.push(self.cards(m, items, usize::MAX, "library"));
            }
        }
        for (key, value) in [
            ("playlists", "Więcej playlist"),
            ("albums", "Więcej albumów"),
        ] {
            if self.next_pages.contains_key(key) {
                page = page.push(secondary_button(value, Some(Message::More(key))));
            }
        }
        page.into()
    }

    fn settings(&self, m: Metrics) -> View<'_> {
        let mut tabs = row![].spacing(8);
        for (tab, value) in [
            (SettingsTab::Appearance, "Wygląd"),
            (SettingsTab::Playback, "Odtwarzanie"),
            (SettingsTab::Device, "Ten komputer"),
            (SettingsTab::Account, "Konto"),
            (SettingsTab::About, "O aplikacji"),
        ] {
            tabs = tabs.push(chip(
                value,
                self.settings_tab == tab,
                Message::SettingsTab(tab),
            ));
        }
        let page = column![
            strong("Ustawienia", 28.0, Weight::Bold, theme::TEXT),
            tabs.wrap()
        ]
        .spacing(18)
        .width(FILL)
        .max_width(820);
        container(self.settings_body(m, page))
            .width(FILL)
            .center_x(FILL)
            .into()
    }

    fn settings_body<'a>(
        &'a self,
        m: Metrics,
        mut page: Column<'a, Message>,
    ) -> Column<'a, Message> {
        let p = &self.preferences;
        let accent = self.accent();
        let toggle = |on: bool, message: Message| -> View<'a> { switch(on, accent, message) };
        let action = |value: &'static str, message: Message| -> View<'a> {
            secondary_button(value, Some(message))
        };
        let note = |value: &'static str| -> View<'a> { label(value, 12.0, theme::MUTED).into() };
        let none = || -> View<'a> { Space::new().into() };
        let player = local_player::status();
        let running = player.starts_with("Soloist działa");
        let installed = !player.contains("nie jest zainstalowany");
        let soloist_free = !self.soloist_busy && !self.local_starting;
        match self.settings_tab {
            SettingsTab::Appearance => {
                page = page
                    .push(heading("Motyw"))
                    .push(self.theme_picker(m))
                    .push(heading("Kolor akcentu"))
                    .push(self.accent_picker())
                    .push(section(
                        "Układ",
                        vec![
                            (
                                "Widok kompaktowy",
                                "Mniejsze wiersze, więcej utworów na ekranie.".into(),
                                toggle(p.compact, Message::Set(Pref::Compact(!p.compact))),
                            ),
                            (
                                "Panel „Teraz odtwarzane”",
                                "Duża okładka, kolejka i historia po prawej stronie.".into(),
                                toggle(self.panel_open, Message::Panel),
                            ),
                            (
                                "Animacje",
                                "Płynne przejścia i ruch wskaźnika odtwarzania.".into(),
                                toggle(
                                    p.animations,
                                    Message::Set(Pref::ReduceMotion(p.animations)),
                                ),
                            ),
                        ],
                    ));
            }
            SettingsTab::Playback => {
                page = page
                    .push(section(
                        "Dźwięk na tym komputerze",
                        vec![
                            (
                                "Wyjście audio",
                                "Zmiana wznawia bieżący utwór od tego samego miejsca.".into(),
                                self.output_select(),
                            ),
                            (
                                "Tryb wyłączny",
                                "Odtwarzacz przejmuje urządzenie audio na wyłączność.".into(),
                                toggle(
                                    p.exclusive_audio,
                                    Message::Set(Pref::Exclusive(!p.exclusive_audio)),
                                ),
                            ),
                            (
                                "Normalizacja głośności",
                                "Wyrównuje głośność między utworami.".into(),
                                toggle(
                                    p.normalization,
                                    Message::Set(Pref::Normalization(!p.normalization)),
                                ),
                            ),
                        ],
                    ))
                    .push(section(
                        "Zachowanie",
                        vec![
                            (
                                "Pamiętaj ostatni utwór",
                                "Po uruchomieniu pokazuje go zatrzymanego, gotowego do wznowienia."
                                    .into(),
                                toggle(
                                    p.resume_last,
                                    Message::Set(Pref::ResumeLast(!p.resume_last)),
                                ),
                            ),
                            (
                                "Graj tutaj, gdy nic innego nie jest aktywne",
                                "Sam uruchamia odtwarzacz na tym komputerze.".into(),
                                toggle(
                                    p.local_fallback,
                                    Message::Set(Pref::LocalFallback(!p.local_fallback)),
                                ),
                            ),
                        ],
                    ));
            }
            SettingsTab::Device => {
                page = page
                    .push(section(
                        "Odtwarzacz",
                        vec![
                            (
                                "Stan",
                                player.clone(),
                                if running {
                                    action("Zatrzymaj", Message::LocalStop)
                                } else if soloist_free {
                                    action("Uruchom", Message::Local)
                                } else {
                                    note("Uruchamianie…")
                                },
                            ),
                            (
                                "Uruchamiaj razem z Sonvyr",
                                "Urządzenie jest gotowe od razu po starcie.".into(),
                                toggle(
                                    p.autostart_player,
                                    Message::Set(Pref::Autostart(!p.autostart_player)),
                                ),
                            ),
                            (
                                "Nazwa w Spotify Connect",
                                p.device_name.clone(),
                                action("Zmień", Message::Show(Modal::DeviceName)),
                            ),
                            (
                                "Gra teraz na",
                                if self.device_name.is_empty() {
                                    "Brak aktywnego urządzenia".into()
                                } else {
                                    self.device_name.clone()
                                },
                                action("Wybierz urządzenie", Message::OpenMenu(Target::Devices)),
                            ),
                        ],
                    ))
                    .push(section(
                        "Spotify Soloist",
                        vec![
                            (
                                "Komponent",
                                "Instaluje i aktualizuje się razem z Sonvyr.".into(),
                                if !soloist_free {
                                    note("Pracuję…")
                                } else if installed {
                                    note("Zainstalowany")
                                } else {
                                    action("Zainstaluj", Message::SoloistInstall)
                                },
                            ),
                            (
                                "Klucz API",
                                "Twój prywatny klucz. Trafia tylko do Soloist.".into(),
                                action("Dodaj klucz", Message::Show(Modal::Key)),
                            ),
                        ],
                    ));
            }
            SettingsTab::Account => {
                page = page
                    .push(section(
                        "Spotify",
                        vec![(
                            "Konto",
                            if !self.signed_in() {
                                "Połącz konto, aby zobaczyć bibliotekę i playlisty.".into()
                            } else if self.user.is_empty() {
                                "Połączono".into()
                            } else {
                                format!("Połączono · {}", self.user)
                            },
                            if self.signed_in() {
                                action("Wyloguj", Message::Logout)
                            } else if self.busy {
                                note("Logowanie…")
                            } else {
                                action("Połącz konto", Message::Show(Modal::Connect))
                            },
                        )],
                    ))
                    .push(section(
                        "Prywatność",
                        vec![
                            (
                                "Sesja logowania",
                                "Zaszyfrowana dla Twojego konta Windows (DPAPI).".into(),
                                none(),
                            ),
                            (
                                "Ustawienia i okładki",
                                "Przywraca ustawienia domyślne i zapomina ostatni utwór.".into(),
                                action("Wyczyść", Message::ClearData),
                            ),
                        ],
                    ));
            }
            SettingsTab::About => {
                page = page
                    .push(section(
                        "Aktualizacje",
                        vec![
                            (
                                concat!("Sonvyr ", env!("CARGO_PKG_VERSION")),
                                self.update.as_ref().map_or_else(
                                    || "Niezależny klient, niepowiązany ze Spotify.".into(),
                                    |v| format!("Dostępna wersja {v}."),
                                ),
                                if self.update.is_some() {
                                    primary_button("Zainstaluj", accent, Some(Message::Install))
                                } else {
                                    action("Sprawdź aktualizacje", Message::CheckUpdate)
                                },
                            ),
                            (
                                "Sprawdzaj automatycznie",
                                "Przy każdym uruchomieniu.".into(),
                                toggle(
                                    p.check_updates,
                                    Message::Set(Pref::CheckUpdates(!p.check_updates)),
                                ),
                            ),
                        ],
                    ))
                    .push(section(
                        "Skróty klawiaturowe",
                        vec![
                            ("Odtwarzaj / pauza", "Spacja".into(), none()),
                            ("Poprzedni / następny", "Ctrl + ← / →".into(), none()),
                            ("Szukaj", "Ctrl + K".into(), none()),
                            ("Wstecz / zamknij", "Alt + ← / Esc".into(), none()),
                        ],
                    ));
            }
        }
        page
    }

    /// Theme cards, each a small picture of the window in its colours.
    fn theme_picker<'a>(&'a self, m: Metrics) -> View<'a> {
        let accent = self.accent();
        let width = if m.content() < 560.0 { 112.0 } else { 140.0 };
        let mut cards = row![].spacing(12);
        for palette in &theme::THEMES {
            let active = self.preferences.theme == palette.id;
            let block = |w: f32, h: f32, color: Color| {
                container(Space::new().width(w).height(h))
                    .style(move |_| theme::fill(color.into(), theme::border(theme::CLEAR, 3.0)))
            };
            let surface = Color {
                a: 1.0,
                ..palette.panel
            };
            let surface = if palette.id == "black" {
                rgba(18, 18, 18, 255)
            } else {
                surface
            };
            let preview = container(
                column![
                    row![
                        block(width * 0.2, 44.0, surface),
                        block(width * 0.56, 44.0, surface)
                    ]
                    .spacing(4),
                    block(width * 0.76 + 4.0, 8.0, accent)
                ]
                .spacing(4),
            )
            .padding(8)
            .center_x(width - 16.0)
            .style(move |_| {
                theme::fill(
                    palette.base.into(),
                    theme::border(rgba(255, 255, 255, 30), 6.0),
                )
            });
            cards = cards.push(
                button(
                    column![
                        preview,
                        strong(
                            palette.name,
                            12.0,
                            Weight::Semibold,
                            if active { accent } else { theme::TEXT }
                        )
                    ]
                    .spacing(8)
                    .align_x(Horizontal::Center),
                )
                .width(width)
                .padding(8)
                .style(move |_, status| button::Style {
                    background: Some(
                        rgba(
                            255,
                            255,
                            255,
                            if status == button::Status::Hovered {
                                22
                            } else {
                                10
                            },
                        )
                        .into(),
                    ),
                    text_color: theme::TEXT,
                    border: iced::Border {
                        color: if active { accent } else { theme::CLEAR },
                        width: 2.0,
                        radius: 10.0.into(),
                    },
                    ..Default::default()
                })
                .on_press(Message::Set(Pref::Theme(palette.id))),
            );
        }
        cards.wrap().into()
    }

    fn accent_picker<'a>(&'a self) -> View<'a> {
        let mut swatches = row![].spacing(10);
        for (id, name, color) in theme::ACCENTS {
            let active = self.preferences.accent == id;
            let dot = container(if active {
                icons::element("check", "#0c0c10", 18.0)
            } else {
                Space::new().into()
            })
            .center_x(34)
            .center_y(34)
            .style(move |_| theme::fill(color.into(), theme::border(theme::CLEAR, 17.0)));
            swatches = swatches.push(
                button(
                    column![
                        dot,
                        label(name, 11.0, if active { theme::TEXT } else { theme::MUTED })
                    ]
                    .spacing(6)
                    .align_x(Horizontal::Center),
                )
                .width(68)
                .padding([8, 0])
                .style(theme::ghost(10.0))
                .on_press(Message::Set(Pref::Accent(id))),
            );
        }
        swatches.wrap().into()
    }

    fn output_select(&self) -> View<'_> {
        let default = local_player::Output {
            id: String::new(),
            name: "Domyślne urządzenie".into(),
        };
        let mut options = vec![default.clone()];
        options.extend(self.outputs.iter().cloned());
        let selected = options
            .iter()
            .find(|output| output.id == self.preferences.audio_device)
            .cloned()
            .unwrap_or(default);
        pick_list(options, Some(selected), |output: local_player::Output| {
            Message::Set(Pref::AudioDevice(output.id))
        })
        .width(230)
        .text_size(12)
        .padding([9, 12])
        .style(theme::select)
        .menu_style(theme::select_menu)
        .into()
    }

    fn right_panel(&self, m: Metrics) -> View<'_> {
        let inner = (m.right - 32.0).max(1.0);
        let accent = self.accent();
        let current = self.current.as_ref();
        let art = self.picture(
            current.map_or("", |item| item.art.as_str()),
            inner,
            inner,
            10.0,
        );
        let names = match current {
            Some(item) => column![
                self.song(item, 20.0),
                self.artists(item, 13.0, theme::MUTED)
            ],
            None => column![
                title("Nic nie gra", 20.0, theme::TEXT),
                line("Wybierz coś do posłuchania", 13.0, theme::MUTED)
            ],
        };
        let mut info = row![names.spacing(2).width(FILL)]
            .spacing(6)
            .align_y(Vertical::Center);
        if let Some(item) = current {
            info = info.push(self.heart(item, 34.0));
        }
        let now_playing: View<'_> = match current {
            Some(item) => mouse_area(column![art, Space::new().height(14), info])
                .on_right_press(Message::OpenMenu(Target::Track(item.clone())))
                .into(),
            None => column![art, Space::new().height(14), info].into(),
        };
        let tab = |value: &'static str, history: bool| -> View<'_> {
            let active = self.history_tab == history;
            let underline = container(Space::new().width(FILL).height(2)).style(move |_| {
                theme::fill(
                    if active { accent } else { theme::CLEAR }.into(),
                    Default::default(),
                )
            });
            button(
                column![
                    strong(
                        value,
                        13.0,
                        Weight::Semibold,
                        if active { Color::WHITE } else { theme::MUTED }
                    ),
                    underline
                ]
                .spacing(6)
                .width(if history { 52.0 } else { 46.0 }),
            )
            .padding(0)
            .style(theme::ghost(0.0))
            .on_press(Message::HistoryTab(history))
            .into()
        };
        let upcoming: Vec<&Item> = if self.history_tab {
            self.recent
                .iter()
                .filter(|i| current.is_none_or(|c| c.uri != i.uri))
                .take(20)
                .collect()
        } else {
            self.queue.iter().take(20).collect()
        };
        let mut list = column![].spacing(2);
        if upcoming.is_empty() {
            list = list.push(
                container(label(
                    if self.history_tab {
                        "Historia jest pusta."
                    } else {
                        "Kolejka jest pusta."
                    },
                    12.0,
                    theme::MUTED,
                ))
                .padding([10, 0]),
            );
        }
        for (n, item) in upcoming.into_iter().enumerate() {
            let key = format!("side:{n}:{}", item.uri);
            let row = button(
                row![
                    self.artwork(item, 40.0, 5.0),
                    column![
                        line(&item.name, 13.0, theme::TEXT),
                        self.artists(item, 11.0, theme::MUTED)
                    ]
                    .width(FILL),
                    label(backend::duration(item.duration), 11.0, DIM)
                ]
                .spacing(9)
                .align_y(Vertical::Center),
            )
            .width(FILL)
            .padding([6, 6])
            .style(theme::row_button(false, 8.0))
            .on_press(Message::Play(item.clone()));
            list = list.push(self.interactive(key, Some(Target::Track(item.clone())), row));
        }
        let panel = column![
            row![
                strong("Teraz odtwarzane", 14.0, Weight::Bold, theme::TEXT),
                Space::new().width(FILL),
                icon_button("close", theme::MUTED, 14.0, 26.0, Message::Panel)
            ]
            .align_y(Vertical::Center),
            Space::new().height(12),
            now_playing,
            Space::new().height(20),
            row![tab("Kolejka", false), tab("Historia", true)].spacing(20),
            Space::new().height(6),
            list
        ]
        .width(inner);
        container(
            scrollable(container(panel).padding(16))
                .height(FILL)
                .direction(thin_bar())
                .style(theme::scroll),
        )
        .width(m.right)
        .height(FILL)
        .clip(true)
        .style(|_| theme::panel(12.0))
        .into()
    }

    fn heart<'a>(&'a self, item: &Item, size: f32) -> View<'a> {
        let liked = self.liked.contains(&item.uri);
        icon_button(
            if liked { "heart_on" } else { "heart" },
            if liked { self.accent() } else { theme::SOFT },
            19.0,
            size,
            Message::Like(item.clone()),
        )
    }

    fn seek_bar<'a>(&'a self) -> View<'a> {
        let duration = self.current.as_ref().map_or(0, |i| i.duration);
        let fraction = if duration == 0 {
            0.0
        } else {
            (self.progress as f32 / duration as f32).clamp(0.0, 1.0)
        };
        slider(0.0..=1.0, fraction, Message::Seek)
            .step(0.0001_f32)
            .height(14)
            .on_release(Message::CommitSeek)
            .style(theme::range(self.accent()))
            .into()
    }

    /// Shuffle, previous, play, next and repeat. The play button spins while
    /// Spotify is still starting the track.
    fn controls<'a>(&'a self) -> View<'a> {
        let accent = self.accent();
        let tint = |on: bool| if on { accent } else { theme::SOFT };
        let busy = self.loading.is_some() || self.play_pending;
        let glyph: View<'a> = if busy {
            icons::icon("spinner", &theme::hex(theme::INK), 20.0)
                .rotation(Radians(self.spin()))
                .into()
        } else {
            icons::element(
                if self.playing { "pause" } else { "play" },
                &theme::hex(theme::INK),
                18.0,
            )
        };
        let play = button(container(glyph).center_x(FILL).center_y(FILL))
            .width(38)
            .height(38)
            .padding(0)
            .style(theme::play_control)
            .on_press(Message::Toggle);
        row![
            icon_button("shuffle", tint(self.shuffle), 18.0, 32.0, Message::Shuffle),
            icon_button("previous", theme::SOFT, 19.0, 32.0, Message::Previous),
            play,
            icon_button("next", theme::SOFT, 19.0, 32.0, Message::Next),
            icon_button(
                if self.repeat == "track" {
                    "repeat_one"
                } else {
                    "repeat"
                },
                tint(self.repeat != "off"),
                18.0,
                32.0,
                Message::Repeat
            ),
        ]
        .spacing(12)
        .align_y(Vertical::Center)
        .into()
    }

    fn footer(&self, m: Metrics) -> View<'_> {
        let current = self.current.as_ref();
        let side = (m.width * 0.28).clamp(230.0, 420.0);
        let mut track = row![].spacing(12).align_y(Vertical::Center);
        if let Some(item) = current {
            track = track.push(self.artwork(item, 58.0, 6.0));
        }
        if let Some(item) = current {
            track = track.push(
                column![
                    self.song(item, 13.0),
                    self.artists(item, 11.0, theme::MUTED)
                ]
                .width(FILL),
            );
        } else {
            track = track.push(Space::new().width(FILL));
        }
        if let Some(item) = current {
            track = track.push(self.heart(item, 34.0));
        }
        let track: View<'_> = match current {
            Some(item) => mouse_area(track)
                .on_right_press(Message::OpenMenu(Target::Track(item.clone())))
                .into(),
            None => track.into(),
        };
        let time = |value: u64| {
            container(label(backend::duration(value), 11.0, DIM))
                .width(38)
                .align_x(Horizontal::Center)
        };
        let center = column![
            self.controls(),
            row![
                time(self.progress),
                self.seek_bar(),
                time(current.map_or(0, |i| i.duration))
            ]
            .spacing(8)
            .align_y(Vertical::Center)
        ]
        .spacing(4)
        .align_x(Horizontal::Center)
        .max_width(720);
        let mut tools = row![].spacing(6).align_y(Vertical::Center);
        tools = tools.push(icon_button(
            "lyrics",
            if self.page == Page::Lyrics {
                self.accent()
            } else {
                theme::SOFT
            },
            19.0,
            34.0,
            Message::ToggleLyrics,
        ));
        if m.width >= 1000.0 {
            tools = tools.push(icon_button(
                "panel",
                if self.panel_open {
                    self.accent()
                } else {
                    theme::SOFT
                },
                19.0,
                34.0,
                Message::Panel,
            ));
        }
        let device = self.devices.iter().find(|d| d.name == self.device_name);
        let kind = Device {
            kind: self.device_kind.clone(),
            ..Default::default()
        };
        let device_icon = device.map_or_else(|| kind.icon(), Device::icon);
        tools = tools
            .push(icon_button(
                device_icon,
                if self.device_name.is_empty() {
                    theme::SOFT
                } else {
                    self.accent()
                },
                20.0,
                34.0,
                Message::OpenMenu(Target::Devices),
            ))
            .push(icon_button(
                if self.volume > 0.0 { "volume" } else { "mute" },
                theme::SOFT,
                18.0,
                30.0,
                Message::Mute,
            ))
            .push(
                slider(0.0..=1.0, self.volume, Message::Volume)
                    .step(0.01_f32)
                    .height(14)
                    .width(if m.width >= 1000.0 { 104.0 } else { 72.0 })
                    .on_release(Message::CommitVolume)
                    .style(theme::range(self.accent())),
            );
        let mut tools = column![tools].spacing(1).align_x(Horizontal::Right);
        if !self.device_name.is_empty() {
            tools = tools.push(label(
                format!("Gra na: {}", self.device_name),
                11.0,
                self.accent(),
            ));
        }
        container(
            row![
                container(track).width(side).clip(true),
                container(center).width(FILL).center_x(FILL),
                container(tools).width(side).align_x(Horizontal::Right),
            ]
            .spacing(12)
            .align_y(Vertical::Center),
        )
        .padding([0, 16])
        .width(FILL)
        .height(FOOTER)
        .align_y(Vertical::Center)
        .into()
    }

    /// Timed lyrics that the user has scrolled away from the sung line.
    pub(crate) fn lyrics_adrift(&self) -> bool {
        self.page == Page::Lyrics
            && self.words.as_ref().is_some_and(|words| {
                !words.following
                    && self.current.as_ref().is_some_and(|i| i.uri == words.uri)
                    && matches!(&words.result, Some(Ok(Some(found))) if found.synced)
            })
    }

    /// Left and right edge of the main panel.
    fn main_span(&self) -> (f32, f32) {
        let m = self.metrics();
        let left = GAP + m.side + GAP;
        let right = if m.right > 1.0 { m.right + GAP } else { 0.0 };
        (left, m.width - GAP - right)
    }

    pub(crate) fn over_main(&self, at: Point) -> bool {
        let (left, right) = self.main_span();
        (left..=right).contains(&at.x) && (TOPBAR..=self.window.height - FOOTER).contains(&at.y)
    }

    pub(crate) fn over_scrollbar(&self, at: Point) -> bool {
        self.over_main(at) && at.x >= self.main_span().1 - 14.0
    }

    /// The height given to a line, with room for the rows it wraps into. The
    /// height is fixed so that the page can be scrolled to any line.
    fn lyrics_height(line: &str, width: f32) -> f32 {
        let per_row = (width / (LYRIC * 0.62)).max(1.0);
        let rows = (line.chars().count() as f32 / per_row).ceil().max(1.0);
        rows * LYRIC * 1.3 + 16.0
    }

    /// Scroll position that puts a line a third of the way down the panel.
    pub(crate) fn lyrics_offset(&self, line: usize) -> f32 {
        let m = self.metrics();
        let Some(Some(Ok(Some(found)))) = self.words.as_ref().map(|words| &words.result) else {
            return 0.0;
        };
        let above: f32 = found
            .lines
            .iter()
            .take(line)
            .map(|line| Self::lyrics_height(&line.text, m.content()))
            .sum();
        (above + LYRICS_HEAD - (m.height - TOPBAR - FOOTER) / 3.0).max(0.0)
    }

    fn lyrics_page(&self, m: Metrics) -> View<'_> {
        let Some(item) = self.current.as_ref().filter(|item| item.is_track()) else {
            return empty("Włącz utwór, aby zobaczyć tekst.");
        };
        let Some(words) = self.words.as_ref().filter(|words| words.uri == item.uri) else {
            return empty("Zaloguj się, aby zobaczyć tekst.");
        };
        let found = match &words.result {
            None => return empty("Szukam tekstu…"),
            Some(Err(error)) => {
                return column![
                    empty(error),
                    secondary_button("Spróbuj ponownie", Some(Message::LyricsRetry))
                ]
                .spacing(12)
                .into();
            }
            Some(Ok(None)) => return empty("Nie znaleziono tekstu tego utworu."),
            Some(Ok(Some(found))) => found,
        };
        let sung = found.line_at(self.progress);
        let note = if found.synced {
            format!("Tekst: {}", found.source)
        } else {
            format!("Tekst bez synchronizacji: {}", found.source)
        };
        let mut page = column![
            container(label(note, 12.0, theme::MUTED))
                .height(LYRICS_HEAD)
                .width(FILL)
        ];
        // The colours of the newly sung line and the one before it fade over.
        let fade = if self.preferences.animations {
            (self
                .now
                .saturating_duration_since(words.changed)
                .as_secs_f32()
                / 0.35)
                .min(1.0)
        } else {
            1.0
        };
        let ahead = Color {
            a: 0.45,
            ..theme::TEXT
        };
        for (n, lyric) in found.lines.iter().enumerate() {
            let color = match sung {
                _ if !found.synced => theme::SOFT,
                Some(sung) if n == sung => blend(ahead, theme::TEXT, fade),
                Some(sung) if n + 1 == sung => blend(theme::TEXT, theme::MUTED, fade),
                Some(sung) if n < sung => theme::MUTED,
                _ => ahead,
            };
            let words = if lyric.text.is_empty() {
                "♪"
            } else {
                lyric.text.as_str()
            };
            let height = Self::lyrics_height(&lyric.text, m.content());
            let entry = button(strong(words, LYRIC, Weight::Bold, color).width(FILL))
                .padding([8, 0])
                .width(FILL)
                .height(height)
                .style(theme::link(color))
                .on_press_maybe(found.synced.then_some(Message::SeekTo(lyric.at)));
            page = page.push(entry);
        }
        // Room to bring the last lines up to where the others are read.
        page.push(Space::new().height((m.height * 0.5).max(120.0)))
            .into()
    }

    fn dialog<'a>(&'a self, modal: &'a Modal) -> View<'a> {
        let accent = self.accent();
        let paragraph = |value: &'static str| label(value, 13.0, theme::MUTED);
        let wide = |value: &'static str, message: Option<Message>| -> View<'a> {
            button(
                text(value)
                    .size(12)
                    .font(theme::semibold())
                    .width(FILL)
                    .align_x(Horizontal::Center),
            )
            .width(FILL)
            .padding([11, 20])
            .style(theme::primary(accent, 24.0))
            .on_press_maybe(message)
            .into()
        };
        let (title, body): (&'a str, View<'a>) = match modal {
            Modal::Connect => (
                "Połącz ze Spotify",
                column![
                    paragraph(
                        "Logowanie Spotify otworzy się w przeglądarce. Po zatwierdzeniu wróć do Sonvyr."
                    ),
                    wide(
                        if self.busy {
                            "Logowanie…"
                        } else {
                            "Połącz konto"
                        },
                        (!self.busy).then_some(Message::Login)
                    )
                ]
                .spacing(16)
                .into(),
            ),
            Modal::Key => (
                "Klucz Soloist",
                column![
                    paragraph(
                        "Wygeneruj własny klucz na koncie Premium i wklej go poniżej. Sonvyr przekazuje go wyłącznie do Soloist."
                    ),
                    text_input("Prywatny klucz API", &self.soloist_key)
                        .secure(true)
                        .on_input(Message::SoloistKey)
                        .on_submit(Message::SoloistSave)
                        .padding(10)
                        .size(13)
                        .style(theme::field),
                    secondary_button("Uzyskaj klucz Soloist", Some(Message::SoloistDashboard)),
                    wide(
                        "Zapisz klucz",
                        (!self.soloist_key.trim().is_empty() && !self.soloist_busy)
                            .then_some(Message::SoloistSave)
                    )
                ]
                .spacing(12)
                .into(),
            ),
            Modal::NewPlaylist => (
                "Nowa playlista",
                column![
                    text_input("Wpisz nazwę", &self.playlist_name)
                        .on_input(Message::PlaylistName)
                        .on_submit(Message::CreatePlaylist)
                        .padding(10)
                        .size(13)
                        .style(theme::field),
                    wide("Zapisz", Some(Message::CreatePlaylist))
                ]
                .spacing(14)
                .into(),
            ),
            Modal::AddMix => (
                "Playlista z linku",
                column![
                    paragraph(
                        "W aplikacji Spotify otwórz np. Discover Weekly, wybierz Udostępnij → Kopiuj link i wklej go tutaj."
                    ),
                    text_input("https://open.spotify.com/playlist/…", &self.mix_link)
                        .on_input(Message::MixLink)
                        .on_submit(Message::AddMix)
                        .padding(10)
                        .size(13)
                        .style(theme::field),
                    wide("Dodaj", Some(Message::AddMix))
                ]
                .spacing(14)
                .into(),
            ),
            Modal::DeviceName => (
                "Nazwa urządzenia",
                column![
                    text_input("Wpisz nazwę", &self.device_name_input)
                        .on_input(Message::DeviceNameInput)
                        .on_submit(Message::SaveDeviceName)
                        .padding(10)
                        .size(13)
                        .style(theme::field),
                    wide("Zapisz", Some(Message::SaveDeviceName))
                ]
                .spacing(14)
                .into(),
            ),
        };
        container(
            column![
                row![
                    container(strong(title, 22.0, Weight::Bold, theme::TEXT)).width(FILL),
                    icon_button("close", theme::SOFT, 18.0, 34.0, Message::Dismiss)
                ]
                .spacing(8)
                .align_y(Vertical::Center),
                body
            ]
            .spacing(14),
        )
        .width(440)
        .padding(23)
        .style(|_| theme::raised(18.0))
        .into()
    }
}

/// Invisible strips and corners that resize the frameless window.
fn edges() -> [(Direction, Length, Length, Horizontal, Vertical); 8] {
    const EDGE: f32 = 5.0;
    const CORNER: f32 = 10.0;
    let side = Length::Fixed(EDGE);
    let corner = Length::Fixed(CORNER);
    use Horizontal::{Center as Middle, Left, Right};
    [
        (Direction::North, FILL, side, Middle, Vertical::Top),
        (Direction::South, FILL, side, Middle, Vertical::Bottom),
        (Direction::West, side, FILL, Left, Vertical::Center),
        (Direction::East, side, FILL, Right, Vertical::Center),
        (Direction::NorthWest, corner, corner, Left, Vertical::Top),
        (Direction::NorthEast, corner, corner, Right, Vertical::Top),
        (Direction::SouthWest, corner, corner, Left, Vertical::Bottom),
        (
            Direction::SouthEast,
            corner,
            corner,
            Right,
            Vertical::Bottom,
        ),
    ]
}

fn thin_bar() -> scrollable::Direction {
    scrollable::Direction::Vertical(scrollable::Scrollbar::new().width(5).scroller_width(5))
}

fn nav_update<'a>(rail: bool) -> View<'a> {
    button(
        row![
            icons::element("repeat", "#171023", 17.0),
            strong(
                if rail { "" } else { "Zaktualizuj" },
                12.0,
                Weight::Semibold,
                theme::INK
            )
        ]
        .spacing(8)
        .align_y(Vertical::Center),
    )
    .width(FILL)
    .padding([9, 16])
    .style(theme::primary(theme::accent("lavender"), 8.0))
    .on_press(Message::OpenSettings(SettingsTab::About))
    .into()
}

fn empty<'a>(value: &'a str) -> View<'a> {
    container(
        column![
            icons::element("search", "#b9bfd2", 32.0),
            label(value, 13.0, theme::MUTED)
        ]
        .spacing(12)
        .align_x(Horizontal::Center),
    )
    .padding([60, 20])
    .center_x(FILL)
    .into()
}

/// A titled card of settings, one per row.
fn section<'a>(title: &'a str, rows: Vec<(&'a str, String, View<'a>)>) -> View<'a> {
    let mut card = column![];
    for (n, (name, description, control)) in rows.into_iter().enumerate() {
        if n > 0 {
            card = card.push(divider());
        }
        card = card.push(
            row![
                column![
                    strong(name, 14.0, Weight::Semibold, theme::TEXT),
                    label(description, 12.0, theme::MUTED)
                ]
                .spacing(3)
                .width(FILL),
                control
            ]
            .spacing(14)
            .padding([14, 0])
            .align_y(Vertical::Center),
        );
    }
    column![
        heading(title),
        container(card).width(FILL).padding([2, 18]).style(|_| {
            theme::fill(
                rgba(255, 255, 255, 11).into(),
                theme::border(theme::CLEAR, 10.0),
            )
        })
    ]
    .spacing(12)
    .into()
}

fn switch<'a>(on: bool, accent: Color, message: Message) -> View<'a> {
    let knob = container(Space::new().width(18).height(18)).style(|_| {
        theme::fill(
            rgba(241, 234, 251, 255).into(),
            theme::border(theme::CLEAR, 9.0),
        )
    });
    button(container(knob).width(36).align_x(if on {
        Horizontal::Right
    } else {
        Horizontal::Left
    }))
    .padding(3)
    .style(move |_, _| button::Style {
        background: Some(if on { accent } else { rgba(66, 59, 81, 255) }.into()),
        border: theme::border(theme::CLEAR, 12.0),
        ..Default::default()
    })
    .on_press(message)
    .into()
}
