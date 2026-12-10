//! A clickable button.

use gpui::{App, ClickEvent, ElementId, FontWeight, SharedString, Window, div, prelude::*, px};

use crate::{Icon, IconName, Theme};

type OnClick = Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;

/// A button with a label and maybe an icon. Plain by default; [`Button::primary`] makes it
/// orange, for the one main action on a screen.
///
/// Built like GPUI's own elements: `Button::new("start", "Start").primary().on_click(…)`.
/// Each method takes the button and gives it back changed, so calls chain.
#[derive(IntoElement)]
pub struct Button {
    id: ElementId,
    label: SharedString,
    icon: Option<IconName>,
    primary: bool,
    danger: bool,
    small: bool,
    large: bool,
    full_width: bool,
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
            icon: None,
            primary: false,
            danger: false,
            small: false,
            large: false,
            full_width: false,
            disabled: false,
            on_click: None,
        }
    }

    pub fn primary(mut self) -> Button {
        self.primary = true;
        self
    }

    /// Red, for the last click of something that can't be undone, like deleting.
    pub fn danger(mut self) -> Button {
        self.danger = true;
        self
    }

    pub fn icon(mut self, icon: IconName) -> Button {
        self.icon = Some(icon);
        self
    }

    /// A shorter button, for rows of quick actions.
    pub fn small(mut self) -> Button {
        self.small = true;
        self
    }

    /// A taller button with bigger text, for the one step forward on a whole screen
    /// ("Create my world").
    pub fn large(mut self) -> Button {
        self.large = true;
        self
    }

    /// As wide as the space it's in.
    pub fn full_width(mut self) -> Button {
        self.full_width = true;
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
        let (background, border, hover, text) = if self.primary {
            (
                theme.accent,
                theme.accent,
                theme.accent_hover,
                theme.accent_text,
            )
        } else if self.danger {
            (
                theme.danger,
                theme.danger,
                theme.danger.opacity(0.85),
                gpui::white(),
            )
        } else {
            (theme.surface_raised, theme.border, theme.border, theme.text)
        };

        let button = div()
            .id(self.id)
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .gap_2()
            // 44 px tall: easy to hit, even on a touch screen.
            .h(px(if self.small {
                36.
            } else if self.large {
                48.
            } else {
                44.
            }))
            .px(px(if self.small { 12. } else { 16. }))
            .when(self.full_width, |button| button.w_full())
            .rounded(theme.radius_small)
            .border_1()
            .border_color(border)
            .bg(background)
            .text_color(text)
            .text_size(px(if self.small {
                13.
            } else if self.large {
                16.
            } else {
                14.
            }))
            .font_weight(if self.small {
                FontWeight::MEDIUM
            } else {
                FontWeight::SEMIBOLD
            })
            .children(
                self.icon
                    .map(|icon| Icon::new(icon).size(px(14.)).color(text)),
            )
            .child(self.label);

        if self.disabled {
            return button.opacity(0.45);
        }
        let button = button
            .cursor_pointer()
            .hover(move |style| style.bg(hover).border_color(hover));
        match self.on_click {
            Some(on_click) => button.on_click(on_click),
            None => button,
        }
    }
}
