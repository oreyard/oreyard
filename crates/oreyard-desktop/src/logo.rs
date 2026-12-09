//! The Oreyard logo, the ore block, in the app: next to the name, on the welcome screen, as
//! the window's icon and in the system tray.
//!
//! The PNGs in `assets/logo` are made from the brand's `oreyard-mark-dark-bg.svg` (the
//! version with lighter sides, for dark backgrounds) with
//! `rsvg-convert -w N -h N oreyard-mark-dark-bg.svg -o oreyard-N.png`.

use std::sync::{Arc, LazyLock};

use gpui::{Image, ImageFormat, IntoElement, Styled, img, px};

const PNG_32: &[u8] = include_bytes!("../assets/logo/oreyard-32.png");
const PNG_64: &[u8] = include_bytes!("../assets/logo/oreyard-64.png");
const PNG_128: &[u8] = include_bytes!("../assets/logo/oreyard-128.png");
const PNG_256: &[u8] = include_bytes!("../assets/logo/oreyard-256.png");

// Made once, the first time they're drawn.
static SMALL: LazyLock<Arc<Image>> =
    LazyLock::new(|| Arc::new(Image::from_bytes(ImageFormat::Png, PNG_64.to_vec())));
static LARGE: LazyLock<Arc<Image>> =
    LazyLock::new(|| Arc::new(Image::from_bytes(ImageFormat::Png, PNG_256.to_vec())));

/// The logo, `size` pixels wide and tall. The picture used has at least twice the pixels, so
/// it stays sharp on high-resolution screens.
pub fn mark(size: f32) -> impl IntoElement {
    let picture = if size <= 32. { &SMALL } else { &LARGE };
    img(Arc::clone(picture)).size(px(size)).flex_none()
}

/// The window's icon (used on X11; on Wayland the desktop finds it through the app's
/// `.desktop` file instead).
pub fn window_icon() -> Option<Arc<image::RgbaImage>> {
    decode(PNG_128).map(Arc::new)
}

/// The tray icon in two sizes; the tray picks the one that fits. Pixels in ARGB, as the
/// tray wants them. With `on`, a green dot in the corner says a server is running, like the
/// dot on a server's icon in the sidebar.
#[cfg(target_os = "linux")]
pub fn tray_icons(on: bool) -> Vec<ksni::Icon> {
    [PNG_32, PNG_64]
        .into_iter()
        .filter_map(decode)
        .map(|mut picture| {
            if on {
                draw_dot(&mut picture);
            }
            let (width, height) = picture.dimensions();
            let data = picture
                .pixels()
                .flat_map(|pixel| {
                    let [r, g, b, a] = pixel.0;
                    [a, r, g, b]
                })
                .collect();
            ksni::Icon {
                width: width as i32,
                height: height as i32,
                data,
            }
        })
        .collect()
}

/// A green dot in the bottom-right corner, with a dark ring so it stands out on any panel.
#[cfg(target_os = "linux")]
fn draw_dot(picture: &mut image::RgbaImage) {
    const GREEN: [u8; 3] = [0x5c, 0xc4, 0x6b]; // The theme's "success" colour.
    const RING: [u8; 3] = [0x1b, 0x1e, 0x24];
    let size = picture.width() as f32;
    let radius = size * 0.17;
    let ring = size * 0.06;
    let center = size - radius - ring;
    for y in 0..picture.height() {
        for x in 0..picture.width() {
            let dx = x as f32 + 0.5 - center;
            let dy = y as f32 + 0.5 - center;
            let distance = (dx * dx + dy * dy).sqrt();
            // How much of this pixel the circle covers, for smooth edges.
            let cover = |edge: f32| (edge - distance + 0.5).clamp(0.0, 1.0);
            let outer = cover(radius + ring);
            if outer == 0.0 {
                continue;
            }
            let inner = cover(radius);
            let pixel = picture.get_pixel_mut(x, y);
            for channel in 0..3 {
                let dot = GREEN[channel] as f32 * inner + RING[channel] as f32 * (1.0 - inner);
                pixel.0[channel] =
                    (dot * outer + pixel.0[channel] as f32 * (1.0 - outer)).round() as u8;
            }
            pixel.0[3] = pixel.0[3].max((outer * 255.0).round() as u8);
        }
    }
}

fn decode(png: &[u8]) -> Option<image::RgbaImage> {
    image::load_from_memory_with_format(png, image::ImageFormat::Png)
        .ok()
        .map(|picture| picture.to_rgba8())
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_logo_pictures_can_be_read() {
        for png in [super::PNG_32, super::PNG_64, super::PNG_128, super::PNG_256] {
            assert!(super::decode(png).is_some());
        }
        assert_eq!(super::window_icon().unwrap().dimensions(), (128, 128));
    }
}
