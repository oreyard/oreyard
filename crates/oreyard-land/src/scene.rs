//! Paints one scene: the sky, then everything from the far mountains to the grass at your feet,
//! each layer over the one behind it.
//!
//! Places are counted in dots of the land, not of the picture: column 0 is the left edge of the
//! land as it was designed, and a wider picture also shows columns below 0.

use super::canvas::{BLACK, Canvas, Color, WHITE, dither, hex, mix, round};
use super::noise::{self, Dice};
use super::palette::Palette;
use super::sprites;

/// What kind of tree.
#[derive(Clone, Copy)]
pub enum Kind {
    Pine,
    Round,
}

/// A tree: its column, its height and its kind.
pub type Tree = (i32, i32, Kind);

/// The camp fire.
#[derive(Clone, Copy)]
pub struct CampFire {
    pub x: i32,
    pub small: bool,
}

/// The castle, or the first tower of it.
#[derive(Clone, Copy)]
pub struct Castle {
    pub x: i32,
    pub whole: bool,
    pub flag: Color,
}

/// A vein of ore in the rock.
#[derive(Clone, Copy)]
pub struct Ore {
    pub x: i32,
    /// How far under the lowest grass.
    pub depth: i32,
    /// Which of the shapes in [`VEINS`].
    pub shape: usize,
    /// 1 is bright; less sinks into the rock.
    pub bright: f32,
}

/// The shapes ore comes in: where its little blocks are.
const VEINS: [&[(i32, i32)]; 4] = [
    &[(0, 0), (1, 0), (0, 1), (2, 2), (3, 2), (3, 1)],
    &[(1, 0), (0, 1), (1, 1), (3, 0), (3, 2)],
    &[(0, 0), (2, 0), (2, 1), (3, 1), (1, 3)],
    &[(0, 1), (1, 1), (2, 0), (3, 2)],
];

/// Everything there is to know about one scene.
pub struct Scene<'a> {
    pub palette: Palette,
    pub asleep: bool,
    /// What the rock sinks into: the app's background.
    pub stone: Color,
    pub ore: Color,
    pub rock: Color,

    /// The land's column at the picture's left edge.
    pub left: i32,
    pub width: u32,
    pub height: u32,
    /// How wide the land was designed. Clouds and stars are placed by it.
    pub design: i32,
    /// The row of the lowest grass.
    pub grass: i32,
    /// The row where sky and lake meet.
    pub horizon: i32,
    /// How big the background is: 1 on Home.
    pub scale: f64,
    /// Any number; another one grows other mountains.
    pub seed: i32,

    /// The sun's (or moon's) column. The light comes from there, even when `sun_y` is nothing
    /// and it isn't painted.
    pub sun_x: i32,
    pub sun_y: Option<i32>,
    /// How far the mountains stay away from the sun.
    pub gap: f64,
    /// The middle of the forest's clearing, and how far it reaches.
    pub clearing: (f64, f64),
    /// The middle of the hill.
    pub hill: i32,
    /// Clouds: across (0 to 1 over the design), down (0 to 1 over the sky), width, height.
    pub clouds: &'a [(f64, f64, i32, i32)],
    /// Thin clouds: across, down, width.
    pub streaks: &'a [(f64, f64, i32)],
    /// Parts of the picture without stars, because words stand there: x, y, width, height.
    pub quiet: &'a [(i32, i32, i32, i32)],

    /// The size of a block of land.
    pub block: i32,
    /// Where the ground changes its height: from this column on, it is so many blocks higher.
    pub steps: &'a [(i32, i32)],
    /// How deep the earth goes before the rock starts.
    pub dirt: i32,
    /// How deep the rock goes before it's all `stone`.
    pub sink: i32,

    pub trees: &'a [Tree],
    /// Pines on the hill.
    pub hill_pines: bool,
    pub cabin: Option<i32>,
    pub castle: Option<Castle>,
    pub gate: Option<i32>,
    pub fences: &'a [(i32, i32)],
    pub lanterns: &'a [i32],
    pub ores: &'a [Ore],
    pub fire: Option<CampFire>,
    pub birds: bool,
    pub sparks: bool,
}

