//! The land behind the pages, and the little people on it.
//!
//! `oreyard-land` paints it, one dot per pixel. Here the picture is made in the background
//! whenever the window, the theme or the world changes, blown up (three pixels a dot) and
//! shown; until it's ready, the one before stays.

use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;
use std::time::Duration;

use gpui::{
    Animation, AnimationExt, App, Context, Corners, Div, ElementId, Global, Hsla, ObjectFit,
    Pixels, RenderImage, Rgba, Task, Window, div, ease_out_quint, img, prelude::*, px,
};
use image::{Frame, RgbaImage};
use oreyard_land::{Land, PERSON, Paint, Place};
use oreyard_ui::{Theme, ThemeId, face_blocks};

use crate::servers::ServerEntry;
use crate::views::time;

/// How many pixels wide a dot of the land is.
pub const DOT: f32 = 3.;
/// How tall someone is on the Home page, and on the strip over the other pages.
pub const TALL: f32 = 96.;
pub const SHORT: f32 = 48.;

/// Waking up takes this long…
const DAWN: Duration = Duration::from_millis(900);
/// …and any other change this long.
const CHANGE: Duration = Duration::from_millis(220);

/// Which part of the land.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum View {
    /// The whole of it. `under`: how much of it lies under the grass, in pixels.
    Home { under: f32 },
    /// A strip of it, over a page.
    Strip,
    /// Land where nobody has lived yet, for making a world. `camp`: somebody does now.
    Field { camp: bool },
    /// A fire, a closed gate, and room for somebody outside it.
    Gate,
    /// Home's land, small: a dot is only one pixel.
    Small { under: f32 },
}

impl View {
    fn dot(self) -> f32 {
        match self {
            View::Small { .. } => 1.,
            _ => DOT,
        }
    }
}

/// What a picture of the land shows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wanted {
    pub view: View,
    pub paint: Paint,
    /// Its size on the page, and how many real pixels one of those is.
    pub width: f32,
    pub height: f32,
    pub scale: f32,
}

/// A painted picture.
pub struct Painted {
    wanted: Wanted,
    image: Arc<RenderImage>,
    /// How many pixels on the page a dot is.
    dot: f32,
    fire: (u32, u32),
    ground: Vec<u32>,
    /// The columns the gate takes up, if there is one.
    gate: Range<u32>,
    /// It comes in slowly (a change worth seeing), or it's there at once (another size).
    comes_in: Option<Duration>,
}

impl Painted {
    /// Where the fire is, from the top left of the picture.
    pub fn fire(&self) -> f32 {
        self.fire.0 as f32 * self.dot
    }

    pub fn image(&self) -> Arc<RenderImage> {
        self.image.clone()
    }

    /// Where the grass is at this many pixels from the left.
    pub fn ground(&self, x: f32) -> f32 {
        let column = (x / self.dot).clamp(0., self.ground.len() as f32 - 1.) as usize;
        self.ground[column] as f32 * self.dot
    }

    /// Where the gate ends, from the left.
    pub fn after_gate(&self) -> f32 {
        self.gate.end as f32 * self.dot
    }
}

/// One place where the land is shown.
#[derive(Default)]
pub struct Scene {
    wanted: Option<Wanted>,
    painted: Option<Painted>,
    /// Still showing behind the new one while that comes in.
    before: Option<Arc<RenderImage>>,
    _painting: Option<Task<()>>,
}

impl Scene {
    pub fn painted(&self) -> Option<&Painted> {
        self.painted.as_ref()
    }

