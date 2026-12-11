//! An icon on a rounded square of its own colour, at the start of a row.

use gpui::{App, Hsla, Window, div, prelude::*, px};

use crate::{Icon, IconName};

/// `IconTile::new(IconName::Clock, theme.chart_2, 40.)`
#[derive(IntoElement)]
pub struct IconTile {
    icon: IconName,
    color: Hsla,
    size: f32,
}

impl IconTile {
    /// `size`: how wide and tall the square is. The icon is half of that.
    pub fn new(icon: IconName, color: Hsla, size: f32) -> IconTile {
        IconTile { icon, color, size }
    }
}

impl RenderOnce for IconTile {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        div()
            .size(px(self.size))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(self.size / 4.))
            .bg(self.color.opacity(0.15))
            .child(
                Icon::new(self.icon)
                    .size(px(self.size / 2.))
                    .color(self.color),
            )
    }
}
