//! A question in the middle of the window, over the dimmed page.

use gpui::{App, Div, div, prelude::*, px};

use crate::Theme;

/// A box `width` wide with `body` in it, over the whole window. While it's there, nothing
/// behind it can be clicked or scrolled. The caller shows and hides it, and adds the keys
/// that answer it (`.track_focus(…)`, `.on_key_down(…)`).
pub fn dialog(width: f32, body: impl IntoElement, cx: &App) -> Div {
    let theme = Theme::of(cx);
    div()
        .absolute()
        .inset_0()
        .occlude()
        .flex()
        .items_center()
        .justify_center()
        .bg(gpui::black().opacity(0.55))
        .child(
            div()
                .w(px(width))
                .p_6()
                .rounded(theme.radius)
                .bg(theme.surface)
                .border_1()
                .border_color(theme.border)
                .shadow_lg()
                .child(body),
        )
}
