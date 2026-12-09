//! A number with − and + on either side, like "Most players at once: − 10 +".

use gpui::{App, ClickEvent, ElementId, FontWeight, SharedString, Window, div, prelude::*, px};

use crate::Theme;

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
        let theme = Theme::of(cx).clone();
        let side = |label: &'static str, step: i32, enabled: bool| {
            let on_step = self.on_step.clone();
            let hover = theme.border;
            div()
                .id((self.id.clone(), if step < 0 { "minus" } else { "plus" }))
                .size(px(32.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(6.))
                .bg(theme.surface_raised)
                .text_size(px(16.))
                .when(!enabled, |side| side.opacity(0.4))
                .when(enabled, |side| {
                    side.cursor_pointer().hover(move |style| style.bg(hover))
                })
                .when_some(on_step.filter(|_| enabled), |side, on_step| {
                    side.on_click(move |event, window, cx| on_step(step, event, window, cx))
                })
                .child(label)
        };
        div()
            .flex()
            .items_center()
            .gap_2()
            .child(side("−", -1, self.can_lower))
            .child(
                div()
                    .min_w(px(56.))
                    .flex()
                    .justify_center()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(self.value.clone()),
            )
            .child(side("+", 1, self.can_raise))
    }
}
