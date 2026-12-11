//! The things that stand on the land. Each is painted from its foot: `x` is its middle or its
//! left edge, `y` the ground's first row.

use super::canvas::{BLACK, Canvas, Color, WHITE, hex, mix, round};
use super::noise;
use super::palette::Palette;

/// A lit window or lantern.
const LAMP: Color = hex(0xffe08a);
/// The light in the middle of a lantern.
const LAMP_HEART: Color = hex(0xfff7d8);
/// Handles on doors.
const BRASS: Color = hex(0xe0c070);

/// A pine: layers of branches that get wider towards the ground. Its colours go from dark to
/// light.
pub fn pine(canvas: &mut Canvas, x: i32, y: i32, height: i32, colors: &[Color; 4]) {
    canvas.rect(x, y - 2, 1, 2, colors[0]);
    let layers = f64::from(round(f64::from(height) / 6.0).max(2));
    for row in 0..height {
        let down = f64::from(row) / f64::from(height);
        // Goes from 0 to 1 within every layer of branches.
        let branch = (down * layers) % 1.0;
        let wide = (down * 0.62 + 0.06) * f64::from(height) * 0.42 * (0.55 + 0.45 * branch);
        let wide = round(wide).max(0);
        for across in -wide..=wide {
            let color = if across == -wide && wide > 0 {
                colors[3]
            } else if across < 0 && branch > 0.55 {
                colors[2]
            } else if f64::from(across) > f64::from(wide) * 0.35 {
                colors[0]
            } else {
                colors[1]
            };
            canvas.dot(x + across, y - 1 - height + row, color);
        }
    }
}

/// A round tree: a trunk and three balls of leaves.
pub fn tree(canvas: &mut Canvas, x: i32, y: i32, height: i32, colors: &[Color; 4], seed: i32) {
    let part = |share: f64| round(f64::from(height) * share);
    let radius = part(0.36);
    let of_radius = |share: f64| round(f64::from(radius) * share);
    let bark = mix(colors[1], hex(0x6b4a33), 0.5);
    canvas.rect(x - 1, y - part(0.5), 2, part(0.5), colors[0]);
    canvas.rect(x - 1, y - part(0.45), 1, part(0.45), bark);

    let left = x - of_radius(0.7);
    let right = x + of_radius(0.75);
    leaves(canvas, left, y - part(0.56), of_radius(0.72), colors, seed);
    leaves(
        canvas,
        right,
        y - part(0.52),
        of_radius(0.68),
        colors,
        seed + 1,
    );
    leaves(canvas, x, y - height + radius, radius, colors, seed + 2);
}

/// A ball of leaves with a ragged edge, lit from the upper left.
fn leaves(canvas: &mut Canvas, x: i32, y: i32, radius: i32, colors: &[Color; 4], seed: i32) {
    for down in -radius..=radius {
        for across in -radius..=radius {
            let (i, j) = (f64::from(across), f64::from(down));
            let ragged = (noise::at_dot(x + across, y + down, seed) - 0.5) * 1.1;
            if i.hypot(j * 1.12) + ragged > f64::from(radius) {
                continue;
            }
            let speckle = (noise::at_dot(x + across, y + down, seed + 3) - 0.5) * 0.55;
            let light = (-i * 0.55 - j * 0.85) / f64::from(radius) + speckle;
            let color = if light > 0.62 {
                colors[3]
            } else if light > 0.12 {
                colors[2]
            } else if light > -0.5 {
                colors[1]
            } else {
                colors[0]
            };
            canvas.dot(x + across, y + down, color);
        }
    }
}

