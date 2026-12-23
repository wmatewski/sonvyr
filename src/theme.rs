//! Themes, colours and widget styles.
use std::sync::atomic::{AtomicUsize, Ordering};

use iced::{
    Background, Border, Color, Degrees, Font, Shadow, Theme, Vector, font,
    gradient::Linear,
    overlay::menu,
    widget::{button, container, pick_list, scrollable, slider, text_input},
};

pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Color {
    Color {
        r: r as f32 / 255.0,
        g: g as f32 / 255.0,
        b: b as f32 / 255.0,
        a: a as f32 / 255.0,
    }
}

pub const TEXT: Color = rgba(255, 255, 255, 255);
pub const MUTED: Color = rgba(170, 173, 185, 255);
pub const SOFT: Color = rgba(216, 218, 228, 255);
pub const INK: Color = rgba(12, 12, 16, 255);
pub const LINE: Color = rgba(255, 255, 255, 24);
pub const ROW: Color = rgba(255, 255, 255, 22);
pub const CLEAR: Color = Color::TRANSPARENT;

/// The surfaces of one theme.
pub struct Palette {
    pub id: &'static str,
    pub name: &'static str,
    /// Window background.
    pub base: Color,
    /// Sidebar, content and now-playing columns.
    pub panel: Color,
    /// Menus and dialogs.
    pub raised: Color,
    /// Whether the blurred landscape shows behind the panels.
    pub glass: bool,
}

pub const THEMES: [Palette; 5] = [
    Palette {
        id: "dark",
        name: "Ciemny",
        base: rgba(0, 0, 0, 255),
        panel: rgba(18, 18, 18, 255),
        raised: rgba(40, 40, 40, 255),
        glass: false,
    },
    Palette {
        id: "black",
        name: "Czerń OLED",
        base: rgba(0, 0, 0, 255),
        panel: rgba(0, 0, 0, 255),
        raised: rgba(24, 24, 24, 255),
        glass: false,
    },
    Palette {
        id: "graphite",
        name: "Grafit",
        base: rgba(22, 24, 29, 255),
        panel: rgba(32, 35, 42, 255),
        raised: rgba(47, 51, 61, 255),
        glass: false,
    },
    Palette {
        id: "midnight",
        name: "Północ",
        base: rgba(20, 27, 49, 255),
        panel: rgba(13, 16, 32, 180),
        raised: rgba(48, 55, 82, 252),
        glass: true,
    },
    Palette {
        id: "plum",
        name: "Śliwka",
        base: rgba(40, 35, 56, 255),
        panel: rgba(23, 16, 35, 186),
        raised: rgba(62, 48, 82, 252),
        glass: true,
    },
];

pub const ACCENTS: [(&str, &str, Color); 7] = [
    ("green", "Zieleń", rgba(30, 215, 96, 255)),
    ("mint", "Mięta", rgba(134, 220, 194, 255)),
    ("blue", "Błękit", rgba(105, 176, 255, 255)),
    ("lavender", "Lawenda", rgba(188, 155, 234, 255)),
    ("rose", "Róża", rgba(240, 140, 192, 255)),
    ("coral", "Koral", rgba(255, 122, 104, 255)),
    ("amber", "Bursztyn", rgba(255, 190, 72, 255)),
];

/// The chosen theme and accent, read by the widget styles.
static THEME: AtomicUsize = AtomicUsize::new(0);
static ACCENT: AtomicUsize = AtomicUsize::new(0);

pub fn set(theme: &str, accent_name: &str) {
    let theme = THEMES.iter().position(|p| p.id == theme).unwrap_or(0);
    let accent = ACCENTS.iter().position(|a| a.0 == accent_name).unwrap_or(0);
    THEME.store(theme, Ordering::Relaxed);
    ACCENT.store(accent, Ordering::Relaxed);
}

pub fn palette() -> &'static Palette {
    &THEMES[THEME.load(Ordering::Relaxed)]
}

pub fn accent(name: &str) -> Color {
    ACCENTS
        .iter()
        .find(|a| a.0 == name)
        .map_or(ACCENTS[0].2, |a| a.2)
}

