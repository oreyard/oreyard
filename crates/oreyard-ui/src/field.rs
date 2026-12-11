//! A part of a form: its title, maybe a value on the right or a note under it, then what's
//! in it (a text box, choices, a slider).

use gpui::{AnyElement, App, Div, FontWeight, Window, div, prelude::*, px};

use crate::Theme;

#[derive(IntoElement)]
pub struct Field {
    title: String,
    value: Option<String>,
    note: Option<String>,
    body: Div,
}

impl Field {
    pub fn new(title: impl Into<String>) -> Field {
        Field {
            title: title.into(),
            value: None,
            note: None,
            body: div().flex().flex_col(),
        }
    }

    /// Shown at the right of the title, e.g. "2 GB" for a slider.
    pub fn value(mut self, value: impl Into<String>) -> Field {
        self.value = Some(value.into());
        self
    }

    /// A short line under the title, only when there's something to say.
    pub fn note(mut self, note: Option<String>) -> Field {
        self.note = note;
        self
    }
}

impl ParentElement for Field {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.body.extend(elements);
    }
}

impl RenderOnce for Field {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Theme::of(cx);
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .flex()
                            .justify_between()
                            .gap_3()
                            .text_size(px(14.))
                            .line_height(px(20.))
                            .child(div().font_weight(FontWeight::MEDIUM).child(self.title))
                            .children(self.value.map(|value| {
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .text_color(theme.muted_foreground)
                                    .child(value)
                            })),
                    )
                    .children(self.note.map(|note| {
                        div()
                            .text_size(px(12.))
                            .line_height(px(16.))
                            .text_color(theme.muted_foreground)
                            .child(note)
                    })),
            )
            .child(self.body)
    }
}
