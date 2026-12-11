//! A question in the middle of the window, over the dimmed page.

use std::time::Duration;

use gpui::{Animation, AnimationExt, App, Div, div, ease_out_quint, prelude::*, px};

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
        .bg(theme.overlay)
        .child(
            div()
                .w(px(width))
                .max_w_full()
                .p_6()
                .rounded(theme.radius_panel)
                .bg(theme.popover)
                .border_1()
                .border_color(theme.border)
                .shadow_2xl()
                .child(body)
                .with_animation(
                    "dialog",
                    Animation::new(Duration::from_millis(200)).with_easing(ease_out_quint()),
                    |card, t| card.opacity(t).layer_scale(0.97 + 0.03 * t),
                ),
        )
}
