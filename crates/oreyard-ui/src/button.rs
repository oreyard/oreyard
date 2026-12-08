//! A clickable button.

use gpui::{App, ClickEvent, ElementId, FontWeight, SharedString, Window, div, prelude::*};

use crate::Theme;

type OnClick = Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;

/// A button with a label. Plain by default; [`Button::primary`] makes it orange, for the one
/// main action on a screen.
///
/// Built like GPUI's own elements: `Button::new("start", "Start").primary().on_click(…)`.
/// Each method takes the button and gives it back changed, so calls chain.
#[derive(IntoElement)]
pub struct Button {
    id: ElementId,
    label: SharedString,
    primary: bool,
    disabled: bool,
    on_click: Option<OnClick>,
}

impl Button {
    /// `id` must be unique among its neighbours: GPUI uses it to know which button was hovered
    /// or clicked between two frames.
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Button {
        Button {
            id: id.into(),
            label: label.into(),
            primary: false,
            disabled: false,
            on_click: None,
        }
    }

    pub fn primary(mut self) -> Button {
        self.primary = true;
        self
    }

    /// A disabled button is greyed out and can't be clicked.
    pub fn disabled(mut self, disabled: bool) -> Button {
        self.disabled = disabled;
        self
    }

    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Button {
        self.on_click = Some(Box::new(handler));
        self
    }
}

// `RenderOnce`: a button is rebuilt from scratch every frame; it keeps no state of its own.
impl RenderOnce for Button {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Theme::of(cx);
        let (background, hover, text) = if self.primary {
            (theme.accent, theme.accent_hover, theme.accent_text)
        } else {
            (theme.surface, theme.surface_hover, theme.text)
        };

        let button = div()
            .id(self.id)
            .px_4()
            .py_2()
            .rounded(theme.radius)
            .bg(background)
            .text_color(text)
            .text_sm()
            .font_weight(FontWeight::MEDIUM)
            .child(self.label);

        if self.disabled {
            return button.opacity(0.5);
        }
        let button = button.cursor_pointer().hover(move |style| style.bg(hover));
        match self.on_click {
            Some(on_click) => button.on_click(on_click),
            None => button,
        }
    }
}
