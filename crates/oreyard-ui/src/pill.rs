//! A small rounded button for picking one of many: a Minecraft version.

use gpui::{App, ClickEvent, ElementId, FontWeight, Window, div, prelude::*, px};

use crate::Theme;

type OnClick = Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;

/// A pill. The selected one is filled orange; `.dot(true)` adds a small green dot (e.g. "the
/// one on this PC"). Clicking the selected one does nothing.
#[derive(IntoElement)]
pub struct Pill {
    id: ElementId,
    label: String,
    selected: bool,
    dot: bool,
    on_click: Option<OnClick>,
}

impl Pill {
    pub fn new(id: impl Into<ElementId>, label: impl Into<String>) -> Pill {
        Pill {
            id: id.into(),
            label: label.into(),
            selected: false,
            dot: false,
            on_click: None,
        }
    }

    pub fn selected(mut self, selected: bool) -> Pill {
        self.selected = selected;
        self
    }

    pub fn dot(mut self, dot: bool) -> Pill {
        self.dot = dot;
        self
    }

    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Pill {
        self.on_click = Some(Box::new(handler));
        self
    }
}

impl RenderOnce for Pill {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Theme::of(cx);
        let on = self.selected;
        let hover = theme.surface_raised;
        let pill = div()
            .id(self.id)
            .flex()
            .items_center()
            .gap(px(6.))
            .px_3()
            .py(px(6.))
            .rounded_full()
            .border_1()
            .text_size(px(13.))
            .font_weight(FontWeight::MEDIUM)
            .when(on, |pill| {
                pill.bg(theme.accent)
                    .border_color(theme.accent)
                    .text_color(theme.accent_text)
            })
            .when(!on, |pill| {
                pill.bg(theme.surface).border_color(theme.border)
            })
            .when(self.dot, |pill| {
                pill.child(div().size(px(6.)).rounded_full().bg(if on {
                    theme.accent_text
                } else {
                    theme.success
                }))
            })
            .child(self.label);
        match self.on_click {
            Some(on_click) if !on => pill
                .cursor_pointer()
                .hover(move |style| style.bg(hover))
                .on_click(on_click),
            _ => pill,
        }
    }
}
