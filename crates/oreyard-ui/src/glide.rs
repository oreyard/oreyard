//! Things in a row (or a column) where one is picked, and the mark under it glides to the next.

use gpui::{
    Along, AnimationExt, AnyElement, App, Axis, Div, ElementId, Hsla, Pixels, SpringAnimation,
    Window, div, prelude::*, px,
};

use crate::motion::{GLIDE, NEAR};

/// Where the picked one is along its row or column, and how much of it it takes up.
#[derive(Clone, Copy, PartialEq)]
struct Spot {
    start: Pixels,
    length: Pixels,
}

/// `items` side by side, with a mark in `color` under the `picked` one.
pub(crate) fn glide_row(
    id: ElementId,
    items: Vec<AnyElement>,
    picked: Option<usize>,
    color: Hsla,
    round: Pixels,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    glide(
        Axis::Horizontal,
        id,
        items,
        picked,
        color,
        round,
        window,
        cx,
    )
}

/// The same with the items below each other.
pub(crate) fn glide_column(
    id: ElementId,
    items: Vec<AnyElement>,
    picked: Option<usize>,
    color: Hsla,
    round: Pixels,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    glide(Axis::Vertical, id, items, picked, color, round, window, cx).flex_col()
}

#[allow(clippy::too_many_arguments)]
fn glide(
    along: Axis,
    id: ElementId,
    items: Vec<AnyElement>,
    picked: Option<usize>,
    color: Hsla,
    round: Pixels,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let in_a_row = along == Axis::Horizontal;
    let id = ElementId::from((id, "mark"));
    // Where the picked one is, is only known once it's been laid out: it's written down then,
    // and drawn from the next frame on.
    let spot = window.use_keyed_state(id.clone(), cx, |_, _| None::<Spot>);
    let mark = spot.read(cx).map(|spot| {
        let mark = div().rounded(round).bg(color).with_spring(
            (id.clone(), "length"),
            SpringAnimation::new(GLIDE)
                .to(spot.length)
                .with_epsilon(NEAR),
            move |mark, length: Pixels| {
                let length = length.max(px(0.));
                match in_a_row {
                    true => mark.h_full().w(length),
                    false => mark.w_full().h(length),
                }
            },
        );
        let place = div().absolute().child(mark);
        let place = match in_a_row {
            true => place.top_0().bottom_0(),
            false => place.left_0().right_0(),
        };
        place.with_spring(
            (id.clone(), "start"),
            SpringAnimation::new(GLIDE)
                .to(spot.start)
                .with_epsilon(NEAR),
            move |place, start: Pixels| match in_a_row {
                true => place.left(start),
                false => place.top(start),
            },
        )
    });
    div()
        .relative()
        .flex()
        .on_children_prepainted(move |all, window, cx| {
            // The first is the layer with the mark in it, as big as all of them together.
            let now = picked.and_then(|picked| {
                let (row, item) = (all.first()?, all.get(picked + 1)?);
                Some(Spot {
                    start: item.origin.along(along) - row.origin.along(along),
                    length: item.size.along(along),
                })
            });
            if *spot.read(cx) != now {
                spot.update(cx, |spot, _cx| *spot = now);
                // Being in the middle of drawing, only asking for another frame gets one.
                window.request_animation_frame();
            }
        })
        .child(div().absolute().inset_0().children(mark))
        .children(items)
}