/// The cabin, 48 dots wide. `x` is its left edge.
pub fn cabin(canvas: &mut Canvas, x: i32, y: i32, palette: &Palette, lit: bool) {
    const WIDTH: i32 = 40;
    const HEIGHT: i32 = 17;
    let (wall, roof, brick) = (&palette.wall, &palette.roof, &palette.brick);

    // Logs, four dots each.
    for row in 0..HEIGHT {
        for across in 0..WIDTH {
            let color = match row % 4 {
                3 => wall[2],
                0 => mix(wall[0], WHITE, 0.06),
                _ if noise::at_dot(across >> 2, row >> 2, 4) > 0.8 => wall[1],
                _ => wall[0],
            };
            canvas.dot(x + 3 + across, y - HEIGHT + row, color);
        }
    }
    canvas.rect(x + 3, y - HEIGHT, 1, HEIGHT, wall[2]);
    canvas.rect(x + 2 + WIDTH, y - HEIGHT, 1, HEIGHT, wall[2]);

    // The roof goes up in steps.
    for row in 0..14 {
        let inset = round(f64::from(row) * 1.45);
        let (from, to) = (x + inset, x + WIDTH + 6 - inset);
        for column in from..to {
            let color = if row == 13 || column <= from + 1 {
                mix(roof[0], WHITE, 0.18)
            } else if row % 3 == 0 {
                roof[1]
            } else {
                roof[0]
            };
            canvas.dot(column, y - HEIGHT - 1 - row, color);
        }
    }
    canvas.rect(x - 1, y - HEIGHT, WIDTH + 8, 1, roof[1]);

    // The chimney.
    canvas.rect(x + 32, y - HEIGHT - 15, 5, 10, brick[1]);
    canvas.rect(x + 32, y - HEIGHT - 15, 1, 10, brick[0]);
    canvas.rect(x + 31, y - HEIGHT - 16, 7, 2, brick[0]);

    // The door.
    canvas.rect(x + 29, y - 12, 8, 12, wall[2]);
    canvas.rect(x + 30, y - 11, 6, 11, mix(wall[1], hex(0x7a4a2a), 0.35));
    canvas.dot(x + 34, y - 6, BRASS);

    // Two windows.
    let glass = if lit {
        hex(0xffd978)
    } else {
        mix(palette.sky[0], hex(0x99ffcc), 0.12)
    };
    for window in [x + 8, x + 18] {
        canvas.rect(window - 1, y - 13, 9, 8, wall[2]);
        canvas.rect(window, y - 12, 7, 6, glass);
        if lit {
            canvas.rect(window, y - 12, 7, 2, hex(0xfff0b0));
        }
        canvas.rect(window + 3, y - 12, 1, 6, wall[2]);
        canvas.rect(window, y - 10, 7, 1, wall[2]);
    }
}

/// The castle, 69 dots wide: one tower, or all of it with one tower still being built. `x` is
/// its left edge.
pub fn castle(
    canvas: &mut Canvas,
    x: i32,
    y: i32,
    palette: &Palette,
    flag: Color,
    lit: bool,
    whole: bool,
) {
    let brick = &palette.brick;
    if whole {
        masonry(canvas, (x + 10, y), (46, 20), 3, brick);
        battlements(canvas, x + 10, y - 20, 46, brick);
        masonry(canvas, (x, y), (14, 32), 3, brick);
        battlements(canvas, x - 1, y - 32, 16, brick);
    }
    masonry(canvas, (x + 26, y), (16, 44), 3, brick);
    battlements(canvas, x + 25, y - 44, 18, brick);
    if whole {
        // The unfinished tower, its scaffold, and the next bricks lying ready.
        masonry(canvas, (x + 52, y), (14, 26), 3, brick);
        let wood = mix(hex(0x6b4c34), brick[1], 0.3);
        canvas.rect(x + 50, y - 40, 1, 40, wood);
        canvas.rect(x + 67, y - 40, 1, 40, wood);
        canvas.rect(x + 49, y - 30, 20, 1, wood);
        canvas.rect(x + 49, y - 37, 20, 1, wood);
        for step in 0..7 {
            canvas.dot(x + 51 + step * 2, y - 30 - step, wood);
        }
        canvas.rect(x + 52, y - 29, 5, 3, brick[0]);
        canvas.rect(x + 58, y - 28, 4, 2, brick[1]);
    }

    // The door.
    canvas.rect(x + 30, y - 11, 8, 11, brick[2]);
    canvas.rect(x + 31, y - 10, 6, 10, mix(brick[2], BLACK, 0.55));

    // The windows: the first two are in the middle tower.
    let glass = if lit {
        hex(0xffd778)
    } else {
        mix(brick[2], BLACK, 0.5)
    };
    let windows = [
        (33, 36),
        (33, 26),
        (6, 24),
        (6, 13),
        (18, 13),
        (47, 13),
        (58, 18),
    ];
    for (across, up) in &windows[..if whole { 7 } else { 2 }] {
        canvas.rect(x + across, y - up, 2, 4, glass);
    }

    // The flag, waving.
    canvas.rect(x + 33, y - 62, 1, 17, mix(brick[0], WHITE, 0.25));
    for across in 0..13 {
        let wave = round((f64::from(across) * 0.75).sin() * 0.9);
        let shade = if across % 6 < 3 { 0.0 } else { 0.16 };
        let color = mix(flag, BLACK, shade);
        canvas.rect(x + 34 + across, y - 61 + wave, 1, 7, color);
    }
}

