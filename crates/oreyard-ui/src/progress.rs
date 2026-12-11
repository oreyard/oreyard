//! A progress bar.

use gpui::{App, Window, div, prelude::*, px, relative};

use crate::Theme;

/// A bar that fills from left to right; `fraction` goes from 0.0 (empty) to 1.0 (full).
#[derive(IntoElement)]
pub struct ProgressBar {
    fraction: f32,
}

impl ProgressBar {
    pub fn new(fraction: f32) -> ProgressBar {
        ProgressBar {
            fraction: fraction.clamp(0., 1.),
        }
    }
}

impl RenderOnce for ProgressBar {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Theme::of(cx);
        div()
            .w_full()
            .h(px(8.))
            .rounded_full()
            // The page's colour: the bar usually sits on a card, so it shows as a groove.
            .bg(theme.background)
            .overflow_hidden()
            .child(
                div()
                    .h_full()
                    // `relative` is a share of the parent's width, like `%` in CSS.
                    .w(relative(self.fraction))
                    .rounded_full()
                    .bg(theme.primary),
            )
    }
}
