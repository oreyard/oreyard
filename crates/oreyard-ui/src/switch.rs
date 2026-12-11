//! An on/off switch, like "Admin" next to a friend.

use gpui::{
    AnimationExt, AnimationPhase, App, ClickEvent, ElementId, SpringAnimation, Window, div,
    prelude::*, px, white,
};

use crate::control::Control;
use crate::motion::SNAP;
use crate::{Theme, blend};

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
        let theme = *Theme::of(cx);
        let (track, hover) = match self.on {
            true => (theme.primary, theme.primary_hover),
            false => (theme.input, blend(theme.input, theme.foreground, 0.1)),
        };
        let knob = div()
            .absolute()
            .top(px(2.))
            .size(px(16.))
            .rounded_full()
            .bg(white())
            .shadow_sm()
            .with_spring(
                (self.id.clone(), "knob"),
                SpringAnimation::new(SNAP).to(self.on).with_epsilon(0.005),
                |knob, on: AnimationPhase| knob.left(on.interpolate(px(2.), px(18.))),
            );
        let switch = div()
            .id(self.id)
            .relative()
            .flex_none()
            .w(px(36.))
            .h(px(20.))
            .rounded_full()
            .bg(track)
            .child(knob);
        if self.disabled {
            return switch.opacity(0.5);
        }
        let on = self.on;
        match self.on_toggle {
            Some(on_toggle) => switch
                .control(&theme)
                .hover(move |style| style.bg(hover))
                .on_click(move |event, window, cx| on_toggle(!on, event, window, cx)),
            None => switch,
        }
    }
}