/// A wall of stones that are twice as wide as they're high.
fn masonry(
    canvas: &mut Canvas,
    (x, y): (i32, i32),
    (width, height): (i32, i32),
    stone: i32,
    colors: &[Color; 3],
) {
    for row in 0..height {
        for across in 0..width {
            // Every second row of stones is moved half a stone.
            let moved = if (row / stone) % 2 == 1 { 0 } else { stone };
            let joint = row % stone == stone - 1 || (across + moved) % (stone * 2) == stone * 2 - 1;
            let color = match across {
                0 | 1 => colors[0],
                _ if across > width - 3 => colors[2],
                _ => colors[1],
            };
            let color = if joint {
                mix(color, colors[2], 0.45)
            } else {
                color
            };
            canvas.dot(x + across, y - height + row, color);
        }
    }
}

/// The teeth on top of a castle's wall.
fn battlements(canvas: &mut Canvas, x: i32, y: i32, width: i32, colors: &[Color; 3]) {
    for across in (0..width).filter(|across| across % 5 < 3) {
        let color = if across % 5 == 0 {
            colors[0]
        } else {
            colors[1]
        };
        canvas.dot(x + across, y - 1, color);
        canvas.dot(x + across, y - 2, colors[0]);
    }
}

/// The camp fire, or only its wood when it's out. `x` is its middle.
pub fn fire(canvas: &mut Canvas, x: i32, y: i32, lit: bool) {
    let (light, dark) = if lit {
        (hex(0x6a4227), hex(0x45291a))
    } else {
        (hex(0x2c2622), hex(0x1f1b19))
    };
    canvas.rect(x - 8, y - 2, 17, 2, dark);
    canvas.rect(x - 6, y - 3, 13, 1, light);
    canvas.rect(x - 9, y - 1, 3, 1, hex(0x555c58));
    canvas.rect(x + 7, y - 1, 3, 1, hex(0x555c58));
    if lit {
        const FLAMES: [&str; 9] = [
            "....y....",
            "...yy....",
            "...yY....",
            "..yYYy...",
            "..yYWY.o.",
            ".oYWWYyo.",
            ".oYWWWYo.",
            "ooYWWWYoo",
            ".oyYYYyo.",
        ];
        flames(canvas, x - 4, y - 11, &FLAMES);
    }
}

/// The camp fire of the strip.
pub fn small_fire(canvas: &mut Canvas, x: i32, y: i32, lit: bool) {
    let wood = if lit { hex(0x45291a) } else { hex(0x2c2622) };
    canvas.rect(x - 4, y - 1, 9, 1, wood);
    if lit {
        const FLAMES: [&str; 5] = ["..y..", "..yY.", ".yWY.", ".YWY.", "oYWYo"];
        flames(canvas, x - 2, y - 6, &FLAMES);
    }
}

/// Paints flames from a drawing made of letters, from `o`range to `W`hite.
fn flames(canvas: &mut Canvas, x: i32, y: i32, drawing: &[&str]) {
    for (row, line) in (y..).zip(drawing) {
        for (column, letter) in (x..).zip(line.chars()) {
            let color = match letter {
                'o' => hex(0xf0752b),
                'y' => hex(0xffb13c),
                'Y' => hex(0xffd65c),
                'W' => hex(0xfff6cf),
                _ => continue,
            };
            canvas.dot(column, row, color);
        }
    }
}

