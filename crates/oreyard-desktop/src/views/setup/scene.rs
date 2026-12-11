//! What's behind the setup: a field early in the morning, and you on it. While your world is
//! being built it's night, and the morning comes in block by block, as far as the work is.

use std::sync::Arc;
use std::time::Duration;

use gpui::{
    Animation, AnimationExt, AnyElement, App, Context, Div, ElementId, ObjectFit, RenderImage,
    SharedString, SpringAnimation, Window, div, img, prelude::*, px,
};
use oreyard_land::Paint;
use oreyard_ui::{GLIDE, NEAR, Theme, fade, tip};

use super::{Setup, Stage};
use crate::views::camp;
use crate::views::land::{self, TALL, View, Wanted, little_person};

/// How wide a block of the land is, in pixels.
const BLOCK: f32 = 24.;
/// Where the morning comes in: blocks of both, over this many columns.
const MIXED: f32 = 7.;
/// How wide the box over your head can get.
pub(super) const OVER_HEAD: f32 = 420.;

/// How much room there is, worked out from the window's size.
#[derive(Clone, Copy)]
pub(super) struct Space {
    pub(super) width: f32,
    pub(super) height: f32,
    scale: f32,
}

impl Space {
    pub(super) fn of(window: &Window) -> Space {
        let size = window.viewport_size();
        Space {
            width: size.width.into(),
            height: size.height.into(),
            scale: window.scale_factor(),
        }
    }

    /// Less room than usual: smaller words.
    pub(super) fn small(&self) -> bool {
        self.width < 900. || self.height < 620.
    }

    /// From the window's edge to what's in it.
    pub(super) fn side(&self) -> f32 {
        if self.small() { 16. } else { 24. }
    }

    /// The panel on "Make your world": how wide, and how far from the window's edge.
    pub(super) fn panel(&self) -> f32 {
        (self.width * 0.44).clamp(400., 520.).round()
    }

    pub(super) const PANEL_EDGE: f32 = 16.;

    /// What's left of the window beside the panel.
    pub(super) fn beside_panel(&self) -> f32 {
        self.width - self.panel() - Space::PANEL_EDGE
    }
}

impl Setup {
    /// How high the sky is over the grass you stand on.
    pub(super) fn sky(&self, space: &Space) -> f32 {
        match self.land.painted() {
            Some(painted) => painted.ground(space.width / 2.),
            // The land isn't there yet, for a blink.
            None => space.height * 0.6,
        }
    }

    /// The land, and everyone on it.
    pub(super) fn behind(
        &mut self,
        space: &Space,
        window: &Window,
        cx: &mut Context<Setup>,
    ) -> AnyElement {
        let theme = *Theme::of(cx);
        let paint = land::bare_land(&theme);
        let wanted = |paint: Paint, camp: bool| Wanted {
            view: View::Field { camp },
            paint,
            width: space.width,
            height: space.height,
            scale: space.scale,
        };
        let camp = self.stage == Stage::Ready;
        let mut scene = std::mem::take(&mut self.land);
        scene.want(wanted(paint, camp), |setup: &mut Setup| &mut setup.land, cx);
        let morning = scene.draw(px(0.));
        self.land = scene;

        let night = (self.stage == Stage::Building).then(|| {
            let mut scene = std::mem::take(&mut self.night);
            let asleep = Paint {
                asleep: true,
                ..paint
            };
            scene.want(
                wanted(asleep, false),
                |setup: &mut Setup| &mut setup.night,
                cx,
            );
            let image = scene.painted().map(|painted| painted.image());
            self.night = scene;
            image.map(|image| night(image, space, self.progress(cx)))
        });
        div()
            .absolute()
            .inset_0()
            .overflow_hidden()
            .children(morning)
            .children(night.flatten())
            .children(self.friends_there(space, window, cx))
            .children(self.you(space, window, cx))
            .into_any_element()
    }

    /// You, with the box for your name over your head while you type it.
    fn you(&self, space: &Space, window: &Window, cx: &mut Context<Setup>) -> Option<AnyElement> {
        let painted = self.land.painted()?;
        let theme = *Theme::of(cx);
        let welcome = self.stage == Stage::Welcome;
        let typed = self.player.read(cx).text().trim().to_string();
        let name = match welcome {
            true => typed,
            false => self.owner(cx).unwrap_or(typed),
        };
        let middle = space.width / 2.;
        let at = match self.stage {
            Stage::Welcome | Stage::Building => middle,
            Stage::MakeWorld => space.beside_panel() / 2.,
            Stage::Ready => painted.fire() + camp::YOURS,
        };
        let lit = if self.stage == Stage::Ready { -1 } else { 0 };
        let person = (!name.is_empty()).then(|| {
            let body = little_person(&name, TALL, lit, window, cx);
            dropping("drop-you".into(), body)
        });
        let over_head = match welcome {
            true => self.name_box(space, window, cx),
            false => camp::tag(&theme.sky).child("You"),
        };
        let column = div()
            .w_full()
            .flex()
            .flex_col()
            .items_center()
            .child(over_head)
            .child(div().h(px(6.)))
            .child(div().h(px(TALL)).children(person));
        let you = div()
            .absolute()
            .bottom(px(space.height - painted.ground(at)))
            .w(px(OVER_HEAD))
            .child(column)
            .with_spring(
                "you",
                SpringAnimation::new(GLIDE).to(at).with_epsilon(NEAR),
                |you, at: f32| you.left(px(at - OVER_HEAD / 2.)),
            );
        Some(you.into_any_element())
    }

