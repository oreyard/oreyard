//! The land: the picture of your world that Oreyard shows. Everything in it is drawn by this
//! code, dot by dot, and the same order always gives the same picture.
//!
//! One dot is meant to be shown 3 screen pixels wide, with hard edges.

mod canvas;
mod noise;
mod palette;
mod person;
mod scene;
mod sprites;

use std::ops::Range;

use image::RgbaImage;

use canvas::{Canvas, from_bytes, mix, round};
use palette::Palette;
pub use person::{PERSON, clothes, dressed, little_person};
use scene::{CampFire, Castle, Kind, Ore, Scene, Tree};

/// Which land: each theme of the app has its own sky and ground.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Emerald,
    Diamond,
    Amethyst,
    Copper,
    Quartz,
}

/// An order for a picture of the land.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Paint {
    pub place: Place,
    /// Night, for a world that's off.
    pub asleep: bool,
    /// How much is built: 0 only a camp, 1 also a cabin, 2 also a tower, 3 a whole castle.
    pub built: u8,
    /// What the rock sinks into: the app's background.
    pub stone: [u8; 3],
    pub ore: [u8; 3],
    pub rock: [u8; 3],
}

/// A finished picture, and what the app needs to put people on it.
pub struct Land {
    /// The picture, one pixel for each dot.
    pub picture: RgbaImage,
    /// The foot of the fire: people stand around it.
    pub fire: (u32, u32),
    /// The row of the grass, for each column of the picture.
    pub ground: Vec<u32>,
}

/// The picture on Home. `under` is how many rows of soil and rock lie below the grass at the
/// fire; the sky takes the rest of the height. A narrow picture is cut around the fire, a wide
/// one shows more land on both sides.
pub fn home(paint: &Paint, width: u32, height: u32, under: u32) -> Land {
    let palette = Palette::of(paint);
    let view = View::home(width, height, under);

    // The cabin and the castle move closer to the fire when they'd be cut off, and go away when
    // there's no room for that.
    let too_far_left = (view.left + 4 - HOME_CABIN).max(0);
    let cabin_move = (too_far_left + 7) / 8 * 8;
    let has_cabin = paint.built >= 1 && cabin_move <= 16;
    let castle = HOME_CASTLE.min(view.right() - 76);
    let has_castle = paint.built >= 2 && castle >= 306;

    let mut trees = HOME_TREES.to_vec();
    if !has_cabin {
        trees.extend(CABIN_TREES);
    }
    let mut steps = HOME_STEPS;
    for (column, _) in &mut steps[HOME_CABIN_STEPS] {
        *column += cabin_move;
    }
    let mut scene = home_scene(paint, palette, &view);
    if paint.asleep {
        hang_the_moon(&mut scene);
    }
    if has_castle {
        scene.hill = castle + 33;
        scene.castle = Some(Castle {
            x: castle,
            whole: paint.built >= 3,
            flag: scene.ore,
        });
    }
    let scene = Scene {
        steps: &steps,
        trees: &trees,
        cabin: has_cabin.then_some(HOME_CABIN + cabin_move),
        fences: &[(-128, 4), (352, 5), (618, 4)],
        lanterns: &HOME_LANTERNS,
        fire: Some(HOME_CAMP_FIRE),
        birds: !paint.asleep,
        sparks: true,
        ..scene
    };
    finish(&scene, HOME_FIRE, scene.paint())
}

/// The land for making a world: Home's land before anybody lived there, the sun in the middle. Early in the morning; or at night, asleep. `camp`: there's a fire on it now, and it's
/// as bright as Home.
pub fn field(paint: &Paint, width: u32, height: u32, camp: bool) -> Land {
    let view = View {
        left: HOME_SUN - width as i32 / 2,
        ..View::home(width, height, (height * 3 / 10).clamp(66, 115))
    };
    let palette = match camp || paint.asleep {
        true => Palette::of(paint),
        false => Palette::dawn(paint.place),
    };
    let mut trees = HOME_TREES.to_vec();
    trees.extend(CABIN_TREES);
    let mut scene = Scene {
        trees: &trees,
        clouds: &FIELD_CLOUDS,
        ..home_scene(paint, palette, &view)
    };
    if paint.asleep {
        hang_the_moon(&mut scene);
        // Out of the way of the words in the middle.
        scene.sun_x = HOME_SUN + width as i32 * 2 / 5;
    }
    if camp {
        scene.fire = Some(HOME_CAMP_FIRE);
        scene.lanterns = &HOME_LANTERNS;
        scene.birds = true;
        scene.sparks = true;
    }
    finish(&scene, HOME_FIRE, scene.paint())
}

