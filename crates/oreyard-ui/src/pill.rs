//! A small rounded button for picking one of many: a Minecraft version.

use gpui::{App, ClickEvent, ElementId, FontWeight, Window, div, prelude::*, px};

use crate::Theme;
use crate::control::Control;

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
        let theme = *Theme::of(cx);
        let on = self.selected;
        let hover = theme.hover;
        let pill = div()
            .id(self.id)
            .flex()
            .items_center()
            .gap(px(6.))
            .px_3()
            .py(px(6.))
            .rounded(theme.radius_small)
            .border_1()
            .text_size(px(14.))
            .font_weight(FontWeight::MEDIUM)
            .when(on, |pill| {
                pill.bg(theme.selected)
                    .border_color(theme.ring)
                    .text_color(theme.foreground)
            })
            .when(!on, |pill| {
                pill.border_color(theme.border)
                    .text_color(theme.muted_foreground)
            })
            .when(self.dot, |pill| {
                pill.child(div().size(px(6.)).rounded_full().bg(theme.live))
            })
            .child(self.label);
        match self.on_click {
            Some(on_click) if !on => pill
                .control(&theme)
                .hover(move |style| style.bg(hover))
                .on_click(on_click),
            _ => pill,
        }
    }
}