    /// Asks for this picture. `scene`: where the view keeps this scene. Costs nothing when
    /// it's already there.
    pub fn want<V: 'static>(
        &mut self,
        wanted: Wanted,
        scene: impl Fn(&mut V) -> &mut Scene + 'static,
        cx: &mut Context<V>,
    ) {
        if self.wanted == Some(wanted) || wanted.width < 1. || wanted.height < 1. {
            return;
        }
        self.wanted = Some(wanted);
        let painting = cx.background_executor().spawn(async move { paint(wanted) });
        // Asking again drops this one, so only the newest is ever shown.
        self._painting = Some(cx.spawn(async move |view, cx| {
            let mut painted = painting.await;
            let Ok(wait) = view.update(cx, |view, cx| {
                let scene = scene(view);
                let old = scene.painted.take();
                let camp = |view| matches!(view, View::Field { camp: true });
                let woke = old.as_ref().is_some_and(|old| {
                    old.wanted.paint.asleep != wanted.paint.asleep
                        || camp(old.wanted.view) != camp(wanted.view)
                });
                let changed = woke
                    || old
                        .as_ref()
                        .is_none_or(|old| old.wanted.paint != wanted.paint);
                painted.comes_in = changed.then_some(if woke { DAWN } else { CHANGE });
                let wait = painted.comes_in.unwrap_or_default();
                scene.painted = Some(painted);
                let gone = match (old, changed) {
                    (Some(old), true) => scene.before.replace(old.image),
                    (old, _) => old.map(|old| old.image),
                };
                // A picture that's no longer shown gives its room on the graphics card back.
                if let Some(gone) = gone {
                    cx.drop_image(gone, None);
                }
                cx.notify();
                wait
            }) else {
                return;
            };
            cx.background_executor().timer(wait + CHANGE).await;
            let _ = view.update(cx, |view, cx| {
                let scene = scene(view);
                // It's in: coming back to this page doesn't bring it in again.
                if let Some(painted) = &mut scene.painted {
                    painted.comes_in = None;
                }
                if let Some(gone) = scene.before.take() {
                    cx.drop_image(gone, None);
                }
                cx.notify();
            });
        }));
    }

    /// Gives the room on the graphics card back, when the land won't be shown any more.
    pub fn let_go(&mut self, cx: &mut App) {
        let shown = self.painted.take().map(|painted| painted.image);
        for image in shown.into_iter().chain(self.before.take()) {
            cx.drop_image(image, None);
        }
    }

    /// The picture, for the top left of where it belongs. `round`: its corners there.
    pub fn draw(&self, round: impl Into<Corners<Pixels>>) -> Option<Div> {
        let round = round.into();
        let painted = self.painted.as_ref()?;
        let Wanted { width, height, .. } = painted.wanted;
        let picture = |image: Arc<RenderImage>| {
            img(image)
                .absolute()
                .top_0()
                .left_0()
                .w(px(width))
                .h(px(height))
                .object_fit(ObjectFit::Fill)
                .rounded_tl(round.top_left)
                .rounded_tr(round.top_right)
                .rounded_bl(round.bottom_left)
                .rounded_br(round.bottom_right)
        };
        let now = picture(painted.image.clone());
        let now = match painted.comes_in {
            Some(takes) => now
                .with_animation(
                    ElementId::from(("land", painted.image.id.0)),
                    Animation::new(takes).with_easing(ease_out_quint()),
                    |picture, t| picture.opacity(t),
                )
                .into_any_element(),
            None => now.into_any_element(),
        };
        Some(
            div()
                .absolute()
                .top_0()
                .left_0()
                .children(self.before.clone().map(picture))
                .child(now),
        )
    }
}

/// How a world's land looks in this theme.
pub fn paint_for(entry: &ServerEntry, theme: &Theme) -> Paint {
    let awake = entry.is_running() && !entry.is_waking();
    Paint {
        asleep: !awake,
        built: built(entry.activity.total_play_secs(time::now())),
        ..bare_land(theme)
    }
}

/// A small picture of a world's land (awake, with all that's built there) in any theme.
pub fn small(
    id: ThemeId,
    entry: Option<&ServerEntry>,
    width: f32,
    height: f32,
    scale: f32,
) -> Wanted {
    let play_secs = entry.map_or(0, |entry| entry.activity.total_play_secs(time::now()));
    Wanted {
        view: View::Small {
            under: height * 0.42,
        },
        paint: Paint {
            built: built(play_secs),
            ..bare_land(&id.theme())
        },
        width,
        height,
        scale,
    }
}

/// The land with nothing on it.
pub fn bare_land(theme: &Theme) -> Paint {
    Paint {
        place: match theme.id {
            ThemeId::Emerald => Place::Emerald,
            ThemeId::Diamond => Place::Diamond,
            ThemeId::Amethyst => Place::Amethyst,
            ThemeId::Copper => Place::Copper,
            ThemeId::Quartz => Place::Quartz,
        },
        asleep: false,
        built: 0,
        // Asked of the finished theme: while colours flow from one to another, every moment's
        // would be a picture of its own.
        stone: bytes(theme.id.theme().background),
        ore: bytes(theme.id.theme().primary),
        rock: rock(theme),
    }
}

/// The stone in the ground: the page's colour, with some light in it (or shade, if it's light).
fn rock(theme: &Theme) -> [u8; 3] {
    let theme = theme.id.theme();
    bytes(oreyard_ui::blend(
        theme.background,
        theme.foreground,
        if theme.light { 0.24 } else { 0.14 },
    ))
}

fn bytes(color: Hsla) -> [u8; 3] {
    let color = Rgba::from(color);
    [color.r, color.g, color.b].map(|part| (part * 255.).round() as u8)
}

/// What's been built, from how long everyone has played here: a cabin, a tower, a castle.
fn built(play_secs: u64) -> u8 {
    match play_secs / 3600 {
        0..3 => 0,
        3..20 => 1,
        20..60 => 2,
        _ => 3,
    }
}

