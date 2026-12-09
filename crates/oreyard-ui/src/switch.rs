//! An on/off switch, like "Admin" next to a friend.

use gpui::{App, ClickEvent, ElementId, Window, div, prelude::*, px};

use crate::Theme;

type OnToggle = Box<dyn Fn(bool, &ClickEvent, &mut Window, &mut App) + 'static>;

/// A switch. Clicking it calls `on_toggle` with the new value; the caller stores it and
/// draws the switch again (the switch keeps no state itself).
#[derive(IntoElement)]
pub struct Switch {
    id: ElementId,
    on: bool,
    disabled: bool,
    on_toggle: Option<OnToggle>,
}

impl Switch {
    pub fn new(id: impl Into<ElementId>, on: bool) -> Switch {
        Switch {
            id: id.into(),
            on,
            disabled: false,
            on_toggle: None,
        }
    }

    pub fn disabled(mut self, disabled: bool) -> Switch {
        self.disabled = disabled;
        self
    }

    pub fn on_toggle(
        mut self,
        handler: impl Fn(bool, &ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Switch {
        self.on_toggle = Some(Box::new(handler));
        self
    }
}

impl RenderOnce for Switch {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Theme::of(cx);
        let (track, knob_left) = if self.on {
            (theme.accent, px(18.))
        } else {
            (theme.border, px(2.))
        };
        let switch = div()
            .id(self.id)
            .relative()
            .flex_none()
            .w(px(38.))
            .h(px(22.))
            .rounded_full()
            .bg(track)
            .child(
                div()
                    .absolute()
                    .top(px(2.))
                    .left(knob_left)
                    .size(px(18.))
                    .rounded_full()
                    .bg(theme.text),
            );
        if self.disabled {
            return switch.opacity(0.45);
        }
        let on = self.on;
        match self.on_toggle {
            Some(on_toggle) => switch
                .cursor_pointer()
                .on_click(move |event, window, cx| on_toggle(!on, event, window, cx)),
            None => switch,
        }
    }
}
