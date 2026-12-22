//! Bundled artwork and the pre-blurred backdrop behind the glass panels.
//! The backdrop is blurred once, so translucent panels need no live blur.
use iced::widget::image::Handle;

const HERO: &[u8] = include_bytes!("../assets/ui/hero.jpg");

pub fn hero() -> Handle {
    let pixels = ::image::load_from_memory(HERO)
        .expect("Bundled hero artwork")
        .into_rgba8();
    Handle::from_rgba(pixels.width(), pixels.height(), pixels.into_raw())
}

pub fn backdrop(plum: bool) -> Handle {
    const WIDTH: u32 = 320;
    const HEIGHT: u32 = 205;
    let mut pixels = ::image::load_from_memory(HERO)
        .expect("Bundled hero artwork")
        .resize_to_fill(WIDTH, HEIGHT, ::image::imageops::FilterType::Triangle)
        .into_rgba8();
    let base: [f32; 3] = if plum {
        [40.0, 35.0, 56.0]
    } else {
        [20.0, 27.0, 49.0]
    };
    let saturation = if plum { 0.6 } else { 0.7 };
    for (x, y, pixel) in pixels.enumerate_pixels_mut() {
        // linear-gradient(120deg, #1028477a, #2c244c60)
        let t =
            ((x as f32 / WIDTH as f32) * 0.75 + (y as f32 / HEIGHT as f32) * 0.25).clamp(0.0, 1.0);
        let tint = [16.0 + 28.0 * t, 40.0 - 4.0 * t, 71.0 + 5.0 * t];
        let alpha = 0.48 - 0.10 * t;
        let mut rgb = [0.0f32; 3];
        for c in 0..3 {
            rgb[c] = f32::from(pixel[c]) * (1.0 - alpha) + tint[c] * alpha;
        }
        let gray = 0.21 * rgb[0] + 0.72 * rgb[1] + 0.07 * rgb[2];
        for value in &mut rgb {
            *value = gray + (*value - gray) * saturation;
        }
        if plum {
            rgb = [rgb[0] * 1.14, rgb[1] * 0.95, rgb[2]];
        }
        for c in 0..3 {
            pixel[c] = rgb[c].clamp(0.0, 255.0) as u8;
        }
    }
    let mut blurred = ::image::imageops::fast_blur(&pixels, 14.0);
    for (_, _, pixel) in blurred.enumerate_pixels_mut() {
        for c in 0..3 {
            pixel[c] = (base[c] * 0.4 + f32::from(pixel[c]) * 0.6).round() as u8;
        }
        pixel[3] = 255;
    }
    Handle::from_rgba(WIDTH, HEIGHT, blurred.into_raw())
}