/// The strip on top of every other page, usually 54 dots high. Lower than 40, only its sky fits.
pub fn strip(paint: &Paint, width: u32, height: u32) -> Land {
    let palette = Palette::of(paint);
    let only_sky = height < 40;
    // A low strip is the top of a usual one.
    let grass = if only_sky { 40 } else { height as i32 - 14 };
    let view = View {
        left: STRIP_FIRE - round(f64::from(width) * 0.5),
        width,
        height,
        grass,
        horizon: grass - 6,
    };
    let scene = Scene {
        scale: 0.2,
        sun_y: None,
        // Far away: there's no hill in the strip.
        hill: -10_000,
        hill_pines: false,
        clouds: &[],
        streaks: &[],
        quiet: &[(14, 4, 80, 18)],
        block: 4,
        steps: &STRIP_STEPS,
        dirt: 4,
        sink: 7,
        trees: &STRIP_TREES,
        ores: &[],
        fire: (!only_sky).then_some(CampFire {
            x: STRIP_FIRE,
            small: true,
        }),
        ..home_scene(paint, palette.with_strip_sky(), &view)
    };
    let mut canvas = scene.paint();
    if paint.place != Place::Quartz {
        canvas.tint_all(scene.stone, 0.16);
    }
    finish(&scene, STRIP_FIRE, canvas)
}

/// The picture on Friends: a fire inside, a closed gate, and room for somebody outside on the
/// right. Also tells which columns the gate takes up.
pub fn gate(paint: &Paint, width: u32, height: u32) -> (Land, Range<u32>) {
    let palette = if paint.asleep {
        Palette::asleep(paint.place)
    } else {
        Palette::evening(paint.place)
    };
    // The middle of the picture is between the fire and the right end of the fence.
    let left = 149 - width as i32 / 2;
    let grass = height as i32 - 12;
    let view = View {
        left,
        width,
        height,
        grass,
        horizon: (grass - 26).max(1),
    };
    let scene = Scene {
        design: 299,
        scale: 0.7,
        seed: 21,
        sun_x: 257.min(view.right() - 16),
        sun_y: Some(26),
        gap: 30.0,
        clearing: (158.5, 56.8),
        hill: 265,
        hill_pines: false,
        clouds: &GATE_CLOUDS,
        quiet: &[],
        steps: &[],
        trees: &GATE_TREES,
        ores: &[],
        fire: Some(CampFire {
            x: GATE_FIRE,
            small: false,
        }),
        gate: Some(GATE),
        sparks: true,
        ..home_scene(paint, palette, &view)
    };
    let land = finish(&scene, GATE_FIRE, scene.paint());
    let column = |x: i32| (x - left).clamp(0, width as i32) as u32;
    (land, column(GATE)..column(GATE + sprites::GATE_WIDTH))
}

/// Which part of the land a picture shows.
struct View {
    /// The land's column at the picture's left edge.
    left: i32,
    width: u32,
    height: u32,
    /// The row of the grass at the fire.
    grass: i32,
    horizon: i32,
}

impl View {
    /// A picture of Home's land, with the fire a little right of the middle.
    fn home(width: u32, height: u32, under: u32) -> View {
        let grass = height as i32 - under as i32;
        View {
            left: HOME_FIRE - round(f64::from(width) * 0.516),
            width,
            height,
            grass,
            horizon: (grass - 38).max(grass / 2).max(1),
        }
    }

    /// The land's column just past the right edge.
    fn right(&self) -> i32 {
        self.left + self.width as i32
    }
}

/// Home's land with nothing built on it. The other pictures change what's different in them.
fn home_scene(paint: &Paint, palette: Palette, view: &View) -> Scene<'static> {
    let (mut ore, mut rock) = (from_bytes(paint.ore), from_bytes(paint.rock));
    if paint.asleep {
        let shade = palette::night_shade(paint.place);
        ore = mix(ore, shade, 0.35);
        let amount = if paint.place == Place::Quartz {
            0.4
        } else {
            0.2
        };
        rock = mix(rock, shade, amount);
    }
    Scene {
        palette,
        asleep: paint.asleep,
        stone: from_bytes(paint.stone),
        ore,
        rock,
        left: view.left,
        width: view.width,
        height: view.height,
        design: 440,
        grass: view.grass,
        horizon: view.horizon,
        scale: 1.0,
        seed: 7,
        sun_x: HOME_SUN,
        sun_y: Some(view.horizon - round(f64::from(scene::sun_radius(1.0)) * 0.55)),
        gap: 44.0,
        clearing: (233.2, 83.6),
        hill: HOME_CASTLE + 33,
        clouds: &HOME_CLOUDS,
        streaks: &STREAKS,
        quiet: &[(14, 6, 72, 16), (6, 30, 136, 34)],
        block: 8,
        steps: &HOME_STEPS,
        dirt: 15,
        sink: 26,
        trees: &[],
        hill_pines: true,
        cabin: None,
        castle: None,
        gate: None,
        fences: &[],
        lanterns: &[],
        ores: &HOME_ORES,
        fire: None,
        birds: false,
        sparks: false,
    }
}

