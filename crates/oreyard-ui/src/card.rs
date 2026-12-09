//! A card: a raised box that groups one thing, like one server or one list.

use gpui::{AnyElement, App, Div, StyleRefinement, Window, div, prelude::*};

use crate::Theme;

/// A box with a border and padding, laid out as a column. Put anything inside with
/// `.child(…)`; layout methods like `.gap_3()` or `.flex_1()` work as on a `div`.
#[derive(IntoElement)]
pub struct Card {
    body: Div,
    highlighted: bool,
}

impl Card {
    pub fn new() -> Card {
        // Layout defaults go here, before the caller's own: a `.flex_row()` added afterwards
        // must win over the column.
        Card {
            body: div().p_4().flex().flex_col(),
            highlighted: false,
        }
    }

    /// An orange border, for the one card that matters most on a screen.
    pub fn highlighted(mut self) -> Card {
        self.highlighted = true;
        self
    }
}

impl Default for Card {
    fn default() -> Card {
        Card::new()
    }
}

// `ParentElement` gives the card `.child(…)` and `.children(…)`, like a `div`.
impl ParentElement for Card {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.body.extend(elements);
    }
}

// `Styled` gives it every layout method (`.gap_3()`, `.flex_1()`, …), applied to its box.
impl Styled for Card {
    fn style(&mut self) -> &mut StyleRefinement {
        self.body.style()
    }
}

impl RenderOnce for Card {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Theme::of(cx);
        let border = if self.highlighted {
            theme.accent
        } else {
            theme.border
        };
        self.body
            .rounded(theme.radius)
            .border_1()
            .border_color(border)
            .bg(theme.surface)
    }
}