fn current_accent() -> Color {
    ACCENTS[ACCENT.load(Ordering::Relaxed)].2
}

pub fn hex(color: Color) -> String {
    let [r, g, b, _] = color.into_rgba8();
    format!("#{r:02x}{g:02x}{b:02x}")
}

fn mix(a: Color, b: Color, t: f32) -> Color {
    Color {
        r: a.r + (b.r - a.r) * t,
        g: a.g + (b.g - a.g) * t,
        b: a.b + (b.b - a.b) * t,
        a: a.a,
    }
}

pub fn font(weight: font::Weight) -> Font {
    Font {
        weight,
        ..Font::with_name("Segoe UI")
    }
}
pub fn regular() -> Font {
    font(font::Weight::Normal)
}
pub fn semibold() -> Font {
    font(font::Weight::Semibold)
}

/// CSS-style gradient: angle in degrees and (offset, colour) stops.
pub fn gradient(angle: f32, stops: &[(f32, Color)]) -> Background {
    let mut linear = Linear::new(Degrees(angle));
    for (offset, color) in stops {
        linear = linear.add_stop(*offset, *color);
    }
    Background::Gradient(linear.into())
}

pub fn border(color: Color, radius: f32) -> Border {
    Border {
        color,
        width: 1.0,
        radius: radius.into(),
    }
}

pub fn fill(background: Background, border: Border) -> container::Style {
    container::Style {
        background: Some(background),
        border,
        ..Default::default()
    }
}

/// Menus and dialogs sit above busy content, so they are nearly opaque.
pub fn raised(radius: f32) -> container::Style {
    container::Style {
        shadow: Shadow {
            color: rgba(4, 8, 24, 120),
            offset: Vector::new(0.0, 24.0),
            blur_radius: 60.0,
        },
        ..fill(palette().raised.into(), border(LINE, radius))
    }
}

fn button_base(background: Option<Background>, text: Color, border: Border) -> button::Style {
    button::Style {
        background,
        text_color: text,
        border,
        ..Default::default()
    }
}

fn hovered(status: button::Status) -> bool {
    matches!(status, button::Status::Hovered | button::Status::Pressed)
}

/// Buttons without chrome that only light up on hover.
pub fn ghost(radius: f32) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        button_base(
            Some(Background::Color(if hovered(status) {
                rgba(255, 255, 255, 16)
            } else {
                CLEAR
            })),
            TEXT,
            border(CLEAR, radius),
        )
    }
}

pub fn row_button(selected: bool, radius: f32) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        button_base(
            Some(Background::Color(if selected || hovered(status) {
                ROW
            } else {
                CLEAR
            })),
            TEXT,
            border(CLEAR, radius),
        )
    }
}

/// The filled accent button and the sign-in actions.
pub fn primary(accent: Color, radius: f32) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let lift = if hovered(status) { 0.18 } else { 0.0 };
        let mut style = button_base(
            Some(Background::Color(mix(accent, Color::WHITE, lift))),
            INK,
            border(CLEAR, radius),
        );
        if matches!(status, button::Status::Disabled) {
            style.background = Some(Background::Color(rgba(255, 255, 255, 24)));
            style.text_color = MUTED;
        }
        style
    }
}

/// The white round play control of the player bar.
pub fn play_control(_: &Theme, status: button::Status) -> button::Style {
    let shade = if hovered(status) {
        rgba(255, 255, 255, 255)
    } else {
        rgba(232, 232, 236, 255)
    };
    button_base(Some(Background::Color(shade)), INK, border(CLEAR, 19.0))
}

pub fn secondary(radius: f32) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let disabled = matches!(status, button::Status::Disabled);
        button_base(
            Some(Background::Color(if hovered(status) {
                rgba(255, 255, 255, 26)
            } else {
                rgba(255, 255, 255, 10)
            })),
            if disabled { MUTED } else { TEXT },
            border(rgba(255, 255, 255, 41), radius),
        )
    }
}

