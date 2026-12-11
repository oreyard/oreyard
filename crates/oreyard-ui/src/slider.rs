//! A slider: drag (or click) along a bar to pick one of a few steps, like 1 to 8 GB.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    AnimationExt, App, Bounds, BoxShadow, ElementId, EmptyView, MouseButton, Pixels,
    SpringAnimation, Window, canvas, div, prelude::*, px, relative, white,
};

use crate::Theme;
use crate::control::focus_ring;
use crate::motion::SNAP;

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

/// The knob's size; half of it sticks out at both ends of the groove.
const KNOB: f32 = 16.;

/// What's being dragged: which slider's knob.
struct Dragged(ElementId);

impl RenderOnce for Slider {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = *Theme::of(cx);
        let last = self.steps - 1;
        let current = self.value;
        let fraction = current as f32 / last as f32;
        // Where the groove is on screen. GPUI only knows that once it has laid the page out, so
        // a `canvas` (which runs then) writes it here for the mouse handlers to read.
        let bounds: Rc<Cell<Bounds<Pixels>>> = Rc::new(Cell::new(Bounds::default()));
        // Two springs for one value: the filled part gets longer, the knob goes along.
        let moving = || SpringAnimation::new(SNAP).to(fraction).with_epsilon(0.002);

        // As wide as the whole slider; the knob goes from half of itself to half of itself.
        let groove = div()
            .absolute()
            .top(px(7.))
            .left_0()
            .right_0()
            .h(px(6.))
            .rounded_full()
            .bg(theme.input)
            .child(div().w(px(KNOB)).h_full().rounded_full().bg(theme.primary));
        let filled = div()
            .absolute()
            .top(px(7.))
            .left(px(KNOB / 2.))
            .right(px(KNOB / 2.))
            .h(px(6.))
            .child({
                let bounds = bounds.clone();
                canvas(move |area, _window, _cx| bounds.set(area), |_, _, _, _| {})
                    .absolute()
                    .size_full()
            })
            .child(div().h_full().rounded_full().bg(theme.primary).with_spring(
                (self.id.clone(), "fill"),
                moving(),
                |fill, share: f32| fill.w(relative(share.clamp(0., 1.))),
            ));
        let halo = vec![BoxShadow::new(px(0.), px(0.), theme.hover).spread_radius(px(5.))];
        let group = format!("slider-{:?}", self.id);
        let knob = div()
            .absolute()
            .left(px(KNOB / 2.))
            .right(px(KNOB / 2.))
            .top(px(2.))
            .child(
                div()
                    .absolute()
                    .ml(px(-KNOB / 2.))
                    .child(
                        div()
                            .size(px(KNOB))
                            .rounded_full()
                            .bg(white())
                            .border_1()
                            .border_color(theme.input)
                            .when(!self.disabled, |knob| {
                                knob.group_hover(group.clone(), move |style| style.shadow(halo))
                            }),
                    )
                    .with_spring((self.id.clone(), "knob"), moving(), |knob, share: f32| {
                        knob.left(relative(share))
                    }),
            );
        let slider = div()
            .id(self.id.clone())
            .relative()
            .h(px(20.))
            .w_full()
            .rounded_full()
            .child(groove)
            .child(filled)
            .child(knob);
        if self.disabled {
            return slider.opacity(0.5);
        }
        let Some(on_change) = self.on_change else {
            return slider;
        };

        let go = Rc::new(move |step: usize, window: &mut Window, cx: &mut App| {
            if step != current {
                on_change(step, window, cx);
            }
        });
        let steps = self.steps;
        let pick = {
            let go = go.clone();
            Rc::new(move |x: Pixels, window: &mut Window, cx: &mut App| {
                go(step_at(x, bounds.get(), steps), window, cx)
            })
        };
        let on_down = pick.clone();
        let id = self.id;
        let ring = focus_ring(&theme);
        slider
            .group(group)
            .cursor_pointer()
            .tab_index(0)
            .focus_visible(move |style| style.shadow(ring))
            .on_mouse_down(MouseButton::Left, move |event, window, cx| {
                on_down(event.position.x, window, cx)
            })
            // Dragging keeps working when the mouse leaves the bar.
            .on_drag(Dragged(id.clone()), |_, _, _window, cx| {
                cx.new(|_| EmptyView)
            })
            .on_drag_move::<Dragged>(move |event, window, cx| {
                if event.drag(cx).0 == id {
                    pick(event.event.position.x, window, cx)
                }
            })
            .on_key_down(move |event, window, cx| {
                let step = match event.keystroke.key.as_str() {
                    "left" | "down" => current.saturating_sub(1),
                    "right" | "up" => (current + 1).min(last),
                    "home" => 0,
                    "end" => last,
                    _ => return,
                };
                go(step, window, cx);
                cx.stop_propagation();
            })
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