/// Smoke drifting up to the right, `puffs` puffs of it.
pub fn smoke(
    canvas: &mut Canvas,
    (x, y): (i32, i32),
    puffs: i32,
    color: Color,
    amount: f32,
    seed: i32,
) {
    for puff in 0..puffs {
        let age = f64::from(puff) / f64::from(puffs);
        let puff = f64::from(puff);
        let middle_y = f64::from(y) - puff * 1.5;
        let middle_x = f64::from(x) + (puff * 0.35).sin() * 2.0 + age * age * 10.0;
        let radius = 1.0 + age * 2.2;
        let mut down = -radius;
        while down <= radius {
            let mut across = -radius;
            while across <= radius {
                let (dot_x, dot_y) = (middle_x + across, middle_y + down);
                let ragged = noise::at_point(dot_x, dot_y, seed) > 0.35 + age * 0.4;
                if down.hypot(across) <= radius && ragged {
                    let left = 1.0 - age as f32;
                    canvas.tint(dot_x as i32, dot_y as i32, color, amount * left);
                }
                across += 1.0;
            }
            down += 1.0;
        }
    }
}

/// A fence of `posts` posts, 9 dots apart. `x` is its left edge.
pub fn fence(canvas: &mut Canvas, x: i32, y: i32, posts: i32, wood: &[Color; 3]) {
    for post in 0..posts {
        let x = x + post * 9;
        canvas.rect(x, y - 11, 3, 11, wood[1]);
        canvas.rect(x, y - 11, 1, 11, wood[0]);
        canvas.dot(x + 1, y - 12, wood[0]);
        if post < posts - 1 {
            canvas.rect(x + 3, y - 9, 6, 2, wood[1]);
            canvas.rect(x + 3, y - 5, 6, 2, wood[2]);
        }
    }
}

/// A lantern hanging from a pole.
pub fn lantern(canvas: &mut Canvas, x: i32, y: i32, wood: &[Color; 3], lit: bool) {
    let glass = if lit { LAMP } else { hex(0x29302e) };
    canvas.rect(x, y - 18, 1, 18, wood[2]);
    canvas.rect(x, y - 18, 4, 1, wood[2]);
    canvas.rect(x + 2, y - 17, 4, 5, glass);
    canvas.rect(x + 2, y - 17, 4, 1, wood[1]);
    canvas.rect(x + 2, y - 12, 4, 1, wood[1]);
    if lit {
        canvas.rect(x + 3, y - 16, 2, 3, LAMP_HEART);
    }
}

/// How wide the closed gate is, from post to post.
pub const GATE_WIDTH: i32 = 54;

/// The closed gate with a fence on both sides. `x` is the left post's left edge.
pub fn gate(canvas: &mut Canvas, x: i32, y: i32, palette: &Palette, lit: bool) {
    let wall = &palette.wall;
    // The door: planks, iron bands, two handles and a beam on top.
    for across in 0..30 {
        let plank = match across % 6 {
            5 => wall[2],
            0 => mix(wall[0], WHITE, 0.06),
            _ => wall[0],
        };
        canvas.rect(x + 12 + across, y - 38, 1, 38, plank);
    }
    for up in [33, 18, 5] {
        canvas.rect(x + 12, y - up, 30, 3, wall[2]);
    }
    canvas.rect(x + 26, y - 38, 2, 38, wall[2]);
    canvas.rect(x + 23, y - 21, 2, 4, BRASS);
    canvas.rect(x + 29, y - 21, 2, 4, BRASS);
    canvas.rect(x + 12, y - 42, 30, 4, wall[1]);
    canvas.rect(x + 12, y - 42, 30, 1, mix(wall[0], WHITE, 0.1));

    let brick = &palette.brick;
    let edge = mix(brick[0], WHITE, 0.12);
    for post in [x, x + 42] {
        for (left, foot, width, height) in [(0, 0, 12, 50), (-2, 50, 16, 5), (1, 55, 10, 4)] {
            let corner = (post + left, y - foot);
            masonry(canvas, corner, (width, height), 4, brick);
            canvas.rect(corner.0, corner.1 - height, width, 1, edge);
        }
    }
    for lamp in [x + 4, x + 46] {
        let glass = if lit { LAMP } else { hex(0x29302e) };
        canvas.rect(lamp, y - 40, 5, 7, glass);
        canvas.rect(lamp, y - 40, 5, 1, wall[2]);
        canvas.rect(lamp, y - 33, 5, 1, wall[2]);
        if lit {
            canvas.rect(lamp + 1, y - 38, 3, 3, LAMP_HEART);
            canvas.glow(lamp + 2, y - 36, 24, hex(0xffd27a), 0.38, 1.0);
        }
    }
    fence(canvas, x - 27, y, 4, wall);
    fence(canvas, x + 55, y, 6, wall);
}
