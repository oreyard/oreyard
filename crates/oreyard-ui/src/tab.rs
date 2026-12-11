//! One tab in a row of tabs, like "Overview" or "Console".

use gpui::{
    App, ClickEvent, ElementId, FontWeight, Hsla, SharedString, Window, div, prelude::*, px,
};

use crate::{Theme, status_dot};

type OnClick = Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;

/// A tab. The selected one is bright with an orange line under it.
#[derive(IntoElement)]
pub struct Tab {
    id: ElementId,
    label: SharedString,
    selected: bool,
    dot: Option<Hsla>,
    on_click: Option<OnClick>,
}

impl Tab {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>, selected: bool) -> Tab {
        Tab {
            id: id.into(),
            label: label.into(),
            selected,
            dot: None,
            on_click: None,
        }
    }

    /// A dot of this colour next to the word: something in there wants a look.
    pub fn dot(mut self, color: Option<Hsla>) -> Tab {
        self.dot = color;
        self
    }

    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Tab {
        self.on_click = Some(Box::new(handler));
        self
    }
}

impl RenderOnce for Tab {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Theme::of(cx);
        let (text, line) = if self.selected {
            (theme.foreground, theme.primary)
        } else {
            (theme.muted_foreground, gpui::transparent_black())
        };
        let hover = theme.foreground;
        let tab = div()
            .id(self.id)
            .flex()
            .items_center()
            .gap_2()
            .py_3()
            .border_b(px(2.))
            .border_color(line)
            .text_sm()
            .font_weight(FontWeight::MEDIUM)
            .text_color(text)
            .cursor_pointer()
            .hover(move |style| style.text_color(hover))
            .child(self.label)
            .children(self.dot.map(status_dot));
        match self.on_click {
            Some(on_click) => tab.on_click(on_click),
            None => tab,
        }
    }
}
