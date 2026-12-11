//! The colours of the land: one set for every place, by day and asleep.

use super::canvas::{BLACK, Color, WHITE, hex, mix};
use super::{Paint, Place};

/// Every colour of one land. Where there are several, they go from light to dark, except where
/// said otherwise.
#[derive(Clone, Copy)]
pub struct Palette {
    /// From the top of the sky down to the horizon, at the heights in [`SKY_HEIGHTS`].
    pub sky: [Color; 6],
    pub sun: Color,
    /// The light around the sun or the moon.
    pub glow: Color,
    /// Dark to light.
    pub cloud: [Color; 3],
    /// The mountains far away: their shadow side, their light side.
    pub far: [Color; 2],
    /// The mountains in front of them: their shadow side, their light side.
    pub near: [Color; 2],
    /// The mist at the mountains' feet.
    pub haze: Color,
    pub forest: [Color; 2],
    pub hill: [Color; 2],
    pub grass: [Color; 4],
    pub dirt: [Color; 3],
    /// Trees, dark to light.
    pub leaf: [Color; 4],
    /// Everything made of wood.
    pub wall: [Color; 3],
    pub roof: [Color; 2],
    pub brick: [Color; 3],
    /// How many stars: 0 is none, 1 is a full sky.
    pub stars: f32,
    /// Whether windows, lanterns and fires light up their surroundings.
    pub lights: bool,
    /// A moon instead of a sun.
    pub moon: bool,
}

/// Where the sky's colours are: 0 is the top of the sky, 1 the horizon.
const SKY_HEIGHTS: [f32; 6] = [0.0, 0.3, 0.55, 0.75, 0.9, 1.0];

impl Palette {
    /// The colours an order asks for.
    pub fn of(paint: &Paint) -> Palette {
        if paint.asleep {
            Palette::asleep(paint.place)
        } else {
            Palette::awake(paint.place)
        }
    }

    /// A place's land while the world is on.
    pub fn awake(place: Place) -> Palette {
        match place {
            Place::Emerald => EMERALD,
            Place::Diamond => DIAMOND,
            Place::Amethyst => AMETHYST,
            Place::Copper => COPPER,
            Place::Quartz => QUARTZ,
        }
    }

    /// A place's land while the world is off: the same night everywhere, in the place's own tone.
    /// Quartz is the light app with dark words on its sky, so its night is a pale blue hour.
    pub fn asleep(place: Place) -> Palette {
        match place {
            Place::Emerald => NIGHT,
            Place::Diamond => NIGHT.in_tone([0.62, 0.95, 1.6]),
            Place::Amethyst => NIGHT.in_tone([1.12, 0.78, 1.65]),
            Place::Copper => NIGHT.in_tone([1.55, 0.78, 1.1]),
            Place::Quartz => BLUE_HOUR,
        }
    }

    /// A place's land late in the evening, for the gate. Quartz stays bright.
    pub fn evening(place: Place) -> Palette {
        if place == Place::Quartz {
            return QUARTZ;
        }
        let night = Palette::asleep(place);
        let day = Palette::awake(place);
        let mut evening = night.zip(&day, |dark, light| mix(dark, light, 0.42));
        evening.grass = std::array::from_fn(|i| mix(night.grass[i], day.grass[i], 0.6));
        evening.glow = night.glow;
        evening.stars = 0.9;
        evening.lights = true;
        evening
    }

    /// A place's land early in the morning, for the first start: pale, quiet, not a light on.
    pub fn dawn(place: Place) -> Palette {
        let day = Palette::awake(place);
        let mut dawn = day.zip(&day, |color, _| mix(color, day.haze, 0.1));
        // The text on it stands at the top, so the top hardly changes.
        for (color, amount) in dawn.sky.iter_mut().zip([0.0, 0.06, 0.12, 0.2, 0.3, 0.3]) {
            *color = mix(*color, day.sun, amount);
        }
        dawn.sky[0] = day.sky[0];
        dawn.grass = day.grass;
        dawn.stars = 0.0;
        dawn.lights = false;
        dawn
    }