pub fn chip(active: bool, accent: Color) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        button_base(
            Some(Background::Color(if active {
                accent
            } else if hovered(status) {
                rgba(255, 255, 255, 16)
            } else {
                CLEAR
            })),
            if active { INK } else { MUTED },
            border(if active { CLEAR } else { LINE }, 20.0),
        )
    }
}

pub fn search(_: &Theme, _: text_input::Status) -> text_input::Style {
    text_input::Style {
        background: Background::Color(CLEAR),
        border: border(CLEAR, 0.0),
        icon: MUTED,
        placeholder: rgba(193, 198, 214, 255),
        value: TEXT,
        selection: Color {
            a: 0.4,
            ..current_accent()
        },
    }
}

pub fn field(theme: &Theme, status: text_input::Status) -> text_input::Style {
    let focused = matches!(status, text_input::Status::Focused { .. });
    text_input::Style {
        background: Background::Color(rgba(255, 255, 255, 10)),
        border: border(
            if focused {
                current_accent()
            } else {
                rgba(255, 255, 255, 40)
            },
            10.0,
        ),
        ..search(theme, status)
    }
}

/// White progress that turns to the accent, with a handle, under the pointer.
pub fn range(accent: Color) -> impl Fn(&Theme, slider::Status) -> slider::Style {
    move |_, status| {
        let idle = matches!(status, slider::Status::Active);
        slider::Style {
            rail: slider::Rail {
                backgrounds: (
                    Background::Color(if idle { TEXT } else { accent }),
                    Background::Color(rgba(255, 255, 255, 46)),
                ),
                width: 4.0,
                border: border(CLEAR, 2.0),
            },
            handle: slider::Handle {
                shape: slider::HandleShape::Circle {
                    radius: if idle { 0.01 } else { 6.0 },
                },
                background: Background::Color(TEXT),
                border_width: 0.0,
                border_color: CLEAR,
            },
        }
    }
}

pub fn scroll(theme: &Theme, status: scrollable::Status) -> scrollable::Style {
    let mut style = scrollable::default(theme, status);
    for rail in [&mut style.vertical_rail, &mut style.horizontal_rail] {
        rail.background = None;
        rail.border = border(CLEAR, 4.0);
        rail.scroller.background = Background::Color(rgba(184, 197, 237, 64));
        rail.scroller.border = border(CLEAR, 4.0);
    }
    style.container = container::Style::default();
    style
}

pub fn select(_: &Theme, _: pick_list::Status) -> pick_list::Style {
    pick_list::Style {
        text_color: TEXT,
        placeholder_color: MUTED,
        handle_color: MUTED,
        background: Background::Color(rgba(220, 231, 255, 12)),
        border: border(rgba(255, 255, 255, 34), 10.0),
    }
}

pub fn select_menu(_: &Theme) -> menu::Style {
    menu::Style {
        background: Background::Color(palette().raised),
        border: border(LINE, 10.0),
        text_color: TEXT,
        selected_text_color: INK,
        selected_background: Background::Color(current_accent()),
        shadow: Shadow::default(),
    }
}

/// The darker surfaces of the sidebar, content and now-playing columns.
pub fn panel(radius: f32) -> container::Style {
    let palette = palette();
    fill(
        Background::Color(palette.panel),
        border(
            if palette.glass {
                rgba(225, 233, 255, 22)
            } else {
                CLEAR
            },
            radius,
        ),
    )
}

/// Window buttons; closing turns red like every Windows title bar.
pub fn caption(danger: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        button_base(
            Some(Background::Color(match (hovered(status), danger) {
                (true, true) => rgba(196, 43, 28, 255),
                (true, false) => rgba(255, 255, 255, 22),
                _ => CLEAR,
            })),
            TEXT,
            border(CLEAR, 8.0),
        )
    }
}

/// Text that opens something, such as an artist's name: it brightens under the
/// pointer.
pub fn link(color: Color) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| button::Style {
        background: None,
        text_color: match status {
            button::Status::Hovered | button::Status::Pressed => Color::WHITE,
            _ => color,
        },
        ..Default::default()
    }
}
