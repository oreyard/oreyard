//! A slider for a part of something that's already partly taken: how much of the PC's memory
//! a server gets, after what other programs use.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    App, Bounds, ElementId, MouseButton, Pixels, Window, canvas, div, linear_color_stop,
    linear_gradient, prelude::*, px, relative,
};

use crate::Theme;

type OnChange = Rc<dyn Fn(f32, &mut Window, &mut App) + 'static>;

const HEIGHT: f32 = 36.;
const HANDLE_WIDTH: f32 = 14.;
const HANDLE_HEIGHT: f32 = 46.;
const ROUND: f32 = 10.;

/// A thick bar: grey for what's taken, orange for this part, and the rest empty, with a
/// handle to drag at the end of the orange. Both are shares of the whole bar, from 0 to 1.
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
        let theme = Theme::of(cx).clone();
        let (taken, portion) = (self.taken, self.portion);
        // Where the bar is on screen, written down when it's laid out (see `Slider`).
        let bounds: Rc<Cell<Bounds<Pixels>>> = Rc::new(Cell::new(Bounds::default()));
        let full = taken + portion > 0.995;

        let bar = div()
            .absolute()
            .top(px((HANDLE_HEIGHT - HEIGHT) / 2.))
            .w_full()
            .h(px(HEIGHT))
            .rounded(px(ROUND))
            .bg(theme.background)
            .flex()
            .child({
                let bounds = bounds.clone();
                canvas(move |area, _window, _cx| bounds.set(area), |_, _, _, _| {})
                    .absolute()
                    .size_full()
            })
            .child(
                div()
                    .h_full()
                    .w(relative(taken))
                    .rounded_l(px(ROUND))
                    .bg(theme.border),
            )
            .child(
                div()
                    .h_full()
                    .w(relative(portion))
                    .when(taken == 0., |part| part.rounded_l(px(ROUND)))
                    .when(full, |part| part.rounded_r(px(ROUND)))
                    .bg(linear_gradient(
                        90.,
                        linear_color_stop(theme.accent, 0.),
                        linear_color_stop(theme.accent_hover, 1.),
                    )),
            );
        let handle = div()
            .absolute()
            .top_0()
            .left(relative(taken + portion))
            .ml(px(-HANDLE_WIDTH / 2.))
            .w(px(HANDLE_WIDTH))
            .h(px(HANDLE_HEIGHT))
            .rounded_full()
            .bg(theme.text)
            .shadow_md();
        let mut slider = div()
            .id(self.id)
            .relative()
            .w_full()
            .h(px(HANDLE_HEIGHT))
            .child(bar)
            .child(handle);

        if let Some(on_change) = self.on_change {
            let pick = Rc::new(move |x: Pixels, window: &mut Window, cx: &mut App| {
                on_change(portion_at(x, bounds.get(), taken), window, cx)
            });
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
    fn a_point_gives_the_share_after_what_is_taken() {
        // A bar 200 wide starting at x = 50, half of it taken.
        let bar = Bounds::new(point(px(50.), px(0.)), size(px(200.), px(36.)));
        assert_eq!(portion_at(px(200.), bar, 0.5), 0.25);
        assert_eq!(portion_at(px(900.), bar, 0.5), 0.5);
        // On the taken part: nothing.
        assert_eq!(portion_at(px(60.), bar, 0.5), 0.);
    }
}