/// Puts the moon where it belongs at night: low enough to be seen under the buttons at the top.
fn hang_the_moon(scene: &mut Scene) {
    scene.sun_x = 299;
    scene.sun_y = Some((scene.horizon * 36 / 100).max(34));
}

/// Puts a painted scene together with where its fire and its ground are.
fn finish(scene: &Scene, fire: i32, canvas: Canvas) -> Land {
    let row = |x| scene.ground(x).clamp(0, scene.height as i32) as u32;
    Land {
        fire: ((fire - scene.left).max(0) as u32, row(fire)),
        ground: (scene.left..canvas.right()).map(row).collect(),
        picture: canvas.into_picture(),
    }
}

// Home's land. Its middle 440 columns, from 0 on, are what a window of the usual size shows; the
// rest is for wider windows.

/// The fire's middle column.
const HOME_FIRE: i32 = 227;
/// The column the sun stands over.
const HOME_SUN: i32 = 233;
const HOME_CAMP_FIRE: CampFire = CampFire {
    x: HOME_FIRE,
    small: false,
};
/// A lantern at each end of the flat part.
const HOME_LANTERNS: [i32; 2] = [140, 320];
/// The cabin's left edge.
const HOME_CABIN: i32 = 53;
/// The castle's left edge.
const HOME_CASTLE: i32 = 341;

/// Flat from 120 to 327, where people stand around the fire.
const HOME_STEPS: [(i32, i32); 15] = [
    (-10_000, 2),
    (-216, 1),
    (-168, 2),
    (-120, 3),
    (-72, 4),
    (-32, 3),
    (56, 2),
    (88, 1),
    (120, 0),
    (328, 1),
    (352, 2),
    (480, 3),
    (528, 4),
    (576, 3),
    (616, 2),
];

/// Those of [`HOME_STEPS`] that the cabin stands on.
const HOME_CABIN_STEPS: Range<usize> = 6..8;

const HOME_TREES: [Tree; 31] = [
    (9, 44, Kind::Pine),
    (24, 34, Kind::Pine),
    (42, 26, Kind::Pine),
    (108, 30, Kind::Round),
    (308, 24, Kind::Round),
    (425, 46, Kind::Pine),
    (409, 34, Kind::Pine),
    (394, 26, Kind::Pine),
    (438, 38, Kind::Pine),
    // To the left.
    (-8, 32, Kind::Pine),
    (-26, 24, Kind::Pine),
    (-58, 40, Kind::Pine),
    (-44, 30, Kind::Round),
    (-90, 28, Kind::Pine),
    (-140, 26, Kind::Round),
    (-158, 34, Kind::Round),
    (-178, 30, Kind::Pine),
    (-196, 46, Kind::Pine),
    (-212, 36, Kind::Pine),
    (-236, 50, Kind::Pine),
    (-250, 34, Kind::Pine),
    // To the right.
    (454, 28, Kind::Pine),
    (476, 32, Kind::Round),
    (508, 30, Kind::Pine),
    (536, 40, Kind::Pine),
    (550, 52, Kind::Pine),
    (566, 34, Kind::Pine),
    (600, 30, Kind::Round),
    (646, 38, Kind::Pine),
    (660, 48, Kind::Pine),
    (676, 36, Kind::Pine),
];

/// What grows where the cabin isn't yet.
const CABIN_TREES: [Tree; 2] = [(64, 34, Kind::Pine), (82, 26, Kind::Round)];

const HOME_CLOUDS: [(f64, f64, i32, i32); 11] = [
    (0.02, 0.6, 54, 7),
    (0.36, 0.47, 60, 9),
    (0.49, 0.76, 30, 3),
    (0.64, 0.6, 40, 5),
    (0.735, 0.31, 50, 7),
    (0.93, 0.68, 52, 6),
    (-0.2, 0.4, 56, 7),
    (-0.46, 0.62, 48, 6),
    (1.12, 0.44, 46, 6),
    (1.26, 0.26, 58, 8),
    (1.4, 0.6, 50, 6),
];

/// Over the field: none in the middle of the sky, where the words are.
const FIELD_CLOUDS: [(f64, f64, i32, i32); 7] = [
    (0.02, 0.52, 54, 7),
    (0.49, 0.76, 30, 3),
    (0.86, 0.26, 40, 5),
    (0.95, 0.58, 52, 6),
    (-0.2, 0.34, 56, 7),
    (-0.46, 0.62, 48, 6),
    (1.16, 0.44, 46, 6),
];

