//! A tick box with its text, like "I agree to Mojang's rules for servers".

use gpui::{AnyElement, App, ClickEvent, ElementId, Window, div, prelude::*, px};

use crate::control::Control;
use crate::{Icon, IconName, Theme};

type OnToggle = Box<dyn Fn(bool, &ClickEvent, &mut Window, &mut App) + 'static>;

/// A tick box. The whole row (box and text) is clickable; it calls `on_toggle` with the new
/// value, and the caller stores it (the box keeps no state itself, like [`crate::Switch`]).
#[derive(IntoElement)]
pub struct Checkbox {
    id: ElementId,
    checked: bool,
    label: Option<AnyElement>,
    on_toggle: Option<OnToggle>,
}

impl Checkbox {
    pub fn new(id: impl Into<ElementId>, checked: bool) -> Checkbox {
        Checkbox {
            id: id.into(),
            checked,
            label: None,
            on_toggle: None,
        }
    }

    /// The text next to the box; any element, so it can hold a link.
    pub fn label(mut self, label: impl IntoElement) -> Checkbox {
        self.label = Some(label.into_any_element());
        self
    }

    pub fn on_toggle(
        mut self,
        handler: impl Fn(bool, &ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Checkbox {
        self.on_toggle = Some(Box::new(handler));
        self
    }
}

impl RenderOnce for Checkbox {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = *Theme::of(cx);
        let tick = div()
            .size(px(18.))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(5.))
            .border_1()
            .when(self.checked, |tick| {
                tick.bg(theme.primary).border_color(theme.primary).child(
                    Icon::new(IconName::Check)
                        .size(px(14.))
                        .color(theme.primary_foreground),
                )
            })
            .when(!self.checked, |tick| {
                tick.border_color(theme.muted_foreground)
            });
        let checked = self.checked;
        let row = div()
            .id(self.id)
            .flex()
            .items_center()
            .gap(px(10.))
            // A little room around it for the wash and the ring, with the box still in line
            // with what's above.
            .mx(px(-8.))
            .px_2()
            .py(px(6.))
            .rounded(theme.radius_inner)
            .control(&theme)
            .hover(move |row| row.bg(theme.hover))
            .child(tick)
            .children(self.label);
        match self.on_toggle {
            Some(on_toggle) => {
                row.on_click(move |event, window, cx| on_toggle(!checked, event, window, cx))
            }
            None => row,
        }
    }
}
