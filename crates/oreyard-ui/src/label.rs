//! Small text pieces used across screens.

use gpui::{App, Div, Hsla, SharedString, div, prelude::*, px};

use crate::Theme;

/// The small upper-case title at the top of a card, like "PLAYING NOW".
pub fn section_label(text: impl Into<SharedString>, cx: &App) -> Div {
    let theme = Theme::of(cx);
    let text: SharedString = text.into();
    div()
        .text_xs()
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .text_color(theme.text_muted)
        .child(SharedString::from(text.to_uppercase()))
}

/// A coloured dot for a status: green running, yellow busy, grey stopped.
pub fn status_dot(color: Hsla) -> Div {
    div().size(px(8.)).flex_none().rounded_full().bg(color)
}
