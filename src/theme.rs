//! Colours and widget styles of the floating glass design.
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

pub const BASE: Color = rgba(20, 27, 49, 255);
pub const TEXT: Color = rgba(246, 247, 255, 255);
pub const MUTED: Color = rgba(185, 191, 210, 255);
pub const SOFT: Color = rgba(212, 216, 230, 255);
pub const INK: Color = rgba(23, 16, 35, 255);
pub const LINE: Color = rgba(255, 255, 255, 26);
pub const GLASS_BORDER: Color = rgba(225, 233, 255, 53);
pub const ROW: Color = rgba(228, 220, 255, 18);
pub const CLEAR: Color = Color::TRANSPARENT;

pub const LAVENDER: Color = rgba(188, 155, 234, 255);
pub const MINT: Color = rgba(134, 220, 194, 255);
pub const ROSE: Color = rgba(230, 158, 199, 255);

pub fn accent(name: &str) -> Color {
    match name {
        "mint" => MINT,
        "rose" => ROSE,
        _ => LAVENDER,
    }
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
        ..fill(
            gradient(
                145.0,
                &[(0.0, rgba(70, 79, 105, 250)), (1.0, rgba(39, 47, 71, 250))],
            ),
            border(GLASS_BORDER, radius),
        )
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

/// The filled accent button ("Odtwórz") and the round play control.
pub fn primary(accent: Color, radius: f32) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let lift = if hovered(status) { 0.10 } else { 0.0 };
        let mut style = button_base(
            Some(gradient(
                145.0,
                &[
                    (0.0, mix(accent, Color::WHITE, 0.24 + lift)),
                    (1.0, mix(accent, rgba(120, 80, 190, 255), 0.22 - lift)),
                ],
            )),
            INK,
            border(rgba(233, 215, 255, 50), radius),
        );
        if matches!(status, button::Status::Disabled) {
            style.background = Some(Background::Color(rgba(255, 255, 255, 24)));
            style.text_color = MUTED;
        }
        style
    }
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

pub fn settings_nav(active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        button_base(
            Some(Background::Color(if active {
                rgba(228, 216, 255, 22)
            } else if hovered(status) {
                rgba(255, 255, 255, 12)
            } else {
                CLEAR
            })),
            if active {
                rgba(245, 234, 255, 255)
            } else {
                rgba(199, 205, 221, 255)
            },
            border(CLEAR, 16.0),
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
        selection: rgba(188, 155, 234, 100),
    }
}

pub fn field(theme: &Theme, status: text_input::Status) -> text_input::Style {
    let focused = matches!(status, text_input::Status::Focused { .. });
    text_input::Style {
        background: Background::Color(rgba(255, 255, 255, 10)),
        border: border(
            if focused {
                LAVENDER
            } else {
                rgba(255, 255, 255, 40)
            },
            10.0,
        ),
        ..search(theme, status)
    }
}

pub fn range(accent: Color) -> impl Fn(&Theme, slider::Status) -> slider::Style {
    move |_, status| {
        let radius = if matches!(status, slider::Status::Active) {
            6.0
        } else {
            7.0
        };
        slider::Style {
            rail: slider::Rail {
                backgrounds: (
                    Background::Color(accent),
                    Background::Color(rgba(211, 217, 238, 48)),
                ),
                width: 3.0,
                border: border(CLEAR, 2.0),
            },
            handle: slider::Handle {
                shape: slider::HandleShape::Circle { radius },
                background: Background::Color(rgba(238, 233, 255, 255)),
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
        background: Background::Color(rgba(48, 55, 82, 255)),
        border: border(GLASS_BORDER, 10.0),
        text_color: TEXT,
        selected_text_color: INK,
        selected_background: Background::Color(LAVENDER),
        shadow: Shadow::default(),
    }
}

/// The darker surfaces of the sidebar, content and now-playing columns.
pub fn panel(radius: f32) -> container::Style {
    fill(
        Background::Color(rgba(13, 16, 32, 176)),
        border(rgba(225, 233, 255, 22), radius),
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