    /// On Ready: the friends who can join now, round the fire.
    fn friends_there(
        &self,
        space: &Space,
        window: &Window,
        cx: &mut Context<Setup>,
    ) -> Vec<AnyElement> {
        let Some(painted) = self.land.painted().filter(|_| self.stage == Stage::Ready) else {
            return Vec::new();
        };
        let friends = self.invited(cx);
        let fire = painted.fire();
        let (places, _) = camp::places(
            friends.len(),
            &camp::PLACES,
            50. - fire,
            space.width - 50. - fire,
        );
        friends
            .into_iter()
            .zip(places)
            .map(|(friend, at)| {
                let lit = if at < 0. { 1 } else { -1 };
                let body = little_person(&friend.name, TALL, lit, window, cx);
                let body = div()
                    .id(SharedString::from(format!("friend-{}", friend.name)))
                    .tooltip(tip(friend.name.clone()))
                    // On their way onto the list.
                    .when(friend.adding, |friend| friend.opacity(0.5))
                    .child(dropping(format!("drop-{}", friend.name).into(), body));
                // They make room when somebody else comes.
                div()
                    .absolute()
                    .bottom(px(space.height - painted.ground(fire + at)))
                    .child(body)
                    .with_spring(
                        ElementId::from(SharedString::from(format!("place-{}", friend.name))),
                        SpringAnimation::new(GLIDE).to(at).with_epsilon(NEAR),
                        move |place, at: f32| place.left(px(fire + at - TALL / 4.)),
                    )
                    .into_any_element()
            })
            .collect()
    }

    fn owner(&self, cx: &App) -> Option<String> {
        self.servers.read(cx).owner().map(str::to_string)
    }
}

/// Somebody dropping onto the grass, once.
fn dropping(id: SharedString, body: Div) -> impl IntoElement {
    body.with_animation(
        ElementId::Name(id),
        Animation::new(Duration::from_millis(360)).with_easing(camp::landing),
        |body, t| {
            body.opacity((t * 3.).min(1.))
                .relative()
                .top(px(-28. * (1. - t)))
        },
    )
}

/// The night that's left: all of it at 0, and none at 1. Past the edge where the morning
/// comes in it's one picture; only along the edge is it blocks.
fn night(image: Arc<RenderImage>, space: &Space, done: f32) -> AnyElement {
    let (width, height) = (space.width, space.height);
    let blocks = div().absolute().inset_0().with_spring(
        "morning",
        SpringAnimation::new(GLIDE).to(done).with_epsilon(0.001),
        move |night, done: f32| {
            let (columns, rows) = (blocks(width), blocks(height));
            let (edge, runs) = dark(columns, rows, done);
            // A window onto the whole picture of the night.
            let window = |left: f32, top: f32, wide: f32, high: f32| {
                div()
                    .absolute()
                    .left(px(left))
                    .top(px(top))
                    .w(px(wide))
                    .h(px(high))
                    .overflow_hidden()
                    .child(
                        img(image.clone())
                            .absolute()
                            .left(px(-left))
                            .top(px(-top))
                            .w(px(width))
                            .h(px(height))
                            .object_fit(ObjectFit::Fill),
                    )
            };
            let left = edge as f32 * BLOCK;
            let all_dark = (edge < columns).then(|| window(left, 0., width - left, height));
            night
                .children(all_dark)
                .children(runs.into_iter().map(|(row, from, to)| {
                    let (left, top) = (from as f32 * BLOCK, row as f32 * BLOCK);
                    window(left, top, (to - from) as f32 * BLOCK, BLOCK)
                }))
        },
    );
    fade("night", div().absolute().inset_0().child(blocks)).into_any_element()
}

/// How many blocks it takes to fill this length.
fn blocks(length: f32) -> u32 {
    (length / BLOCK).ceil() as u32
}

/// Where the night is: from which column on all of it, and the blocks before that column
/// that are still dark, as (row, from this column, up to that one).
fn dark(columns: u32, rows: u32, done: f32) -> (u32, Vec<(u32, u32, u32)>) {
    let front = done * (columns as f32 + MIXED) - MIXED;
    // Every block from here on is dark, whatever the dice say.
    let edge = ((front + MIXED).ceil().max(0.) as u32).min(columns);
    let mut runs: Vec<(u32, u32, u32)> = Vec::new();
    for row in 0..rows {
        for column in 0..edge {
            if (column as f32) < front + MIXED * dice(column, row) {
                continue;
            }
            match runs.last_mut() {
                Some((at, _, to)) if *at == row && *to == column => *to += 1,
                _ => runs.push((row, column, column + 1)),
            }
        }
    }
    (edge, runs)
}

/// A number from 0 to 1 that looks like chance, always the same for the same block.
fn dice(column: u32, row: u32) -> f32 {
    let mut mixed = column.wrapping_mul(0x9E37_79B1) ^ row.wrapping_mul(0x85EB_CA77);
    mixed = (mixed ^ (mixed >> 15)).wrapping_mul(0x2C1B_3C6D);
    ((mixed ^ (mixed >> 13)) & 0xFFFF) as f32 / 65536.
}

#[cfg(test)]
mod tests {
    use super::dark;

    fn how_much(done: f32) -> u32 {
        let (edge, runs) = dark(46, 30, done);
        let blocks: u32 = runs.iter().map(|(_, from, to)| to - from).sum();
        blocks + (46 - edge) * 30
    }

    #[test]
    fn the_morning_comes_as_far_as_the_work_is() {
        assert_eq!(how_much(0.), 30 * 46);
        assert_eq!(how_much(1.), 0);
        let mut before = how_much(0.);
        for percent in 1..=100 {
            let now = how_much(percent as f32 / 100.);
            assert!(now <= before);
            before = now;
        }
        let half = how_much(0.5) as f32 / (30. * 46.);
        assert!((0.4..0.6).contains(&half), "{half} is dark halfway");
    }
}
