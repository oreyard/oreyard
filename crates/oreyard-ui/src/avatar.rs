//! A player's picture: a little face of eight by eight blocks, like a head in Minecraft.
//!
//! Oreyard draws it itself, out of the player's name: the same name always gets the same
//! face, without asking anybody. Whoever has a real one can be given it with [`set_face`].

use std::collections::HashMap;
use std::sync::Arc;

use gpui::{App, Global, Hsla, RenderImage, Window, img, prelude::*, px, rgb};
use image::{Frame, Rgba, RgbaImage};

use crate::Theme;

/// Colours for people's names. A name always gets the same one, so friends are easy to tell
/// apart at a glance.
const COLORS: [u32; 6] = [0xf0752b, 0x5cc46b, 0x4ba3e3, 0xb07ce8, 0xe5534b, 0xffc24b];

/// A face is this many blocks wide and tall…
const BLOCKS: u32 = 8;
/// …and each block this many pixels, so that it stays sharp when it's shown big.
const BLOCK: u32 = 16;

const SKIN: [u32; 6] = [0xf2cda8, 0xe8b48c, 0xd9a06e, 0xc68a5e, 0xa66b45, 0x7d4e32];
const HAIR: [u32; 7] = [
    0x2b2018, 0x8a4b20, 0xd9a441, 0xa8322b, 0x5b2e7e, 0x1b1e26, 0xb8bcc6,
];
const EYES: [u32; 5] = [0x2e5fa8, 0x3b7a3f, 0x5a3a22, 0x7b3fa8, 0x2c8c87];
const EYE_WHITE: u32 = 0xf4f4f4;
const MOUTH: u32 = 0x8c4a3a;

/// The kinds of faces. H: hair, S: skin, W and E: an eye's white and its colour, N: nose,
/// M: mouth, X: something in the colour of their name (a cap, glasses, headphones).
const FACES: [[&str; BLOCKS as usize]; 7] = [
    // Long hair.
    [
        "HHHHHHHH", "HHHHHHHH", "HHSSSHHH", "HSSSSSSH", "HWESSEWH", "HSSNNSSH", "HSSMMSSH",
        "HHSSSSHH",
    ],
    // Short hair and a beard.
    [
        "HHHHHHHH", "HHHHHHHH", "HSSSSSSH", "SSSSSSSS", "SWESSEWS", "SSSNNSSS", "SHMMMMHS",
        "SHHHHHHS",
    ],
    // A cap.
    [
        "XXXXXXXX", "XXXXXXXX", "XXXXXXXX", "HSSSSSSH", "SWESSEWS", "SSSNNSSS", "SSMMMMSS",
        "SSSSSSSS",
    ],
    // Glasses.
    [
        "HHHHHHHH", "HHHHHHHH", "HHHSSHHH", "XXXXXXXX", "XWEXXEWX", "SXXNNXXS", "SSMMMMSS",
        "SSSSSSSS",
    ],
    // Long hair and earrings.
    [
        "HHHHHHHH", "HHHHHHHH", "HHHSSSHH", "HSSSSSSH", "HWESSEWH", "HXSNNSXH", "HSSMMSSH",
        "HHSSSSHH",
    ],
    // Headphones.
    [
        "XXHHHHXX", "XHHHHHHX", "XHSSSSHX", "XSSSSSSX", "XWESSEWX", "HSSNNSSH", "HSSMMSSH",
        "HHSSSSHH",
    ],
    // Short hair.
    [
        "HHHHHHHH", "HHHHHHHH", "HSSHSSSH", "SSSSSSSS", "SWESSEWS", "SSSNNSSS", "SSMMMMSS",
        "SSSSSSSS",
    ],
];

/// FNV-1a: a simple hash that mixes every letter in. (Plainer sums would give names with the
/// same letters in another order, and many others, the same colour.)
fn hash(name: &str) -> u32 {
    name.to_lowercase()
        .bytes()
        .fold(0x811c_9dc5_u32, |hash, b| {
            (hash ^ u32::from(b)).wrapping_mul(0x0100_0193)
        })
}

fn own_color(name: &str) -> u32 {
    COLORS[hash(name) as usize % COLORS.len()]
}

/// The colour a name always gets.
pub fn color_of(name: &str) -> Hsla {
    rgb(own_color(name)).into()
}

/// The colours of a name's face, block by block, row by row from the top.
fn face_of(name: &str) -> Vec<u32> {
    // One number per choice: another letter in front changes the whole hash.
    let pick = |what: char, from: usize| {
        let hash = hash(&format!("{what}{name}"));
        // The highest bits are the best mixed.
        (hash ^ (hash >> 15)) as usize % from
    };
    let skin = SKIN[pick('s', SKIN.len())];
    let hair = HAIR[pick('h', HAIR.len())];
    let eyes = EYES[pick('e', EYES.len())];
    FACES[pick('f', FACES.len())]
        .iter()
        .flat_map(|row| row.chars())
        .map(|block| match block {
            'H' => hair,
            'W' => EYE_WHITE,
            'E' => eyes,
            'N' => darker(skin),
            'M' => MOUTH,
            'X' => own_color(name),
            _ => skin,
        })
        .collect()
}

/// A colour with an eighth of its light taken away.
fn darker(color: u32) -> u32 {
    let [_, red, green, blue] = color.to_be_bytes();
    let [red, green, blue] = [red, green, blue].map(|part| part - part / 8);
    u32::from_be_bytes([0, red, green, blue])
}

