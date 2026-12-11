//! A slider for a part of something that's already partly taken: how much of the PC's memory
//! a server gets, after what other programs use.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    AnimationExt, App, Bounds, BoxShadow, ElementId, EmptyView, MouseButton, Pixels,
    SpringAnimation, Window, canvas, div, prelude::*, px, relative,
};

use crate::Theme;
use crate::motion::SNAP;

type OnChange = Rc<dyn Fn(f32, &mut Window, &mut App) + 'static>;

const HEIGHT: f32 = 28.;
const HANDLE_WIDTH: f32 = 8.;
const HANDLE_HEIGHT: f32 = 40.;

/// What's being dragged: which slider's handle.
struct Dragged(ElementId);

/// A thick bar: grey for what's taken, coloured for this part, and the rest empty, with a
/// handle to drag at its end. Both are shares of the whole bar, from 0 to 1.
/// `on_change` gets the share the mouse asks for; the caller rounds it and keeps it.
#[derive(IntoElement)]
pub struct PortionSlider {
    id: ElementId,
    taken: f32,
    portion: f32,
    on_change: Option<OnChange>,
}

impl PortionSlider {
    pub fn new(id: impl Into<ElementId>, taken: f32, portion: f32) -> PortionSlider {
        let taken = taken.clamp(0., 1.);
        PortionSlider {
            id: id.into(),
            taken,
            // More than what's left can be asked for, but not shown.
            portion: portion.clamp(0., 1. - taken),
            on_change: None,
        }
    }

    pub fn on_change(
        mut self,
        handler: impl Fn(f32, &mut Window, &mut App) + 'static,
    ) -> PortionSlider {
        self.on_change = Some(Rc::new(handler));
        self
    }
}

/// The share between the end of what's taken and a point along the bar.
fn portion_at(x: Pixels, bounds: Bounds<Pixels>, taken: f32) -> f32 {
    let width = f32::from(bounds.size.width).max(1.);
    let share = (f32::from(x - bounds.origin.x) / width).clamp(0., 1.);
    (share - taken).max(0.)
}

impl RenderOnce for PortionSlider {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = *Theme::of(cx);
        let (taken, portion) = (self.taken, self.portion);
        // Where the bar is on screen, written down when it's laid out (see `Slider`).
        let bounds: Rc<Cell<Bounds<Pixels>>> = Rc::new(Cell::new(Bounds::default()));
        let round = theme.radius_inner;
        let moving = |to: f32| SpringAnimation::new(SNAP).to(to).with_epsilon(0.0005);

        // Each lies over the next, with round ends: so the corners are right however much
        // each takes.
        let part = || div().absolute().top_0().bottom_0().left_0().rounded(round);
        let bar = div()
            .absolute()
            .top(px((HANDLE_HEIGHT - HEIGHT) / 2.))
            .w_full()
            .h(px(HEIGHT))
            .rounded(round)
            .bg(theme.selected)
            .child({
                let bounds = bounds.clone();
                canvas(move |area, _window, _cx| bounds.set(area), |_, _, _, _| {})
                    .absolute()
                    .size_full()
            })
            .child(part().bg(theme.primary).with_spring(
                (self.id.clone(), "portion"),
                moving(taken + portion),
                |part, share: f32| part.w(relative(share.clamp(0., 1.))),
            ))
            .child(part().rounded_r_none().w(relative(taken)).bg(theme.taken()));
        let halo = vec![BoxShadow::new(px(0.), px(0.), theme.selected).spread_radius(px(5.))];
        let group = format!("portion-{:?}", self.id);
        let handle = div()
            .absolute()
            .top_0()
            .ml(px(-HANDLE_WIDTH / 2.))
            .child(
                div()
                    .w(px(HANDLE_WIDTH))
                    .h(px(HANDLE_HEIGHT))
                    .rounded_full()
                    .bg(theme.foreground)
                    // A gap, so that it's seen on the colour too.
                    .border_2()
                    .border_color(theme.background)
                    .group_hover(group.clone(), move |style| style.shadow(halo)),
            )
            .with_spring(
                (self.id.clone(), "handle"),
                moving(taken + portion),
                |handle, share: f32| handle.left(relative(share)),
            );
        let slider = div()
            .id(self.id.clone())
            .group(group)
            .relative()
            .w_full()
            .h(px(HANDLE_HEIGHT))
            .child(bar)
            .child(handle);
        let Some(on_change) = self.on_change else {
            return slider;
        };
        let pick = Rc::new(move |x: Pixels, window: &mut Window, cx: &mut App| {
            on_change(portion_at(x, bounds.get(), taken), window, cx)
        });
        let on_down = pick.clone();
        let id = self.id;
        slider
            .cursor_pointer()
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
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{point, size};

    #[test]
    fn a_point_gives_the_share_after_what_is_taken() {
        // A bar 200 wide starting at x = 50, half of it taken.
        let bar = Bounds::new(point(px(50.), px(0.)), size(px(200.), px(36.)));
        assert_eq!(portion_at(px(200.), bar, 0.5), 0.25);
        assert_eq!(portion_at(px(900.), bar, 0.5), 0.5);
        // On the taken part: nothing.
        assert_eq!(portion_at(px(60.), bar, 0.5), 0.);
    }
}