const STREAKS: [(f64, f64, i32); 9] = [
    (0.1, 0.74, 34),
    (0.27, 0.8, 24),
    (0.44, 0.84, 60),
    (0.58, 0.88, 44),
    (0.7, 0.79, 30),
    (-0.14, 0.82, 40),
    (-0.36, 0.76, 28),
    (1.06, 0.8, 36),
    (1.3, 0.74, 42),
];

const HOME_ORES: [Ore; 21] = [
    ore(6, 7, 0, 1.0),
    ore(33, 19, 2, 0.45),
    ore(70, 18, 1, 1.0),
    ore(103, 23, 3, 0.4),
    ore(145, 24, 2, 0.7),
    ore(189, 27, 0, 1.0),
    ore(264, 27, 3, 0.5),
    ore(293, 23, 1, 1.0),
    ore(348, 17, 2, 0.5),
    ore(389, 7, 0, 1.0),
    ore(416, 15, 1, 0.6),
    // To the left.
    ore(-24, 12, 1, 0.5),
    ore(-62, 0, 3, 1.0),
    ore(-98, 14, 2, 0.45),
    ore(-146, 16, 0, 1.0),
    ore(-200, 20, 1, 0.6),
    // To the right.
    ore(458, 10, 3, 1.0),
    ore(500, 9, 2, 0.5),
    ore(542, -2, 1, 1.0),
    ore(590, 14, 0, 0.5),
    ore(638, 16, 3, 1.0),
];

/// One line of the list above.
const fn ore(x: i32, depth: i32, shape: usize, bright: f32) -> Ore {
    Ore {
        x,
        depth,
        shape,
        bright,
    }
}

// The strip's land.

const STRIP_FIRE: i32 = 220;

const STRIP_STEPS: [(i32, i32); 9] = [
    (-10_000, 1),
    (-188, 2),
    (-136, 1),
    (-92, 0),
    (-40, 1),
    (44, 0),
    (400, 1),
    (492, 2),
    (560, 1),
];

const STRIP_TREES: [Tree; 30] = [
    (5, 15, Kind::Pine),
    (18, 12, Kind::Pine),
    (31, 9, Kind::Pine),
    (66, 11, Kind::Round),
    (92, 10, Kind::Pine),
    (101, 13, Kind::Pine),
    (158, 11, Kind::Round),
    (299, 12, Kind::Round),
    (334, 12, Kind::Pine),
    (345, 9, Kind::Pine),
    (378, 11, Kind::Round),
    (409, 13, Kind::Pine),
    (422, 16, Kind::Pine),
    (436, 12, Kind::Pine),
    // To the left.
    (-14, 10, Kind::Round),
    (-34, 14, Kind::Pine),
    (-62, 9, Kind::Pine),
    (-104, 12, Kind::Round),
    (-148, 12, Kind::Pine),
    (-160, 16, Kind::Pine),
    (-174, 10, Kind::Pine),
    (-206, 11, Kind::Round),
    (-222, 13, Kind::Pine),
    // To the right.
    (462, 11, Kind::Round),
    (498, 10, Kind::Pine),
    (514, 15, Kind::Pine),
    (528, 12, Kind::Pine),
    (574, 12, Kind::Round),
    (612, 13, Kind::Pine),
    (644, 11, Kind::Round),
];

// The gate's land, designed 299 columns wide.

/// The gate's left edge.
const GATE: i32 = 150;
const GATE_FIRE: i32 = 78;

const GATE_TREES: [Tree; 18] = [
    (6, 44, Kind::Pine),
    (18, 32, Kind::Pine),
    (36, 38, Kind::Pine),
    (269, 40, Kind::Pine),
    (284, 50, Kind::Pine),
    (295, 36, Kind::Pine),
    // To the left.
    (-10, 36, Kind::Pine),
    (-30, 28, Kind::Round),
    (-52, 46, Kind::Pine),
    (-68, 34, Kind::Pine),
    (-94, 30, Kind::Round),
    (-112, 42, Kind::Pine),
    // To the right.
    (314, 44, Kind::Pine),
    (336, 30, Kind::Round),
    (358, 38, Kind::Pine),
    (372, 48, Kind::Pine),
    (394, 28, Kind::Round),
    (412, 40, Kind::Pine),
];

const GATE_CLOUDS: [(f64, f64, i32, i32); 5] = [
    (0.55, 0.4, 60, 6),
    (0.1, 0.5, 50, 6),
    (0.86, 0.62, 50, 5),
    (-0.2, 0.34, 46, 6),
    (1.15, 0.44, 52, 6),
];

#[cfg(test)]
mod tests;
