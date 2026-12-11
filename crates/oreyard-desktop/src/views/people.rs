//! How a server is shown: its icon, or else the first letter of its title. (A player's
//! picture is `oreyard_ui::Avatar`.)

use gpui::{AnyElement, FontWeight, ImageSource, Pixels, div, img, prelude::*, px};
use oreyard_ui::Theme;

use crate::servers::ServerEntry;

/// A server's picture: its icon, or else the first letter of its name in orange.
pub fn server_icon(entry: &ServerEntry, size: f32, radius: Pixels, theme: &Theme) -> AnyElement {
    let icon = entry.icon.clone().map(Into::into);
    picture(icon, entry.server.title(), size, radius, theme)
}

/// The same for anything with an icon or a name.
pub fn picture(
    icon: Option<ImageSource>,
    title: &str,
    size: f32,
    radius: Pixels,
    theme: &Theme,
) -> AnyElement {
    if let Some(icon) = icon {
        return img(icon)
            .size(px(size))
            .flex_none()
            .rounded(radius)
            .into_any_element();
    }
    let letter = title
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
