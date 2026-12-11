//! The little people who stand on the land: a friend's real face on a small body of our own.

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

/// One person, 8 dots wide and 16 high, see-through around. `face` is read row by row.
/// `lit_from` is where the fire is: below 0 left, above 0 right, 0 nowhere.
pub fn little_person(
    face: &[[u8; 3]; 64],
    shirt: [u8; 3],
    legs: [u8; 3],
    lit_from: i8,
) -> RgbaImage {
    let mut person = Person(RgbaImage::new(8, 16));
    for (place, color) in (0..).zip(face) {
        person.rect(place % 8, place / 8, 1, 1, from_bytes(*color));
    }
    let (skin, shirt, legs) = (skin(face), from_bytes(shirt), from_bytes(legs));
    let darker = |color| mix(color, BLACK, 0.22);

    // The shirt, with a shadow under the chin and down the right side.
    person.rect(2, 8, 4, 4, shirt);
    person.rect(2, 8, 4, 1, darker(shirt));
    person.rect(1, 8, 1, 3, mix(shirt, WHITE, 0.14));
    person.rect(6, 8, 1, 3, darker(shirt));
    person.rect(5, 9, 1, 3, darker(shirt));
    // The hands.
    person.rect(1, 11, 1, 1, skin);
    person.rect(6, 11, 1, 1, mix(skin, BLACK, 0.12));
    // The legs and shoes.
    person.rect(2, 12, 2, 3, legs);
    person.rect(4, 12, 2, 3, darker(legs));
    person.rect(3, 12, 1, 1, darker(legs));
    person.rect(2, 15, 2, 1, mix(legs, BLACK, 0.45));
    person.rect(4, 15, 2, 1, mix(legs, BLACK, 0.55));

    if lit_from != 0 {
        // `out` counts in from the side the fire is on.
        let column = |out| if lit_from < 0 { out } else { 7 - out };
        for (out, top, height, amount) in [(0, 1, 7, 0.4), (1, 8, 3, 0.4), (2, 13, 2, 0.25)] {
            person.warm(column(out), top, height, amount);
        }
    }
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

    /// The fire's light on a few dots below each other.
    fn warm(&mut self, x: u32, y: u32, height: u32, amount: f32) {
        for row in y..y + height {
            let Rgba([red, green, blue, _]) = *self.0.get_pixel(x, row);
            let warm = mix(from_bytes([red, green, blue]), hex(0xffb45a), amount);
            self.rect(x, row, 1, 1, warm);
        }
    }
}
