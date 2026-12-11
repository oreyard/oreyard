//! A small coloured label for a status, like "Running".

use gpui::{App, Hsla, SharedString, Window, div, prelude::*, px};

use crate::Theme;

/// A status label with a coloured dot: `Badge::new("Running", theme.live)`.
#[derive(IntoElement)]
pub struct Badge {
    label: SharedString,
    color: Hsla,
}

impl Badge {
    pub fn new(label: impl Into<SharedString>, color: Hsla) -> Badge {
        Badge {
            label: label.into(),
            color,
        }
    }
}

impl RenderOnce for Badge {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Theme::of(cx);
        div()
            .flex()
            .items_center()
            .gap_2()
            .px_3()
            .py_1()
            .rounded_full()
            .bg(theme.background)
            .text_xs()
            .text_color(theme.foreground)
            .child(div().size(px(8.)).rounded_full().bg(self.color))
            .child(self.label)
    }
}
