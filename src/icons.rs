use iced::{Element, widget::svg};
use std::{
    collections::HashMap,
    sync::{Mutex, OnceLock},
};
static CACHE: OnceLock<Mutex<HashMap<String, svg::Handle>>> = OnceLock::new();

const HEART: &str = "M20.8 4.6a5.5 5.5 0 0 0-7.8 0L12 5.7l-1.1-1.1a5.5 5.5 0 0 0-7.8 7.8L12 21l8.8-8.6a5.5 5.5 0 0 0 0-7.8z";

pub fn icon(name: &str, color: &str, size: f32) -> svg::Svg<'static> {
    let key = format!("{name}/{color}");
    let mut cache = CACHE
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .unwrap();
    if let Some(handle) = cache.get(&key) {
        return svg::Svg::new(handle.clone()).width(size).height(size);
    }
    let heart = format!(r#"<path d="{HEART}"/>"#);
    let heart_on = format!(r#"<path d="{HEART}" fill="COLOR" fill-opacity="0.22"/>"#);
    let path = match name {
        "home" => r#"<path d="m3 10 9-7 9 7v11h-7v-7h-4v7H3z"/>"#,
        "search" => r#"<circle cx="10" cy="10" r="7"/><path d="m15 15 6 6"/>"#,
        "library" => r#"<path d="M4 3v18M9 3v18m5-18 6 17"/>"#,
        "heart" => &heart,
        "heart_on" => &heart_on,
        "clock" => r#"<circle cx="12" cy="12" r="9"/><path d="M12 6v6l4 2"/>"#,
        "settings" => {
            r#"<path d="m9 3-1 3-3 1-2 4 2 3 1 4 4 1 3 2 4-2 1-4 3-3-2-4-4-1-2-4z"/><circle cx="12" cy="12" r="3"/>"#
        }
        "play" => r#"<path d="m8 4 12 8-12 8z" fill="COLOR"/>"#,
        "pause" => r#"<path d="M8 5h2v14H8zM15 5h2v14h-2z" fill="COLOR"/>"#,
        "next" => r#"<path d="m5 5 10 7-10 7zM19 5v14"/>"#,
        "previous" => r#"<path d="m19 5-10 7 10 7zM5 5v14"/>"#,
        "shuffle" => {
            r#"<path d="M3 6h3c6 0 6 12 12 12h3m-4-4 4 4-4 4M3 18h3c2 0 3-1 4-3m4-6c1-2 2-3 4-3h3m-4-4 4 4-4 4"/>"#
        }
        "repeat" => r#"<path d="M3 11V7h16l-3-3m5 9v4H5l3 3"/>"#,
        "volume" => r#"<path d="M3 9h4l5-5v16l-5-5H3zM16 8c3 2 3 6 0 8m3-11c5 4 5 10 0 14"/>"#,
        "devices" => r#"<rect x="3" y="3" width="18" height="13" rx="2"/><path d="M8 21h8m-4-5v5"/>"#,
        "more" => {
            r#"<circle cx="4" cy="12" r="1"/><circle cx="12" cy="12" r="1"/><circle cx="20" cy="12" r="1"/>"#
        }
        "chevron" => r#"<path d="m6 9 6 6 6-6"/>"#,
        "close" => r#"<path d="m6 6 12 12M6 18 18 6"/>"#,
        "plus" => r#"<path d="M11 4h2v7h7v2h-7v7h-2v-7H4v-2h7z" fill="COLOR" stroke="none"/>"#,
        "check" => r#"<path d="m5 12 4 4L20 5"/>"#,
        "profile" => r#"<circle cx="12" cy="8" r="4"/><path d="M4 21v-2a8 8 0 0 1 16 0v2"/>"#,
        "logout" => r#"<path d="M9 3H4v18h5M9 12h12m-5-5 5 5-5 5"/>"#,
        "minimize" => r#"<path d="M5 12h14"/>"#,
        "maximize" => r#"<rect x="5" y="5" width="14" height="14" rx="2"/>"#,
        "restore" => r#"<rect x="4" y="8" width="12" height="12" rx="2"/><path d="M8 8V6a2 2 0 0 1 2-2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2h-2"/>"#,
        "back" => r#"<path d="m15 5-7 7 7 7"/>"#,
        "forward" => r#"<path d="m9 5 7 7-7 7"/>"#,
        "spinner" => r#"<path d="M12 3a9 9 0 1 1-9 9" stroke-width="2.4"/>"#,
        "panel" => r#"<rect x="3" y="4" width="18" height="16" rx="2"/><path d="M15 4v16"/>"#,
        "queue" => r#"<path d="M4 6h16M4 11h16M4 16h9m4-1v6l4-3z"/>"#,
        "link" => r#"<path d="M10 14a4 4 0 0 0 6 0l3-3a4 4 0 0 0-6-6l-1 1m2 4a4 4 0 0 0-6 0l-3 3a4 4 0 0 0 6 6l1-1"/>"#,
        "album" => r#"<circle cx="12" cy="12" r="9"/><circle cx="12" cy="12" r="2.5"/>"#,
        "mark" => {
            r#"<g transform="rotate(-18 12 12)"><path d="M3 7c3-3 6-2 9 0s6 3 9 0M3 12.5c3-3 6-2 9 0s6 3 9 0M3 18c3-3 6-2 9 0s6 3 9 0"/></g>"#
        }
        _ => r#"<circle cx="12" cy="12" r="8"/>"#,
    }
    .replace("COLOR", color);
    let svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="{color}" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round">{path}</svg>"#
    );
    let handle = svg::Handle::from_memory(svg.into_bytes());
    cache.insert(key, handle.clone());
    svg::Svg::new(handle).width(size).height(size)
}

pub fn element<'a, M: 'a>(name: &str, color: &str, size: f32) -> Element<'a, M> {
    icon(name, color, size).into()
}
