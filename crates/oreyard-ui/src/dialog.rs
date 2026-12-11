//! A question in the middle of the window, over the dimmed page.

use std::time::Duration;

use gpui::{
    Animation, AnimationExt, App, Div, FocusHandle, FontWeight, SharedString, div, ease_out_quint,
    prelude::*, px,
};

use crate::Theme;
use crate::control::{NextControl, PreviousControl};

/// A box `width` wide with `body` in it, over the whole window. While it's there, nothing
/// behind it can be clicked or scrolled. The caller shows and hides it, gives it the keyboard
/// ([`hold_focus`]), and adds the keys that answer it (`.on_key_down(…)`).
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
                .font_family(theme.font)
                .text_size(px(14.))
                .line_height(px(20.))
                .text_color(theme.foreground)
                .child(body)
                .with_animation(
                    "dialog",
                    Animation::new(Duration::from_millis(200)).with_easing(ease_out_quint()),
                    |card, t| card.opacity(t).layer_scale(0.97 + 0.03 * t),
                ),
        )
}

/// Keeps the keyboard inside a dialog: Tab goes round its own controls, and not on to what's
/// behind it. `focus`: what got the keyboard when the dialog opened.
pub fn hold_focus(dialog: Div, focus: &FocusHandle) -> Div {
    let (next, previous) = (focus.clone(), focus.clone());
    dialog
        .track_focus(focus)
        .on_action(move |_: &NextControl, window, cx| {
            window.focus_next(cx);
            if !next.contains_focused(window, cx) {
                window.focus(&next, cx);
                window.focus_next(cx);
            }
        })
        .on_action(move |_: &PreviousControl, window, cx| {
            window.focus_prev(cx);
            if !previous.contains_focused(window, cx) {
                // Over the top: from nowhere, backwards is the last control of all.
                window.blur();
                window.focus_prev(cx);
            }
        })
}

/// The title of a question.
pub fn dialog_title(title: impl Into<SharedString>) -> Div {
    div()
        .text_size(px(16.))
        .line_height(px(24.))
        .font_weight(FontWeight::SEMIBOLD)
        .child(title.into())
}
