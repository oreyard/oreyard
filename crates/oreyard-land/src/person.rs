//! The little people who stand on the land: in their own Minecraft skin, or with their real face
//! on clothes of our own.

use image::{Rgba, RgbaImage};

use super::canvas::{BLACK, Color, WHITE, from_bytes, hex, mix, to_bytes};

/// Shirts: calm colours, and none as green as the grass.
const SHIRTS: [Color; 14] = [
    hex(0x7d63c9),
    hex(0xd2566a),
    hex(0x3f8fd0),
    hex(0xc78a2d),
    hex(0x8b5fc7),
    hex(0xe9e6da),
    hex(0xc8643f),
    hex(0x3a7c9e),
    hex(0xb85c8e),
    hex(0x5a6fb5),
    hex(0x9c6246),
    hex(0x9aa3ad),
    hex(0xd9a0a6),
    hex(0xa8434b),
];

/// Legs: dark, so every shirt stands out.
const LEGS: [Color; 7] = [
    hex(0x2b3350),
    hex(0x39405a),
    hex(0x3a3148),
    hex(0x2d2f52),
    hex(0x343b46),
    hex(0x3b3550),
    hex(0x4a3a30),
];

/// The shirt and the legs somebody wears, always the same for the same name.
pub fn clothes(name: &str) -> ([u8; 3], [u8; 3]) {
    let number = name
        .to_lowercase()
        .bytes()
        .fold(0x811c_9dc5_u32, |number, byte| {
            (number ^ u32::from(byte)).wrapping_mul(0x0100_0193)
        });
    let shirt = (number ^ (number >> 15)) as usize % SHIRTS.len();
    let legs = (number >> 9) as usize % LEGS.len();
    (to_bytes(SHIRTS[shirt]), to_bytes(LEGS[legs]))
}

/// How big a person is in dots: a Minecraft player seen from the front.
pub const PERSON: (u32, u32) = (16, 32);

/// One person, 16 dots wide and 32 high, see-through around: their real face on clothes of our
/// own, for somebody whose skin isn't known. `face` is read row by row. `lit_from` is where the
/// fire is: below 0 left, above 0 right, 0 nowhere.
pub fn little_person(
    face: &[[u8; 3]; 64],
    shirt: [u8; 3],
    legs: [u8; 3],
    lit_from: i8,
) -> RgbaImage {
    let mut person = Person(RgbaImage::new(PERSON.0, PERSON.1));
    for (place, color) in (0..).zip(face) {
        person.rect(4 + place % 8, place / 8, 1, 1, from_bytes(*color));
    }
    let (skin, shirt, legs) = (skin(face), from_bytes(shirt), from_bytes(legs));
    let darker = |color, amount| mix(color, BLACK, amount);

    // The shirt, with a shadow under the chin and down its right side.
    person.rect(4, 8, 8, 12, shirt);
    person.rect(4, 8, 8, 1, darker(shirt, 0.22));
    person.rect(11, 9, 1, 11, darker(shirt, 0.12));
    person.rect(4, 9, 1, 11, mix(shirt, WHITE, 0.1));
    // The arms: short sleeves, then the skin; the inner side in the shade.
    for (x, inner) in [(0, 3), (12, 12)] {
        person.rect(x, 8, 4, 4, shirt);
        person.rect(x, 12, 4, 8, skin);
        person.rect(inner, 8, 1, 4, darker(shirt, 0.18));
        person.rect(inner, 12, 1, 8, darker(skin, 0.12));
    }
    // The legs and shoes.
    person.rect(4, 20, 4, 12, legs);
    person.rect(8, 20, 4, 12, darker(legs, 0.18));
    person.rect(7, 20, 2, 1, darker(legs, 0.3));
    person.rect(4, 30, 4, 2, darker(legs, 0.5));
    person.rect(8, 30, 4, 2, darker(legs, 0.58));
    person.lit(lit_from);
    person.0
}

/// Somebody in their own skin: `figure` is their whole figure from the front (see the core's
/// `FIGURE`), with the fire's light on it.
pub fn dressed(figure: &RgbaImage, lit_from: i8) -> RgbaImage {
    let mut person = Person(figure.clone());
    person.lit(lit_from);
    person.0
}

/// The skin's colour: the one that most of the face's lower part looks like.
fn skin(face: &[[u8; 3]; 64]) -> Color {
    let lower = &face[24..];
    let alike = |a: &[u8; 3], b: &[u8; 3]| {
        let difference: u32 = (0..3).map(|i| u32::from(a[i].abs_diff(b[i]))).sum();
        difference < 48
    };
    let most_common = lower
        .iter()
        .max_by_key(|color| lower.iter().filter(|other| alike(color, other)).count());
    from_bytes(*most_common.unwrap_or(&face[0]))
}

/// The picture of one person while it's being painted.
struct Person(RgbaImage);

impl Person {
    fn rect(&mut self, x: u32, y: u32, width: u32, height: u32, color: Color) {
        let [red, green, blue] = to_bytes(color);
        for row in y..y + height {
            for column in x..x + width {
                self.0.put_pixel(column, row, Rgba([red, green, blue, 255]));
            }
        }
    }

    /// The fire's light on the side that faces it: the outermost dot of each row, and a little
    /// on the one next to it.
    fn lit(&mut self, from: i8) {
        if from == 0 {
            return;
        }
        let (width, height) = self.0.dimensions();
        for row in 0..height {
            let columns: Vec<u32> = match from < 0 {
                true => (0..width).collect(),
                false => (0..width).rev().collect(),
            };
            let solid: Vec<u32> = columns
                .into_iter()
                .filter(|&x| self.0.get_pixel(x, row).0[3] > 0)
                .collect();
            for (x, amount) in solid.into_iter().zip([0.38, 0.14]) {
                let Rgba([red, green, blue, alpha]) = *self.0.get_pixel(x, row);
                let warm = to_bytes(mix(from_bytes([red, green, blue]), hex(0xffb45a), amount));
                self.0
                    .put_pixel(x, row, Rgba([warm[0], warm[1], warm[2], alpha]));
            }
        }
    }
}
