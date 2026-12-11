//! A word in a small coloured box, like "Automatic" or "ADMIN".

use gpui::{App, FontWeight, Hsla, SharedString, Window, div, prelude::*, px};

/// `Tag::new("Automatic", theme.chart_2)`
#[derive(IntoElement)]
pub struct Tag {
    label: SharedString,
    color: Hsla,
}

impl Tag {
    pub fn new(label: impl Into<SharedString>, color: Hsla) -> Tag {
        Tag {
            label: label.into(),
            color,
        }
    }
}

impl RenderOnce for Tag {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        div()
            .flex_none()
            .px(px(8.))
            .py(px(2.))
            .rounded(px(8.))
            .bg(self.color.opacity(0.15))
            .text_size(px(12.))
            .line_height(px(16.))
            .font_weight(FontWeight::MEDIUM)
            .text_color(self.color)
            .child(self.label)
    }
}
