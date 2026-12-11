//! A slider: drag (or click) along a bar to pick one of a few steps, like 1 to 8 GB.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    App, Bounds, ElementId, MouseButton, Pixels, Window, canvas, div, prelude::*, px, relative,
};

use crate::Theme;

type OnChange = Rc<dyn Fn(usize, &mut Window, &mut App) + 'static>;

/// `steps` positions from left to right (at least 2); `value` is the one picked now, from 0.
/// `on_change` gets the new position whenever a click or drag lands on another one.
#[derive(IntoElement)]
pub struct Slider {
    id: ElementId,
    value: usize,
    steps: usize,
    disabled: bool,
    on_change: Option<OnChange>,
}

impl Slider {
    pub fn new(id: impl Into<ElementId>, value: usize, steps: usize) -> Slider {
        let steps = steps.max(2);
        Slider {
            id: id.into(),
            value: value.min(steps - 1),
            steps,
            disabled: false,
            on_change: None,
        }
    }

    pub fn disabled(mut self, disabled: bool) -> Slider {
        self.disabled = disabled;
        self
    }

    pub fn on_change(mut self, handler: impl Fn(usize, &mut Window, &mut App) + 'static) -> Slider {
        self.on_change = Some(Rc::new(handler));
        self
    }
}

/// Which step a point along the bar is nearest to.
fn step_at(x: Pixels, bounds: Bounds<Pixels>, steps: usize) -> usize {
    let width = f32::from(bounds.size.width).max(1.);
    let share = (f32::from(x - bounds.origin.x) / width).clamp(0., 1.);
    (share * (steps - 1) as f32).round() as usize
}

impl RenderOnce for Slider {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = *Theme::of(cx);
        let fraction = self.value as f32 / (self.steps - 1) as f32;
        // Where the bar is on screen. GPUI only knows that once it has laid the page out, so a
        // `canvas` (which runs then) writes it here for the mouse handlers to read.
        let bounds: Rc<Cell<Bounds<Pixels>>> = Rc::new(Cell::new(Bounds::default()));
        let steps = self.steps;
        let current = self.value;
        let accent = if self.disabled {
            theme.muted_foreground
        } else {
            theme.primary
        };

        let mut slider = div()
            .id(self.id)
            .relative()
            .h(px(20.))
            .w_full()
            .flex()
            .items_center()
            .child({
                let bounds = bounds.clone();
                canvas(move |area, _window, _cx| bounds.set(area), |_, _, _, _| {})
                    .absolute()
                    .size_full()
            })
            // The groove, and the filled part up to the thumb.
            .child(
                div()
                    .w_full()
                    .h(px(6.))
                    .rounded_full()
                    .bg(theme.border)
                    .child(
                        div()
                            .h_full()
                            .w(relative(fraction))
                            .rounded_full()
                            .bg(accent),
                    ),
            )
            // The thumb: a round knob centred on the picked step.
            .child(
                div()
                    .absolute()
                    .top(px(2.))
                    .left(relative(fraction))
                    .ml(px(-8.))
                    .size(px(16.))
                    .rounded_full()
                    .bg(theme.popover)
                    .border_2()
                    .border_color(accent),
            );

        if let Some(on_change) = self.on_change.filter(|_| !self.disabled) {
            let pick = move |x: Pixels, window: &mut Window, cx: &mut App| {
                let step = step_at(x, bounds.get(), steps);
                if step != current {
                    on_change(step, window, cx);
                }
            };
            let pick = Rc::new(pick);
            let on_down = pick.clone();
            slider = slider
                .cursor_pointer()
                .on_mouse_down(MouseButton::Left, move |event, window, cx| {
                    on_down(event.position.x, window, cx)
                })
                .on_mouse_move(move |event, window, cx| {
                    if event.pressed_button == Some(MouseButton::Left) {
                        pick(event.position.x, window, cx)
                    }
                });
        }
        slider
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{point, size};

    #[test]
    fn a_point_picks_the_nearest_step() {
        // A bar 100 wide starting at x = 50, with 5 steps: 0, 25, 50, 75, 100 along it.
        let bar = Bounds::new(point(px(50.), px(0.)), size(px(100.), px(20.)));
        assert_eq!(step_at(px(50.), bar, 5), 0);
        assert_eq!(step_at(px(62.), bar, 5), 0);
        assert_eq!(step_at(px(63.), bar, 5), 1);
        assert_eq!(step_at(px(150.), bar, 5), 4);
        // Past either end: the end.
        assert_eq!(step_at(px(0.), bar, 5), 0);
        assert_eq!(step_at(px(400.), bar, 5), 4);
    }
}
