//! How people are shown: a round letter in a colour of their own.

use gpui::{Div, FontWeight, Hsla, div, prelude::*, px, rgb};
use oreyard_ui::Theme;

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

/// A round letter for a player, `size` pixels wide.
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
        .rounded_full()
        .bg(color_of(name))
        .text_color(theme.accent_text)
        .text_size(px(size * 0.45))
        .font_weight(FontWeight::BOLD)
        .child(letter)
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
