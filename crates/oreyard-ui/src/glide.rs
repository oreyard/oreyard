//! A row of things where one is picked, and the mark under it glides to the next.

use gpui::{
    AnimationExt, AnyElement, App, Div, ElementId, Hsla, Pixels, SpringAnimation, Window, div,
    prelude::*, px,
};

use crate::motion::{GLIDE, NEAR};

/// Where the picked one is in its row.
#[derive(Clone, Copy, PartialEq)]
struct Spot {
    left: Pixels,
    width: Pixels,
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
    let id = ElementId::from((id, "mark"));
    // Where the picked one is, is only known once it's been laid out: it's written down then,
    // and drawn from the next frame on.
    let spot = window.use_keyed_state(id.clone(), cx, |_, _| None::<Spot>);
    let mark = spot.read(cx).map(|spot| {
        let mark = div().h_full().rounded(round).bg(color).with_spring(
            (id.clone(), "width"),
            SpringAnimation::new(GLIDE)
                .to(spot.width)
                .with_epsilon(NEAR),
            |mark, width: Pixels| mark.w(width.max(px(0.))),
        );
        div().absolute().top_0().bottom_0().child(mark).with_spring(
            (id.clone(), "left"),
            SpringAnimation::new(GLIDE).to(spot.left).with_epsilon(NEAR),
            |mark, left: Pixels| mark.left(left),
        )
    });
    div()
        .relative()
        .flex()
        .on_children_prepainted(move |all, _window, cx| {
            // The first is the layer with the mark in it, as big as the row.
            let now = picked.and_then(|picked| {
                let (row, item) = (all.first()?, all.get(picked + 1)?);
                Some(Spot {
                    left: item.left() - row.left(),
                    width: item.size.width,
                })
            });
            spot.update(cx, |spot, cx| {
                if *spot != now {
                    *spot = now;
                    cx.notify();
                }
            });
        })
        .child(div().absolute().inset_0().children(mark))
        .children(items)
}
