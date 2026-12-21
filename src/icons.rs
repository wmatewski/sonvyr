use iced::{Element, widget::svg};
use std::{
    collections::HashMap,
    sync::{Mutex, OnceLock},
};
static CACHE: OnceLock<Mutex<HashMap<String, svg::Handle>>> = OnceLock::new();

pub fn icon(name: &str, color: &str, size: f32) -> svg::Svg<'static> {
    let key = format!("{name}/{color}");
    let mut cache = CACHE
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .unwrap();
    if let Some(handle) = cache.get(&key) {
        return svg::Svg::new(handle.clone()).width(size).height(size);
    }
    let path = match name {
        "volume" => r#"<path d="M11 4 6 8H3v8h3l5 4zM15 8c3 2 3 6 0 8M18 5c5 4 5 10 0 14"/>"#,
        "arrow" => r#"<path d="m9 5 7 7-7 7"/>"#,
        "user" => r#"<circle cx="12" cy="8" r="4"/><path d="M4 21v-2a8 8 0 0 1 16 0v2"/>"#,
        "download" => r#"<path d="M12 3v12m-5-5 5 5 5-5M4 16v5h16v-5"/>"#,
        "key" => r#"<circle cx="8" cy="8" r="5"/><path d="m12 12 9 9m-5-5 3-3m-6 0 3-3"/>"#,
        "home" => r#"<path d="m3 10 9-7 9 7v10H3z"/><path d="M9 20v-7h6v7"/>"#,
        "search" => r#"<circle cx="10.5" cy="10.5" r="6.5"/><path d="m16 16 5 5"/>"#,
        "library" => r#"<path d="M4 4v16M9 4v16m5-15 6 14"/>"#,
        "devices" => r#"<rect x="3" y="4" width="15" height="12" rx="2"/><path d="M7 20h8m-4-4v4"/><rect x="17" y="11" width="5" height="9" rx="1"/>"#,
        "queue" => r#"<path d="M3 6h13M3 11h13M3 16h8m6-4 5 4-5 4z"/>"#,
        "settings" => r#"<circle cx="12" cy="12" r="4"/><path d="m10 3 4 0 1 3 3 1 3 3-2 3 0 3-3 3-3-1-3 2-3-2-1-3-3-2 1-4 3-2z"/>"#,
        "play" => r#"<path d="m8 4 12 8-12 8z" fill="COLOR" stroke="none"/>"#,
        "pause" => r#"<path d="M8 5v14m8-14v14" stroke-width="4"/>"#,
        "next" => r#"<path d="m5 5 11 7-11 7z" fill="COLOR" stroke="none"/><path d="M19 5v14"/>"#,
        "previous" => r#"<path d="m19 5-11 7 11 7z" fill="COLOR" stroke="none"/><path d="M5 5v14"/>"#,
        "heart" => r#"<path d="M12 20 4.5 12.5C-1 6 8 1 12 8c4-7 13-2 7.5 4.5z"/>"#,
        "shuffle" => r#"<path d="M3 6h3c5 0 7 12 12 12h3m-4-4 4 4-4 4M3 18h3c2 0 4-3 5-5m3-4c1-2 2-3 4-3h3m-4-4 4 4-4 4"/>"#,
        "repeat" => r#"<path d="M4 10V7h15m-4-4 4 4-4 4M20 14v3H5m4-4-4 4 4 4"/>"#,
        "plus" => r#"<path d="M12 5v14M5 12h14"/>"#,
        "music" => r#"<path d="M9 18V6l11-3v12M9 10l11-3"/><ellipse cx="6" cy="19" rx="3" ry="2"/><ellipse cx="17" cy="16" rx="3" ry="2"/>"#,
        "check" => r#"<path d="m4 12 5 5L20 6"/>"#,
        "close" => r#"<path d="m6 6 12 12M18 6 6 18"/>"#,
        _ => r#"<circle cx="12" cy="12" r="8"/>"#,
    }.replace("COLOR", color);
    let svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="{color}" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">{path}</svg>"#
    );
    let handle = svg::Handle::from_memory(svg.into_bytes());
    cache.insert(key, handle.clone());
    svg::Svg::new(handle).width(size).height(size)
}

pub fn element(name: &str, color: &str, size: f32) -> Element<'static, crate::Message> {
    icon(name, color, size).into()
}
