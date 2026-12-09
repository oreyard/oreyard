//! How people and servers are shown: a letter in a colour of its own, or a server's icon.

use gpui::{AnyElement, Div, FontWeight, Hsla, Pixels, div, img, prelude::*, px, rgb};
use oreyard_ui::Theme;

use crate::servers::ServerEntry;

/// Colours for people's letters. A name always gets the same one, so friends are easy to tell
/// apart at a glance.
const COLORS: [u32; 6] = [0xf0752b, 0x5cc46b, 0x4ba3e3, 0xb07ce8, 0xe5534b, 0xffc24b];

pub fn color_of(name: &str) -> Hsla {
    // FNV-1a: a simple hash that mixes every letter in. (Plainer sums would give names with
    // the same letters in another order, and many others, the same colour.)
    let hash = name
        .to_lowercase()
        .bytes()
        .fold(0x811c_9dc5_u32, |hash, b| {
            (hash ^ u32::from(b)).wrapping_mul(0x0100_0193)
        });
    rgb(COLORS[hash as usize % COLORS.len()]).into()
}

/// A player's letter on a rounded square, `size` pixels wide.
pub fn avatar(name: &str, size: f32, theme: &Theme) -> Div {
    let letter = name
        .chars()
        .next()
        .map(|c| c.to_uppercase().to_string())
        .unwrap_or_default();
    div()
        .size(px(size))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        // Rounded like a Minecraft block, not a circle: 8 pixels at the usual 36.
        .rounded(px((size * 0.22).round()))
        .bg(color_of(name))
        .text_color(theme.accent_text)
        .text_size(px(size * 0.45))
        .font_weight(FontWeight::BOLD)
        .child(letter)
}

/// A server's picture: its icon, or else the first letter of its name in orange.
pub fn server_icon(entry: &ServerEntry, size: f32, radius: Pixels, theme: &Theme) -> AnyElement {
    if let Some(icon) = entry.icon.clone() {
        return img(icon)
            .size(px(size))
            .flex_none()
            .rounded(radius)
            .into_any_element();
    }
    let letter = entry
        .server
        .title()
        .chars()
        .next()
        .map(|c| c.to_uppercase().to_string())
        .unwrap_or_default();
    div()
        .size(px(size))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(radius)
        .bg(theme.surface_raised)
        .text_size(px(size * 0.42))
        .font_weight(FontWeight::BOLD)
        .text_color(theme.accent)
        .child(letter)
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::color_of;

    #[test]
    fn a_name_keeps_its_colour() {
        assert_eq!(color_of("Riya"), color_of("riya"));
    }

    #[test]
    fn friends_get_different_colours() {
        let colours = ["Aman", "Riya", "Kabir"].map(color_of);
        assert_ne!(colours[0], colours[1]);
        assert_ne!(colours[1], colours[2]);
        assert_ne!(colours[0], colours[2]);
    }
}
