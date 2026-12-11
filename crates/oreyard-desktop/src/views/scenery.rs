//! A little blocky landscape, for behind a page's banner: a sky, a sun, clouds, hills and
//! trees. It's drawn out of squares, so it fits a box of any width without getting blurry.

use gpui::{
    Background, Bounds, Corners, Hsla, IntoElement, Pixels, Window, canvas, fill,
    linear_color_stop, linear_gradient, point, prelude::*, px, rgb, size, white,
};

/// The size of one block.
const BLOCK: f32 = 12.;
/// A tree's trunk.
const TRUNK: u32 = 0x3a2a22;

/// The colours of one landscape.
pub struct Scene {
    sky_top: u32,
    sky_low: u32,
    sun: u32,
    hills: u32,
    ground: u32,
}

pub const DAY: Scene = Scene {
    sky_top: 0x4e93db,
    sky_low: 0xb5dbf5,
    sun: 0xfff3b0,
    hills: 0x63a355,
    ground: 0x3f7d3c,
};

pub const EVENING: Scene = Scene {
    sky_top: 0x5a3f86,
    sky_low: 0xf58b4c,
    sun: 0xffd27a,
    hills: 0x7a4468,
    ground: 0x3a2a50,
};

/// Someone's landscape while they can't get in.
pub const NIGHT: Scene = Scene {
    sky_top: 0x10142b,
    sky_low: 0x333a5e,
    sun: 0xd9deef,
    hills: 0x2b3250,
    ground: 0x1c2138,
};

/// A landscape that fills the box it's put in, whose corners are as round as `corners`. The
/// same `seed` always gives the same one.
pub fn scenery(scene: &'static Scene, seed: u32, corners: Corners<Pixels>) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds, (), window, _| paint(scene, seed, corners, bounds, window),
    )
    .size_full()
}

/// Numbers that look random but are the same every time, so the hills don't jump around
/// whenever the page is drawn again. (The method is called xorshift.)
struct Dice(u32);

impl Dice {
    fn new(seed: u32) -> Dice {
        // It can't start at zero: it would stay there.
        Dice(seed.wrapping_mul(0x9e37_79b9) | 1)
    }

    /// A number from 0 up to, but not including, `sides`.
    fn roll(&mut self, sides: u32) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        // The low bits are the least random.
        (self.0 >> 8) % sides
    }
}

/// The height, in blocks, of each column of a row of hills: every one at most a block
/// higher or lower than the one before.
fn hills(seed: u32, columns: usize, middle: i32) -> Vec<i32> {
    let mut dice = Dice::new(seed);
    let (lowest, highest) = ((middle * 2 / 3).max(1), middle * 4 / 3 + 1);
    let mut height = middle;
    (0..columns)
        .map(|_| {
            let step = match dice.roll(5) {
                0 => -1,
                1 => 1,
                _ => 0,
            };
            height = (height + step).clamp(lowest, highest);
            height
        })
        .collect()
}

fn paint(
    scene: &Scene,
    seed: u32,
    box_corners: Corners<Pixels>,
    bounds: Bounds<Pixels>,
    window: &mut Window,
) {
    let (width, height) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
    let columns = (width / BLOCK) as usize;
    let rows = (height / BLOCK) as i32;
    if columns < 4 || rows < 4 {
        return;
    }

    let sky: Background = linear_gradient(
        180.,
        linear_color_stop(rgb(scene.sky_top), 0.),
        linear_color_stop(rgb(scene.sky_low), 1.),
    );
    window.paint_quad(fill(bounds, sky).corner_radii(box_corners));

    // Paints blocks: `x` from the left and `y` from the bottom, both counted in blocks.
    let mut blocks =
        |x: i32, y: i32, wide: i32, high: i32, color: Hsla, corners: Corners<Pixels>| {
            let left = x as f32 * BLOCK;
            // The last column reaches the edge, over the part of a block that's left there.
            let right = if x + wide >= columns as i32 {
                width
            } else {
                (x + wide) as f32 * BLOCK
            };
            let at = point(
                bounds.left() + px(left),
                bounds.bottom() - px((y + high) as f32 * BLOCK),
            );
            let area = Bounds::new(at, size(px(right - left), px(high as f32 * BLOCK)));
            window.paint_quad(fill(area, color).corner_radii(corners));
        };
    let square = Corners::default();

    let sun = (columns as i32) * 4 / 5;
    blocks(sun, rows * 2 / 3, 3, 3, rgb(scene.sun).into(), square);
    let mut dice = Dice::new(seed + 2);
    for cloud in 0..columns as i32 / 24 + 1 {
        let x = 4 + cloud * 24 + dice.roll(12) as i32;
        let y = rows - 3 - dice.roll(3) as i32;
        if x + 5 < columns as i32 {
            blocks(x, y, 5, 1, white().opacity(0.35), square);
            blocks(x + 1, y + 1, 3, 1, white().opacity(0.35), square);
        }
    }

    for (layer, color, middle) in [(0, scene.hills, rows / 2), (1, scene.ground, rows * 3 / 10)] {
        let color: Hsla = rgb(color).into();
        for (x, &high) in hills(seed + layer, columns, middle).iter().enumerate() {
            let mut corners = square;
            if x == 0 {
                corners.bottom_left = box_corners.bottom_left;
            }
            if x == columns - 1 {
                corners.bottom_right = box_corners.bottom_right;
            }
            blocks(x as i32, 0, 1, high, color, corners);
        }
    }
    let ground: Hsla = rgb(scene.ground).into();
    let mut x = 2;
    for (column, &high) in hills(seed + 1, columns, rows * 3 / 10).iter().enumerate() {
        let at = column as i32;
        if at < x || at + 2 >= columns as i32 || dice.roll(5) != 0 {
            continue;
        }
        x = at + 4;
        blocks(at, high, 1, 2, rgb(TRUNK).into(), square);
        blocks(at - 1, high + 2, 3, 2, ground, square);
        blocks(at, high + 4, 1, 1, ground, square);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hills_roll_gently_and_stay_the_same() {
        let wide = hills(7, 200, 6);
        assert!(wide.windows(2).all(|two| (two[0] - two[1]).abs() <= 1));
        assert!(wide.iter().all(|high| (4..=9).contains(high)));
        // A wider window only shows more of them.
        assert_eq!(hills(7, 50, 6), wide[..50]);
        assert_ne!(hills(8, 50, 6), wide[..50]);
    }
}