    /// The low sky of the strip: only the dark upper part of the place's sky, so the bar's
    /// buttons stay readable on it.
    pub fn with_strip_sky(mut self) -> Palette {
        let [top, upper, middle, lower, ..] = self.sky;
        let last = if self.lights { lower } else { middle };
        self.sky = [
            top,
            mix(top, upper, 0.67),
            mix(upper, middle, 0.33),
            middle,
            mix(middle, last, 0.6),
            last,
        ];
        self
    }

    /// The sky's colour at one height: 0 is the top, 1 the horizon.
    pub fn sky_at(&self, height: f32) -> Color {
        let height = height.clamp(0.0, 1.0);
        for i in 1..SKY_HEIGHTS.len() {
            let (above, below) = (SKY_HEIGHTS[i - 1], SKY_HEIGHTS[i]);
            if height <= below {
                let part = (height - above) / (below - above);
                return mix(self.sky[i - 1], self.sky[i], part);
            }
        }
        self.sky[5]
    }

    /// The same colours, just as dark, seen through tinted glass.
    fn in_tone(&self, tone: Color) -> Palette {
        let mut toned = self.zip(self, |color, _| {
            let brightness = color[0] * 0.3 + color[1] * 0.59 + color[2] * 0.11;
            let tinted = tone.map(|part| (part * brightness).min(255.0));
            mix(color, tinted, 0.7)
        });
        // The moon is the same everywhere, only a little warmer or colder.
        toned.sun = mix(self.sun, toned.sun, 0.25);
        toned
    }

    /// Makes each colour out of two: this palette's and the other's.
    fn zip(&self, other: &Palette, blend: impl Fn(Color, Color) -> Color) -> Palette {
        fn each<const N: usize>(
            ours: [Color; N],
            theirs: [Color; N],
            blend: impl Fn(Color, Color) -> Color,
        ) -> [Color; N] {
            std::array::from_fn(|i| blend(ours[i], theirs[i]))
        }
        Palette {
            sky: each(self.sky, other.sky, &blend),
            sun: blend(self.sun, other.sun),
            glow: blend(self.glow, other.glow),
            cloud: each(self.cloud, other.cloud, &blend),
            far: each(self.far, other.far, &blend),
            near: each(self.near, other.near, &blend),
            haze: blend(self.haze, other.haze),
            forest: each(self.forest, other.forest, &blend),
            hill: each(self.hill, other.hill, &blend),
            grass: each(self.grass, other.grass, &blend),
            dirt: each(self.dirt, other.dirt, &blend),
            leaf: each(self.leaf, other.leaf, &blend),
            wall: each(self.wall, other.wall, &blend),
            roof: each(self.roof, other.roof, &blend),
            brick: each(self.brick, other.brick, &blend),
            ..*self
        }
    }
}

/// What the rock's and the ore's colours lean to at night.
pub fn night_shade(place: Place) -> Color {
    match place {
        Place::Quartz => mix(BLUE_HOUR.forest[0], WHITE, 0.1),
        _ => BLACK,
    }
}

