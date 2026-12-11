//! A number with − and + on either side, like "Most players at once: − 10 +".

use gpui::{App, ClickEvent, ElementId, FontWeight, SharedString, Window, div, prelude::*, px};

use crate::Theme;
use crate::control::Control;

type OnStep = std::rc::Rc<dyn Fn(i32, &ClickEvent, &mut Window, &mut App) + 'static>;

/// Shows `value` (already in words, like "2 GB"); − and + call `on_step` with -1 or +1. The
/// caller decides the limits and disables a side with `can_lower` / `can_raise`.
#[derive(IntoElement)]
pub struct Stepper {
    id: ElementId,
    value: SharedString,
    can_lower: bool,
    can_raise: bool,
    on_step: Option<OnStep>,
}

impl Stepper {
    pub fn new(id: impl Into<ElementId>, value: impl Into<SharedString>) -> Stepper {
        Stepper {
            id: id.into(),
            value: value.into(),
            can_lower: true,
            can_raise: true,
            on_step: None,
        }
    }

    pub fn limits(mut self, can_lower: bool, can_raise: bool) -> Stepper {
        self.can_lower = can_lower;
        self.can_raise = can_raise;
        self
    }

    pub fn on_step(
        mut self,
        handler: impl Fn(i32, &ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Stepper {
        self.on_step = Some(std::rc::Rc::new(handler));
        self
    }
}

impl RenderOnce for Stepper {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = *Theme::of(cx);
        let side = |label: &'static str, step: i32, enabled: bool| {
            let on_step = self.on_step.clone();
            let (wash, bright) = (theme.selected, theme.foreground);
            div()
                .id((self.id.clone(), if step < 0 { "minus" } else { "plus" }))
                .w(px(36.))
                .h(px(28.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(7.))
                .text_size(px(16.))
                .text_color(theme.muted_foreground)
                .when(!enabled, |side| side.opacity(0.5))
                .when_some(on_step.filter(|_| enabled), |side, on_step| {
                    side.control(&theme)
                        .hover(move |style| style.bg(wash).text_color(bright))
                        .on_click(move |event, window, cx| on_step(step, event, window, cx))
                })
                .child(label)
        };
        // One box, as high as a row of choices.
        div()
            .flex()
            .items_center()
            .p(px(3.))
            .rounded(theme.radius_small)
            .border_1()
            .border_color(theme.border)
            .bg(theme.hover)
            .child(side("−", -1, self.can_lower))
            .child(
                div()
                    .min_w(px(48.))
                    .text_center()
                    .text_size(px(14.))
                    .font_weight(FontWeight::MEDIUM)
                    .child(self.value.clone()),
            )
            .child(side("+", 1, self.can_raise))
    }
}