fn draw(name: &str) -> RenderImage {
    let face = face_of(name);
    let size = BLOCKS * BLOCK;
    let picture = RgbaImage::from_fn(size, size, |x, y| {
        let block = (y / BLOCK) * BLOCKS + x / BLOCK;
        let [_, red, green, blue] = face[block as usize].to_be_bytes();
        // GPUI wants blue first.
        Rgba([blue, green, red, 255])
    });
    RenderImage::new([Frame::new(picture)])
}

/// Gives a player their real face: the bytes of a square PNG. From then on it's shown in place
/// of the drawn one. Gives back whether it could be read.
pub fn set_face(name: &str, png: &[u8], cx: &mut App) -> bool {
    let Ok(picture) = image::load_from_memory_with_format(png, image::ImageFormat::Png) else {
        return false;
    };
    let mut picture = picture.to_rgba8();
    for pixel in picture.pixels_mut() {
        // GPUI wants blue first.
        pixel.0.swap(0, 2);
    }
    let face = Arc::new(RenderImage::new([Frame::new(picture)]));
    let faces = &mut cx.default_global::<Faces>().0;
    faces.insert(name.to_lowercase(), face);
    true
}

/// Gives a player's whole figure from the front (a PNG of 16 by 32), to stand on the land in
/// their own skin. Gives back whether it's one.
pub fn set_figure(name: &str, png: &[u8], cx: &mut App) -> bool {
    let Ok(picture) = image::load_from_memory_with_format(png, image::ImageFormat::Png) else {
        return false;
    };
    let picture = picture.to_rgba8();
    if picture.dimensions() != (16, 32) {
        return false;
    }
    let figures = cx.default_global::<Figures>();
    figures.1 += 1;
    let number = figures.1;
    figures
        .0
        .insert(name.to_lowercase(), (number, Arc::new(picture)));
    true
}

/// A player's whole figure, if their skin is known; and a number that's another one when it
/// changes.
pub fn figure(name: &str, cx: &mut App) -> Option<(usize, Arc<RgbaImage>)> {
    cx.default_global::<Figures>()
        .0
        .get(&name.to_lowercase())
        .cloned()
}

/// Everyone's figure whose skin is known, by name, and how many were ever given.
#[derive(Default)]
struct Figures(HashMap<String, (usize, Arc<RgbaImage>)>, usize);

impl Global for Figures {}

/// A player's face as colours, block by block, row by row from the top; and a number that's
/// another one when their face is.
pub fn face_blocks(name: &str, cx: &mut App) -> (usize, [[u8; 3]; 64]) {
    let face = face(name, cx);
    let size = face.size(0).width.0 as usize;
    let bytes = face.as_bytes(0).unwrap_or_default();
    let blocks = std::array::from_fn(|block| {
        // The middle of the block, whatever size the picture is.
        let middle = |at: usize| (at * 2 + 1) * size / 16;
        let start = (middle(block / 8) * size + middle(block % 8)) * 4;
        match bytes.get(start..start + 3) {
            Some(&[blue, green, red]) => [red, green, blue],
            _ => [0; 3],
        }
    });
    (face.id.0, blocks)
}

/// A player's face: the one they were given, or else the drawn one.
fn face(name: &str, cx: &mut App) -> Arc<RenderImage> {
    let faces = &mut cx.default_global::<Faces>().0;
    faces
        .entry(name.to_lowercase())
        .or_insert_with_key(|name| Arc::new(draw(name)))
        .clone()
}

/// Everyone's face, by name: each is drawn once, and then may get replaced by the real one.
#[derive(Default)]
struct Faces(HashMap<String, Arc<RenderImage>>);

impl Global for Faces {}

/// A player's face on a rounded square, `size` pixels wide.
#[derive(IntoElement)]
pub struct Avatar {
    name: String,
    size: f32,
}

impl Avatar {
    pub fn new(name: impl Into<String>, size: f32) -> Avatar {
        Avatar {
            name: name.into(),
            size,
        }
    }
}

impl RenderOnce for Avatar {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let size = self.size;
        img(face(&self.name, cx))
            .size(px(size))
            .flex_none()
            // Rounded like a Minecraft block, not a circle: 8 pixels at the usual 36.
            .rounded(px((size * 0.22).round()))
            .bg(Theme::of(cx).secondary)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_always_gets_the_same_colour_and_face() {
        assert_eq!(color_of("Riya"), color_of("riya"));
        assert_eq!(face_of("Riya"), face_of("riya"));
    }

    #[test]
    fn different_names_get_different_colours() {
        let colours = ["Aman", "Riya", "Kabir"].map(color_of);
        assert_ne!(colours[0], colours[1]);
        assert_ne!(colours[1], colours[2]);
    }

    #[test]
    fn faces_differ() {
        let names = [
            "Aman", "Riya", "Kabir", "Dev", "Zara", "Meera", "Tara", "Noor",
        ];
        let faces: std::collections::BTreeSet<_> = names.map(face_of).into();
        assert_eq!(faces.len(), names.len());
    }

    #[test]
    fn every_kind_of_face_is_whole() {
        for face in FACES {
            assert!(face.iter().all(|row| row.len() == BLOCKS as usize));
        }
    }
}