const EMERALD: Palette = Palette {
    sky: [
        hex(0x0b1a22),
        hex(0x11323a),
        hex(0x1d5c58),
        hex(0x4c9070),
        hex(0xa9c57c),
        hex(0xf8e09a),
    ],
    sun: hex(0xfff3c4),
    glow: hex(0xffd98a),
    cloud: [hex(0x2b6a66), hex(0x8fbf86), hex(0xf4dd9b)],
    far: [hex(0x6aa585), hex(0x86b98c)],
    near: [hex(0x357467), hex(0x4d8a70)],
    haze: hex(0xb4cc86),
    forest: [hex(0x1c524e), hex(0x256259)],
    hill: [hex(0x153f3e), hex(0x1d4f48)],
    grass: [hex(0xa5d75c), hex(0x5da844), hex(0x37803c), hex(0x235a36)],
    dirt: [hex(0x5a4433), hex(0x47352a), hex(0x352821)],
    leaf: [hex(0x12312f), hex(0x1c4a3d), hex(0x2f6e45), hex(0x68a84c)],
    wall: [hex(0x5c4638), hex(0x4a372d), hex(0x372822)],
    roof: [hex(0x7b3e34), hex(0x5d2d2b)],
    brick: [hex(0x4a6a66), hex(0x3a5653), hex(0x2b4443)],
    stars: 0.25,
    lights: true,
    moon: false,
};
const DIAMOND: Palette = Palette {
    sky: [
        hex(0x0b1430),
        hex(0x15275a),
        hex(0x2c5a96),
        hex(0x5a9fc7),
        hex(0xa5d9df),
        hex(0xf2f3de),
    ],
    sun: hex(0xffffff),
    glow: hex(0xd6f5ff),
    cloud: [hex(0x3a6ba6), hex(0x8fc5de), hex(0xeaf6f2)],
    far: [hex(0x7ab2cd), hex(0xb9dde3)],
    near: [hex(0x3f78a3), hex(0x6aa5c2)],
    haze: hex(0xb9e0e4),
    forest: [hex(0x234a78), hex(0x2d5c8a)],
    hill: [hex(0x1a3661), hex(0x234774)],
    grass: [hex(0xe6f5f7), hex(0xa9d3df), hex(0x5f9fb6), hex(0x35688a)],
    dirt: [hex(0x42506a), hex(0x344057), hex(0x283146)],
    leaf: [hex(0x14294a), hex(0x1d4264), hex(0x34708c), hex(0xd5eef2)],
    wall: [hex(0x54505c), hex(0x433f4b), hex(0x332f3a)],
    roof: [hex(0xdff0f5), hex(0xa3c4d4)],
    brick: [hex(0x4d7194), hex(0x3c5c7e), hex(0x2c4767)],
    stars: 0.50,
    lights: true,
    moon: false,
};
const AMETHYST: Palette = Palette {
    sky: [
        hex(0x150f2e),
        hex(0x2c1d58),
        hex(0x5c3486),
        hex(0x9c559f),
        hex(0xdd8aa6),
        hex(0xffd2b0),
    ],
    sun: hex(0xfff0dc),
    glow: hex(0xffc3bd),
    cloud: [hex(0x5b3a86), hex(0xb570ac), hex(0xffc6b4)],
    far: [hex(0xa06aa8), hex(0xc98bb0)],
    near: [hex(0x6a4590), hex(0x8a5a9f)],
    haze: hex(0xe2a0b0),
    forest: [hex(0x40306d), hex(0x503a7d)],
    hill: [hex(0x2f2758), hex(0x3b3069)],
    grass: [hex(0xb8c98a), hex(0x6c9a6a), hex(0x437065), hex(0x2d4d58)],
    dirt: [hex(0x54405a), hex(0x433249), hex(0x33263a)],
    leaf: [hex(0x221c44), hex(0x352d60), hex(0x544a80), hex(0x9a7fb4)],
    wall: [hex(0x5c4650), hex(0x4a3742), hex(0x372834)],
    roof: [hex(0x7b3e5c), hex(0x5d2d48)],
    brick: [hex(0x655a8c), hex(0x504674), hex(0x3d345d)],
    stars: 0.60,
    lights: true,
    moon: false,
};
const COPPER: Palette = Palette {
    sky: [
        hex(0x1f1426),
        hex(0x47203a),
        hex(0x8a3844),
        hex(0xcf5f45),
        hex(0xf49a55),
        hex(0xffd98a),
    ],
    sun: hex(0xfff4c2),
    glow: hex(0xffc46b),
    cloud: [hex(0x7d3848), hex(0xdd7152), hex(0xffc877)],
    far: [hex(0xc9735a), hex(0xe0925f)],
    near: [hex(0x8a4652), hex(0xa85a52)],
    haze: hex(0xf0a565),
    forest: [hex(0x5a2f46), hex(0x6e3a4a)],
    hill: [hex(0x40243c), hex(0x502d42)],
    grass: [hex(0xd9c65a), hex(0x8f9a45), hex(0x5b7040), hex(0x3c4d38)],
    dirt: [hex(0x5f4236), hex(0x4b332b), hex(0x392721)],
    leaf: [hex(0x2a1c30), hex(0x43293a), hex(0x6d4040), hex(0xc48247)],
    wall: [hex(0x5c4638), hex(0x4a372d), hex(0x372822)],
    roof: [hex(0x8a4433), hex(0x6a3029)],
    brick: [hex(0x7d5358), hex(0x63424a), hex(0x4b323d)],
    stars: 0.35,
    lights: true,
    moon: false,
};
const QUARTZ: Palette = Palette {
    sky: [
        hex(0x8fc9f0),
        hex(0xaad9f4),
        hex(0xc6e8f7),
        hex(0xdcf2f7),
        hex(0xedf8f2),
        hex(0xfbfaea),
    ],
    sun: hex(0xfffdf0),
    glow: hex(0xfff6cf),
    cloud: [hex(0xcfe6f2), hex(0xeef8fc), hex(0xffffff)],
    far: [hex(0xa3cde0), hex(0xcbe5e9)],
    near: [hex(0x78b2bd), hex(0x9ecbc4)],
    haze: hex(0xdff1e6),
    forest: [hex(0x4f9a83), hex(0x63aa86)],
    hill: [hex(0x3f8a66), hex(0x55a06a)],
    grass: [hex(0xb5e36a), hex(0x74c04c), hex(0x4c9c44), hex(0x37803f)],
    dirt: [hex(0x8a6a4e), hex(0x755840), hex(0x624936)],
    leaf: [hex(0x256048), hex(0x348354), hex(0x57a953), hex(0xa9d867)],
    wall: [hex(0x8a6a50), hex(0x745741), hex(0x5d4534)],
    roof: [hex(0xb05a45), hex(0x8c4538)],
    brick: [hex(0xb0b9b6), hex(0x939e9d), hex(0x788583)],
    stars: 0.00,
    lights: false,
    moon: false,
};
/// The world asleep.
const NIGHT: Palette = Palette {
    sky: [
        hex(0x070c14),
        hex(0x0a141f),
        hex(0x0f2029),
        hex(0x163038),
        hex(0x1f4246),
        hex(0x2a5552),
    ],
    sun: hex(0xe9f1e4),
    glow: hex(0x2c5a57),
    cloud: [hex(0x12262f), hex(0x193640), hex(0x24474b)],
    far: [hex(0x1c3d42), hex(0x234a4b)],
    near: [hex(0x142e35), hex(0x19383d)],
    haze: hex(0x234a4b),
    forest: [hex(0x0f252c), hex(0x122b31)],
    hill: [hex(0x0c1e25), hex(0x0f252a)],
    grass: [hex(0x3c6a52), hex(0x244a3d), hex(0x183731), hex(0x112a28)],
    dirt: [hex(0x262523), hex(0x1f1e1d), hex(0x191918)],
    leaf: [hex(0x0a181c), hex(0x0e2124), hex(0x15302d), hex(0x29503f)],
    wall: [hex(0x24221f), hex(0x1d1b1a), hex(0x161616)],
    roof: [hex(0x2a2222), hex(0x201b1c)],
    brick: [hex(0x1c3539), hex(0x172b30), hex(0x122227)],
    stars: 1.00,
    lights: false,
    moon: true,
};
/// The world asleep in the light app.
const BLUE_HOUR: Palette = Palette {
    sky: [
        hex(0x93a8d6),
        hex(0xa7b6e0),
        hex(0xbcc4e8),
        hex(0xd2cfee),
        hex(0xe6daee),
        hex(0xf5e6e8),
    ],
    sun: hex(0xffffff),
    glow: hex(0x5a5a5a),
    cloud: [hex(0xb0bbe2), hex(0xcccfee), hex(0xe6e1f4)],
    far: [hex(0xa6aed6), hex(0xc2c5e4)],
    near: [hex(0x8b99c6), hex(0xa1acd4)],
    haze: hex(0xd5d2ec),
    forest: [hex(0x647aa9), hex(0x758ab6)],
    hill: [hex(0x566e9a), hex(0x657ca6)],
    grass: [hex(0xaccdc8), hex(0x7fabaa), hex(0x5f8d97), hex(0x4a7284)],
    dirt: [hex(0x7a728c), hex(0x67617b), hex(0x57526a)],
    leaf: [hex(0x3d5480), hex(0x4d6791), hex(0x6685a6), hex(0x93b4bf)],
    wall: [hex(0x716c88), hex(0x5f5b76), hex(0x4d4b63)],
    roof: [hex(0x8d7a9e), hex(0x726487)],
    brick: [hex(0x98a2c3), hex(0x838eb3), hex(0x6e799c)],
    stars: 0.60,
    lights: false,
    moon: true,
};