fn paint(wanted: Wanted) -> Painted {
    // A dot is a whole number of real pixels, or it would be blurry.
    let dot = (wanted.view.dot() * wanted.scale).round().max(1.) as u32;
    let real = |length: f32| ((length * wanted.scale).round() as u32).max(1);
    let dots = |length: f32| real(length).div_ceil(dot);
    let (width, height) = (real(wanted.width), real(wanted.height));
    let (w, h) = (dots(wanted.width), dots(wanted.height));
    let no_gate = |land| (land, 0..0);
    let (land, gate) = match wanted.view {
        View::Home { under } | View::Small { under } => {
            no_gate(oreyard_land::home(&wanted.paint, w, h, dots(under)))
        }
        View::Strip => no_gate(oreyard_land::strip(&wanted.paint, w, h)),
        View::Field { camp } => no_gate(oreyard_land::field(&wanted.paint, w, h, camp)),
        View::Gate => oreyard_land::gate(&wanted.paint, w, h),
    };
    let Land {
        picture,
        fire,
        ground,
    } = land;
    Painted {
        wanted,
        image: blown_up(&picture, dot, width, height),
        dot: dot as f32 / wanted.scale,
        fire,
        ground,
        gate,
        comes_in: None,
    }
}

/// The picture with every dot `dot` pixels wide, cut to this size; blue first, as GPUI wants.
fn blown_up(picture: &RgbaImage, dot: u32, width: u32, height: u32) -> Arc<RenderImage> {
    let mut big = RgbaImage::new(width, height);
    for (y, row) in big.rows_mut().enumerate() {
        for (x, pixel) in row.enumerate() {
            let [red, green, blue, alpha] = picture.get_pixel(x as u32 / dot, y as u32 / dot).0;
            pixel.0 = [blue, green, red, alpha];
        }
    }
    Arc::new(RenderImage::new([Frame::new(big)]))
}

/// The little people drawn so far: by their skin or face, which side the fire is on, and
/// how many real pixels high.
#[derive(Default)]
struct People(HashMap<(bool, usize, i8, u32), Arc<RenderImage>>);

impl Global for People {}

/// Somebody standing, `tall` high, in their own skin if it's known. `lit`: where the fire is,
/// below 0 left, above 0 right, 0 nowhere.
pub fn little_person(name: &str, tall: f32, lit: i8, window: &Window, cx: &mut App) -> Div {
    let scale = window.scale_factor();
    let height = ((tall * scale).round() as u32).max(PERSON.1);
    let width = height * PERSON.0 / PERSON.1;
    let figure = oreyard_ui::figure(name, cx);
    let (face_id, face) = face_blocks(name, cx);
    let key = match &figure {
        Some((number, _)) => (true, *number, lit, height),
        None => (false, face_id, lit, height),
    };
    let image = cx
        .default_global::<People>()
        .0
        .entry(key)
        .or_insert_with(|| {
            let picture = match &figure {
                Some((_, figure)) => oreyard_land::dressed(figure, lit),
                None => {
                    let (shirt, legs) = oreyard_land::clothes(name);
                    oreyard_land::little_person(&face, shirt, legs, lit)
                }
            };
            stretched(&picture, width, height)
        })
        .clone();
    div()
        .w(px(tall / 2.))
        .h(px(tall))
        .child(img(image).size_full().object_fit(ObjectFit::Fill))
}

/// The picture made this many real pixels big, every dot a sharp square (some a pixel wider
/// than others when it doesn't go evenly); blue first, as GPUI wants.
fn stretched(picture: &RgbaImage, width: u32, height: u32) -> Arc<RenderImage> {
    let (dots_wide, dots_high) = picture.dimensions();
    let mut big = RgbaImage::new(width, height);
    for (y, row) in big.rows_mut().enumerate() {
        for (x, pixel) in row.enumerate() {
            let at =
                |place: usize, dots: u32, size: u32| (place as u32 * dots / size).min(dots - 1);
            let [red, green, blue, alpha] = picture
                .get_pixel(at(x, dots_wide, width), at(y, dots_high, height))
                .0;
            pixel.0 = [blue, green, red, alpha];
        }
    }
    Arc::new(RenderImage::new([Frame::new(big)]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_land_grows_with_the_hours() {
        let hours = [0, 2, 3, 19, 20, 59, 60, 5000];
        let built: Vec<u8> = hours.iter().map(|hours| built(hours * 3600)).collect();
        assert_eq!(built, [0, 0, 1, 1, 2, 2, 3, 3]);
    }

    #[test]
    fn a_picture_is_exactly_as_big_as_its_place() {
        let theme = ThemeId::Emerald.theme();
        for scale in [1., 1.25, 1.5, 2.] {
            let painted = paint(Wanted {
                view: View::Home { under: 300. },
                paint: bare_land(&theme),
                width: 1021.,
                height: 703.,
                scale,
            });
            let size = painted.image.size(0);
            assert_eq!(size.width.0, (1021. * scale).round() as i32);
            assert_eq!(size.height.0, (703. * scale).round() as i32);
            // Every place on the page has ground under it.
            assert!(painted.ground(0.) > 0. && painted.ground(1021.) > 0.);
        }
    }

    #[test]
    fn a_small_picture_has_small_dots() {
        let wanted = small(ThemeId::Quartz, None, 300., 180., 2.);
        let painted = paint(wanted);
        let size = painted.image.size(0);
        assert_eq!((size.width.0, size.height.0), (600, 360));
        // One pixel on the page, two on this screen.
        assert_eq!(painted.dot, 1.);
    }
}
