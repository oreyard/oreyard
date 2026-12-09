//! A player's picture: the first letter of their name on a rounded square.

use gpui::{App, FontWeight, Hsla, Window, div, prelude::*, px, rgb};

use crate::Theme;

/// Colours for people's letters. A name always gets the same one, so friends are easy to tell
/// apart at a glance.
const COLORS: [u32; 6] = [0xf0752b, 0x5cc46b, 0x4ba3e3, 0xb07ce8, 0xe5534b, 0xffc24b];

/// The colour a name always gets.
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
#[derive(IntoElement)]
pub struct Avatar {
    name: String,
    size: f32,
}

impl Avatar {
    pub fn new(name: impl Into<String>, size: f32) -> Avatar {
        Avatar {
            name: name.into(),
            size,
        }
    }
}

impl RenderOnce for Avatar {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Theme::of(cx);
        let letter = self
            .name
            .chars()
            .next()
            .map(|c| c.to_uppercase().to_string())
            .unwrap_or_default();
        let size = self.size;
        div()
            .size(px(size))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            // Rounded like a Minecraft block, not a circle: 8 pixels at the usual 36.
            .rounded(px((size * 0.22).round()))
            .bg(color_of(&self.name))
            .text_color(theme.accent_text)
            .text_size(px(size * 0.45))
            .font_weight(FontWeight::BOLD)
            .child(letter)
    }
}

#[cfg(test)]
mod tests {
    use super::color_of;

    #[test]
    fn a_name_always_gets_the_same_colour() {
        assert_eq!(color_of("Riya"), color_of("riya"));
    }

    #[test]
    fn different_names_get_different_colours() {
        let colours = ["Aman", "Riya", "Kabir"].map(color_of);
        assert_ne!(colours[0], colours[1]);
        assert_ne!(colours[1], colours[2]);
    }
}
