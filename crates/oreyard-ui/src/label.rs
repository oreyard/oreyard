//! Small text pieces used across screens.

use gpui::{App, Div, Hsla, SharedString, div, prelude::*, px};

use crate::Theme;

/// The title at the top of a card, like "Today".
pub fn section_label(text: impl Into<SharedString>, cx: &App) -> Div {
    let text: SharedString = text.into();
    div()
        .text_size(px(14.))
        .line_height(px(20.))
        .font_weight(gpui::FontWeight::MEDIUM)
        .text_color(Theme::of(cx).foreground)
        .child(text)
}

/// A coloured dot for a status: green running, yellow busy, grey stopped.
pub fn status_dot(color: Hsla) -> Div {
    div().size(px(8.)).flex_none().rounded_full().bg(color)
}