impl Scene<'_> {
    /// Paints the scene.
    pub fn paint(&self) -> Canvas {
        let mut canvas = Canvas::new(self.left, self.width, self.height, self.stone);
        let c = &mut canvas;
        self.paint_sky(c);
        self.paint_stars(c);
        if let Some(y) = self.sun_y {
            if self.palette.moon {
                self.paint_moon(c, y);
            } else {
                self.paint_sun(c, y);
            }
        }
        self.paint_clouds(c);
        let scale = self.scale;
        let far = Mountains {
            height: 58.0 * scale * self.taller(),
            foot: self.horizon + 2,
            wide: 70.0,
            seed: self.seed + 11,
            colors: self.palette.far,
            haze: 0.6,
        };
        let near = Mountains {
            height: 34.0 * scale * self.taller(),
            foot: self.horizon + 5,
            wide: 46.0,
            seed: self.seed + 23,
            colors: self.palette.near,
            haze: 0.5,
        };
        self.paint_mountains(c, &far);
        self.paint_mountains(c, &near);
        self.paint_lake(c);
        self.paint_forest(c);
        self.paint_hill(c);
        self.paint_buildings(c);
        for x in self.left..c.right() {
            self.paint_ground(c, x);
        }
        for ore in self.ores {
            self.paint_ore(c, ore);
        }
        self.paint_fire(c);
        self.paint_lights(c);
        if let Some(x) = self.gate {
            let y = self.ground(x);
            sprites::gate(c, x, y, &self.palette, self.palette.lights);
        }
        if self.birds {
            self.paint_birds(c);
        }
        canvas
    }

    /// The row of the grass in one column.
    pub fn ground(&self, x: i32) -> i32 {
        // Every column of a block is as high as its first.
        let start = x.div_euclid(self.block) * self.block;
        let passed = self.steps.iter().rev().find(|(from, _)| *from <= start);
        let blocks = passed.map_or(0, |(_, blocks)| *blocks);
        self.grass - blocks * self.block
    }

    /// Under a sky that's higher than designed, the mountains grow too.
    fn taller(&self) -> f64 {
        1.0 + (f64::from(self.horizon - 125) / 260.0).max(0.0)
    }

    /// The column of a place on the design: 0 is its left edge, 1 its right.
    fn across(&self, place: f64) -> f64 {
        place * f64::from(self.design)
    }

    /// The row of a place in the sky: 0 is the top, 1 the horizon.
    fn down(&self, place: f64) -> f64 {
        place * f64::from(self.horizon)
    }

    /// 1 in the middle of the clearing, 0 outside.
    fn in_clearing(&self, x: i32) -> f64 {
        let (middle, reach) = self.clearing;
        let away = (f64::from(x) - middle) / reach;
        (1.0 - away * away).max(0.0)
    }

    fn paint_sky(&self, canvas: &mut Canvas) {
        const STEPS: f64 = 26.0;
        let colors: Vec<Color> = (0..=STEPS as usize)
            .map(|step| self.palette.sky_at(step as f32 / STEPS as f32))
            .collect();
        for y in 0..=(self.horizon + 8).min(canvas.height - 1) {
            let height = f64::from(y) / f64::from(self.horizon) * STEPS;
            for x in self.left..canvas.right() {
                let step = (height + dither(x, y)) as usize;
                canvas.dot(x, y, colors[step.min(colors.len() - 1)]);
            }
        }
    }

    fn paint_stars(&self, canvas: &mut Canvas) {
        const STAR: Color = hex(0xeef6ee);
        let palette = &self.palette;
        let strength = if palette.moon { 1.0 } else { 0.7 };
        let count = f64::from(self.design * self.horizon) / 150.0 * f64::from(palette.stars);
        // Each stretch of sky as wide as the design has its own stars, so a wider window adds
        // some without moving the others.
        let first = self.left.div_euclid(self.design);
        let last = canvas.right().div_euclid(self.design);
        for stretch in first..=last {
            let mut dice = Dice::new(self.seed + 90 + stretch * 1009);
            for _ in 0..count.ceil() as i32 {
                let x = stretch * self.design + dice.below(self.design);
                let y = self.down(dice.roll().powf(1.5) * 0.75) as i32;
                let bright = dice.roll();
                let hidden = |&(left, top, width, height): &(i32, i32, i32, i32)| {
                    let column = x - self.left;
                    (left..left + width).contains(&column) && (top..top + height).contains(&y)
                };
                if self.quiet.iter().any(hidden) {
                    continue;
                }
                let fading = 1.0 - f64::from(y) / f64::from(self.horizon);
                let amount = (0.15 + bright * 0.6) * strength * fading;
                canvas.tint(x, y, STAR, amount as f32);
                if bright > 0.94 && palette.moon {
                    for (x, y) in [(x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)] {
                        canvas.tint(x, y, STAR, 0.25);
                    }
                }
            }
        }
    }

    fn paint_moon(&self, canvas: &mut Canvas, y: i32) {
        let palette = &self.palette;
        canvas.glow(self.sun_x, y, 46, palette.glow, 0.5, 1.0);
        let shade = mix(palette.sun, palette.sky[2], 0.18);
        for down in -9..=9 {
            for across in -9..=9 {
                let (i, j) = (f64::from(across), f64::from(down));
                // A disc with a bite out of it.
                if i.hypot(j) < 9.3 && (i - 5.0).hypot(j + 3.0) > 8.2 {
                    let bright = (i - 4.0).hypot(j + 2.0) > 9.6;
                    let color = if bright { palette.sun } else { shade };
                    canvas.dot(self.sun_x + across, y + down, color);
                }
            }
        }
    }

    fn paint_sun(&self, canvas: &mut Canvas, y: i32) {
        let light = if self.palette.lights { 0.42 } else { 0.2 };
        let reach = round(90.0 * self.scale);
        canvas.glow(self.sun_x, y, reach, self.palette.glow, light, 1.5);
        let radius = sun_radius(self.scale);
        for down in -radius..=radius {
            for across in -radius..=radius {
                if f64::from(across).hypot(f64::from(down)) < f64::from(radius) + 0.2 {
                    canvas.dot(self.sun_x + across, y + down, self.palette.sun);
                }
            }
        }
    }

    fn paint_clouds(&self, canvas: &mut Canvas) {
        let palette = &self.palette;
        let mut dice = Dice::new(self.seed + 5);
        for &(across, down, width, height) in self.clouds {
            let x = round(self.across(across));
            let y = round(self.down(down));
            let amount = if palette.moon {
                0.45
            } else {
                0.38 + 0.45 * down
            };
            self.paint_cloud(canvas, (x, y), (width, height), amount as f32, &mut dice);
        }
        let strength = if palette.moon { 0.14 } else { 0.32 };
        for &(across, down, width) in self.streaks {
            let x = round(self.across(across));
            let y = round(self.down(down));
            for column in 0..width {
                let along = f64::from(column) / f64::from(width);
                let fading = (std::f64::consts::PI * along).sin().sqrt();
                canvas.tint(x + column, y, palette.cloud[2], (strength * fading) as f32);
            }
        }
    }

    /// One cloud: a flat bottom, and a few round bumps next to each other on top.
    fn paint_cloud(
        &self,
        canvas: &mut Canvas,
        (x, y): (i32, i32),
        (width, height): (i32, i32),
        amount: f32,
        dice: &mut Dice,
    ) {
        let (wide, high) = (f64::from(width), f64::from(height));
        let count = 4 + dice.below(3);
        let bumps: Vec<(f64, f64, f64)> = (0..count)
            .map(|bump| {
                let along = (f64::from(bump) + 0.5) / f64::from(count);
                let middle =
                    f64::from(x) + wide * (0.12 + 0.76 * along) + (dice.roll() - 0.5) * 4.0;
                let lower_at_the_ends = 1.0 - (along - 0.5).abs() * 1.1;
                let top = high * (0.4 + 0.6 * dice.roll()) * lower_at_the_ends;
                let reach = wide / f64::from(count) * (0.62 + dice.roll() * 0.4);
                (middle, top, reach)
            })
            .collect();
        for column in 0..width {
            let mut top = 0.0_f64;
            for &(middle, bump, reach) in &bumps {
                let away = (f64::from(x + column) - middle) / reach;
                if away.abs() < 1.0 {
                    top = top.max(bump * (1.0 - away * away).sqrt());
                }
            }
            let top = round(top);
            let from_end = f64::from(column.min(width - column)) / wide;
            let bottom = if from_end > 0.2 {
                2
            } else if from_end > 0.08 {
                1
            } else {
                0
            };
            for up in -bottom..=top {
                let part = f64::from(up + bottom) / (high + f64::from(bottom));
                let color = if part < 0.2 {
                    self.palette.cloud[2]
                } else if part < 0.62 {
                    self.palette.cloud[1]
                } else {
                    self.palette.cloud[0]
                };
                let soft_edge = if up == top && top > 2 { 0.75 } else { 1.0 };
                canvas.tint(x + column, y - up, color, amount * soft_edge);
            }
        }
    }

    fn paint_mountains(&self, canvas: &mut Canvas, mountains: &Mountains) {
        let &Mountains {
            height,
            foot,
            wide,
            seed,
            colors,
            haze,
        } = mountains;
        let [shadow, light] = colors;
        let ridge = mix(light, self.palette.sun, 0.3);
        for x in self.left..canvas.right() {
            let column = f64::from(x);
            let sharp = 1.0 - (noise::rough_wave(column / wide, seed, 5) * 2.0 - 1.0).abs();
            let from_sun = f64::from(x - self.sun_x);
            let lower_at_the_sun = 1.0 - 0.86 * (-(from_sun / self.gap).powi(2)).exp();
            let big_wave = 0.6 + 0.4 * noise::wave(column / (wide * 1.7), seed + 9);
            let peak = (sharp.powf(1.6) * 0.85 + 0.25) * big_wave;
            let top = round(f64::from(foot) - lower_at_the_sun * height * peak);
            // The folds of the rock lean away from the sun.
            let lean = if x < self.sun_x { -0.75 } else { 0.75 };
            for y in top.max(0)..=(self.horizon + 14).min(canvas.height - 1) {
                let depth = f64::from(y - top);
                let fold = noise::patches((column + lean * depth) / 7.0, depth / 34.0, seed + 20);
                let color = if y == top {
                    ridge
                } else if fold > 0.5 + depth * 0.012 {
                    light
                } else {
                    shadow
                };
                let low = f64::from(y - self.horizon) / (height * 0.75) + 1.0;
                let mist = (low.clamp(0.0, 1.0) * 5.0 + dither(x, y)).floor() / 5.0;
                let mist = mist.clamp(0.0, 1.0) as f32 * haze;
                canvas.dot(x, y, mix(color, self.palette.haze, mist));
            }
        }
    }

    fn paint_lake(&self, canvas: &mut Canvas) {
        let palette = &self.palette;
        let top = self.horizon + 2;
        // Behind the forest, only crumbs of the light on the water would show.
        let open = self.in_clearing(self.sun_x) > 0.4;
        for y in top.max(0)..(self.grass + 4).min(canvas.height) {
            let near = (f64::from(y - top) / (24.0 * self.scale)).clamp(0.0, 1.0);
            let sky = palette.sky_at((1.0 - near * 0.6) as f32);
            let water = mix(sky, palette.forest[0], 0.28);
            let rippled = mix(water, palette.cloud[2], 0.35);
            // The sun's path on the water gets wider on this side.
            let width = if palette.moon { 4.0 } else { 8.0 };
            let width = width + near * 12.0 * noise::wave(f64::from(y) * 0.9, 3);
            let strength = if palette.moon { 0.35 } else { 0.75 };
            for x in self.left..canvas.right() {
                let ripple = (y - top) % 3 == 1
                    && noise::patches(f64::from(x) / 9.0, f64::from(y) * 3.0, self.seed + 2) > 0.6;
                let mut color = if ripple { rippled } else { water };
                let on_path = open && f64::from((x - self.sun_x).abs()) < width;
                if on_path && (y % 2 == 1 || noise::at_dot(x >> 2, y, 3) > 0.35) {
                    color = mix(color, palette.sun, strength);
                }
                canvas.dot(x, y, color);
            }
        }
    }

    fn paint_forest(&self, canvas: &mut Canvas) {
        let [dark, light] = self.palette.forest;
        let scale = self.scale;
        let seed = self.seed + 41;
        let top = |x: i32| {
            let wave = noise::rough_wave(f64::from(x) / 60.0, seed, 3);
            let y = f64::from(self.horizon) + 9.0 * scale - 15.0 * scale * wave;
            round(y + self.in_clearing(x) * 22.0 * scale)
        };
        for x in self.left..canvas.right() {
            let top = top(x);
            for y in top.max(0)..=(self.grass + 20).min(canvas.height - 1) {
                let depth = (f64::from(y - top) / (16.0 * scale)).clamp(0.0, 1.0);
                let step = (depth * 4.0 + dither(x, y)).floor() / 4.0;
                canvas.dot(x, y, mix(dark, light, step as f32));
            }
        }
        let pine = [dark, dark, dark, mix(light, self.palette.haze, 0.15)];
        let start = -4;
        let end = if self.left < start { self.left } else { start };
        // Pines from the design's left edge to the right, then from there to the left, so they
        // stay where they are when the window gets wider.
        for (direction, end, seed) in [(1, canvas.right(), seed), (-1, end, seed + 1)] {
            let mut dice = Dice::new(seed);
            let mut x = start;
            while (end + 4 * direction - x) * direction > 0 {
                let height = round((5.0 + dice.roll() * 9.0) * scale.max(0.55));
                if self.in_clearing(x) < 0.55 {
                    sprites::pine(canvas, x, top(x) + 2, height, &pine);
                }
                x += (2 + dice.below(4)) * direction;
            }
        }
    }

    /// The row of the hill's grass in one column.
    fn hill_top(&self, x: i32) -> i32 {
        let away = f64::from(x - self.hill) / (86.0 * self.scale);
        let bump = (1.0 - away * away).max(0.0).powf(1.2);
        let rough = 4.0 * noise::rough_wave(f64::from(x) / 16.0, self.seed + 3, 2);
        round(f64::from(self.grass - 6) - 34.0 * self.scale * bump - rough)
    }

    fn paint_hill(&self, canvas: &mut Canvas) {
        let palette = &self.palette;
        let [dark, light] = palette.hill;
        for x in self.left..canvas.right() {
            let wave = noise::rough_wave(f64::from(x) / 30.0, self.seed + 8, 2);
            let meadow = f64::from(self.grass - 2) - 6.0 * self.scale * wave;
            let meadow = round(meadow + self.in_clearing(x) * 10.0);
            let top = self.hill_top(x).min(meadow);
            for y in top.max(0)..=(self.grass + 20).min(canvas.height - 1) {
                let color = match y - top {
                    0 => mix(light, palette.grass[0], 0.35),
                    1 | 2 => mix(light, palette.grass[1], 0.25),
                    depth => {
                        let depth = (f64::from(depth) / 14.0).min(1.0);
                        let step = (depth * 4.0 + dither(x, y)).floor() / 4.0;
                        mix(light, dark, step as f32)
                    }
                };
                canvas.dot(x, y, color);
            }
        }
    }

    /// Everything that stands behind the people: the castle, trees, the cabin, fences, lanterns.
    fn paint_buildings(&self, canvas: &mut Canvas) {
        let palette = &self.palette;
        if let Some(castle) = self.castle {
            let foot = self.hill_top(castle.x + 33) + 4;
            let lit = palette.lights;
            sprites::castle(
                canvas,
                castle.x,
                foot,
                palette,
                castle.flag,
                lit,
                castle.whole,
            );
        }
        if self.hill_pines {
            let colors = palette.leaf.map(|color| mix(color, palette.hill[1], 0.25));
            let castle = self.hill - 33;
            let mut dice = Dice::new(self.seed + 77);
            for pine in 0..10 {
                let x = castle - 44 + pine * 17 + dice.below(8);
                let in_the_way = x > castle - 4 && x < castle + 68;
                if in_the_way && self.castle.is_some() {
                    continue;
                }
                let height = 12 + dice.below(9);
                sprites::pine(canvas, x, self.hill_top(x) + 3, height, &colors);
            }
        }
        for &(x, height, kind) in self.trees {
            let y = self.ground(x);
            match kind {
                Kind::Pine => sprites::pine(canvas, x, y, height, &palette.leaf),
                Kind::Round => {
                    sprites::tree(canvas, x, y, height, &palette.leaf, self.seed + x);
                }
            }
        }
        if let Some(x) = self.cabin {
            let y = self.ground(x + 20);
            sprites::cabin(canvas, x, y, palette, palette.lights);
            if !self.asleep {
                let smoke = mix(palette.cloud[2], WHITE, 0.2);
                sprites::smoke(canvas, (x + 34, y - 34), 26, smoke, 0.35, 3);
            }
        }
        for &(x, posts) in self.fences {
            sprites::fence(canvas, x, self.ground(x + 2), posts, &palette.wall);
        }
        for &x in self.lanterns {
            sprites::lantern(canvas, x, self.ground(x), &palette.wall, palette.lights);
        }
    }

    /// One column of the ground: grass, earth, and rock that sinks into the app's background.
    fn paint_ground(&self, canvas: &mut Canvas, x: i32) {
        let Palette { grass, dirt, .. } = &self.palette;
        let seed = self.seed;
        let column = f64::from(x);
        let top = self.ground(x);
        let in_block = x.rem_euclid(self.block);

        // A thin layer of earth has thin grass.
        let thin = if self.dirt < 15 { 0.7 } else { 1.0 };
        let corner = if in_block < 2 { 1.0 } else { 0.0 };
        let edge = 5.0 + (noise::at(column, seed + 60) * 3.0).floor() + corner;
        let dirt_end = self.dirt + round(5.0 * noise::rough_wave(column / 13.0, seed + 61, 3));
        let sinking_from = self.smooth_ground(x) + f64::from(self.dirt);

        for y in top..canvas.height {
            let depth = y - top;
            let sunk = (f64::from(y) - sinking_from) / f64::from(self.sink);
            let color = if depth >= dirt_end {
                let color = self.rock_at(x, y, sunk);
                if depth - dirt_end < 2 {
                    mix(color, BLACK, 0.3)
                } else {
                    color
                }
            } else if depth == 0 {
                if noise::at(column, seed + 62) > 0.8 {
                    mix(grass[0], WHITE, 0.18)
                } else {
                    grass[0]
                }
            } else if f64::from(depth) < edge * thin {
                if depth == 1 {
                    if noise::at(column, seed + 63) > 0.6 {
                        grass[0]
                    } else {
                        grass[1]
                    }
                } else if noise::at_dot(x >> 1, y >> 1, seed) > 0.62 {
                    grass[3]
                } else {
                    grass[2]
                }
            } else if f64::from(depth) == edge {
                mix(dirt[2], BLACK, 0.25)
            } else {
                let speckle = noise::at_dot(x >> 1, y >> 1, seed + 64);
                if speckle > 0.82 {
                    dirt[0]
                } else if speckle < 0.2 {
                    dirt[2]
                } else {
                    dirt[1]
                }
            };
            canvas.dot(x, y, color);
        }

        // Blades of grass, and a flower now and then.
        let grows = noise::at(column, seed + 70);
        if grows > 0.55 {
            canvas.dot(x, top - 1, if grows > 0.8 { grass[0] } else { grass[1] });
        }
        if grows > 0.86 {
            canvas.dot(x, top - 2, grass[1]);
        }
        if grows > 0.975 {
            let block = x.div_euclid(self.block);
            let flower = [hex(0xffe28a), hex(0xffffff), hex(0xff9fae)];
            canvas.dot(x, top - 3, flower[block.rem_euclid(3) as usize]);
        }

        // The side of a step, where the ground is higher on one side.
        let before = self.ground(x - 1);
        if before != top {
            let side = if before < top { x - 1 } else { x };
            for y in before.min(top) + 2..before.max(top) {
                canvas.dot(side, y, mix(dirt[2], BLACK, 0.2));
            }
        }
    }

    /// The ground around a column, with its steps smoothed out.
    fn smooth_ground(&self, x: i32) -> f64 {
        let sum: i32 = (-4..=4).map(|i| self.ground(x + i * 6)).sum();
        f64::from(sum) / 9.0
    }

    /// The rock at one dot. `sunk` is 0 where rock starts and 1 where all of it is background.
    fn rock_at(&self, x: i32, y: i32, sunk: f64) -> Color {
        let sunk = sunk.max(0.0);
        if sunk >= 1.0 {
            return self.stone;
        }
        let step = (sunk * 6.0 + dither(x, y) * 0.9).floor() / 6.0;
        let base = mix(self.rock, self.stone, step as f32);
        let clear = 1.0 - sunk as f32;
        let patch = noise::patches(f64::from(x) / 5.5, f64::from(y) / 2.6, self.seed + 67);
        if patch > 0.66 {
            mix(base, WHITE, 0.07 * clear)
        } else if patch < 0.34 {
            mix(base, BLACK, 0.34 * clear)
        } else if noise::at_dot(x >> 2, y >> 1, self.seed + 68) > 0.86 {
            mix(base, WHITE, 0.05 * clear)
        } else {
            base
        }
    }

    /// A vein of ore: Oreyard's own mark.
    fn paint_ore(&self, canvas: &mut Canvas, ore: &Ore) {
        // Where it was designed, so it looks the same at every size.
        const DESIGNED_GRASS: i32 = 163;
        let (left, top) = (ore.x, self.grass + ore.depth);
        let mut dice = Dice::new(left * 31 + (DESIGNED_GRASS + ore.depth) * 7);
        if ore.bright > 0.7 {
            canvas.glow(left + 4, top + 4, 14, self.ore, 0.1, 1.0);
        }
        for &(across, down) in VEINS[ore.shape] {
            let (x, y) = (left + across * 3, top + down * 3);
            let shade = dice.roll() as f32 * 0.25;
            let color = mix(self.rock, mix(self.ore, BLACK, shade), ore.bright);
            let dark = mix(color, BLACK, 0.3);
            canvas.rect(x, y, 3, 3, color);
            canvas.rect(x, y, 3, 1, mix(color, WHITE, 0.35 * ore.bright));
            canvas.rect(x + 2, y + 1, 1, 2, dark);
            canvas.rect(x, y + 2, 3, 1, dark);
        }
    }

    fn paint_fire(&self, canvas: &mut Canvas) {
        let Some(CampFire { x, small }) = self.fire else {
            return;
        };
        let y = self.ground(x);
        let lit = !self.asleep;
        if lit && self.palette.lights {
            let size: f64 = if small { 0.35 } else { 1.0 };
            let amount = 0.36 * size.sqrt() as f32;
            canvas.glow(x, y - 6, round(62.0 * size), hex(0xff9a3c), amount, 1.25);
            canvas.glow(x, y - 5, round(22.0 * size), hex(0xffd27a), 0.35, 1.0);
        }
        if small {
            sprites::small_fire(canvas, x, y, lit);
        } else {
            sprites::fire(canvas, x, y, lit);
        }
        match (lit, small) {
            (true, false) => sprites::smoke(canvas, (x + 1, y - 16), 10, hex(0xffd9a0), 0.16, 5),
            (true, true) => {}
            (false, _) => {
                sprites::smoke(canvas, (x, y - 5), 18, hex(0x8fb0aa), 0.3, 9);
            }
        }
    }

    /// The light of the lanterns and the cabin's windows, and sparks in the air.
    fn paint_lights(&self, canvas: &mut Canvas) {
        if !self.palette.lights {
            return;
        }
        for &x in self.lanterns {
            canvas.glow(x + 4, self.ground(x + 4) - 14, 20, hex(0xffd27a), 0.4, 1.0);
        }
        if let Some(x) = self.cabin {
            canvas.glow(x + 18, self.ground(x + 20) - 9, 26, hex(0xffc860), 0.3, 1.0);
        }
        if self.sparks && !self.asleep {
            const SPARK: Color = hex(0xffe9a0);
            let mut dice = Dice::new(self.seed + 55);
            for _ in 0..14 {
                let x = self.across(0.28 + dice.roll() * 0.5) as i32;
                let y = self.grass - 8 - dice.below(44);
                canvas.tint(x, y, SPARK, 0.75);
                canvas.shine(x + 1, y, SPARK, 0.12);
                canvas.shine(x - 1, y, SPARK, 0.12);
            }
        }
    }

    fn paint_birds(&self, canvas: &mut Canvas) {
        let color = mix(self.palette.sky[2], BLACK, 0.35);
        for (across, down) in [(0.585, 0.5), (0.605, 0.46), (0.632, 0.53)] {
            let (x, y) = (self.across(across) as i32, self.down(down) as i32);
            for (across, down) in [(-2, -1), (-1, 0), (0, 1), (1, 0), (2, -1)] {
                canvas.dot(x + across, y + down, color);
            }
        }
    }
}

/// One row of mountains.
struct Mountains {
    height: f64,
    /// The row of their feet.
    foot: i32,
    /// How wide one mountain is, about.
    wide: f64,
    seed: i32,
    colors: [Color; 2],
    /// How thick the mist at their feet is.
    haze: f32,
}

/// The sun's size for a background of this size.
pub fn sun_radius(scale: f64) -> i32 {
    round(13.0 * scale.min(1.1) + 1.0)
}
