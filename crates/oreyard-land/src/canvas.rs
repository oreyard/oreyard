//! The canvas the land is painted on, and its colours.

use image::RgbaImage;

/// Red, green and blue, each from 0 to 255. Not whole numbers, so mixing many times stays exact.
pub type Color = [f32; 3];

pub const BLACK: Color = [0.0; 3];
pub const WHITE: Color = [255.0; 3];

/// A colour written the usual way: `hex(0xff8800)`.
pub const fn hex(code: u32) -> Color {
    [
        ((code >> 16) & 255) as f32,
        ((code >> 8) & 255) as f32,
        (code & 255) as f32,
    ]
}

/// A colour between two others: 0 is all `from`, 1 is all `to`.
pub fn mix(from: Color, to: Color, amount: f32) -> Color {
    std::array::from_fn(|i| from[i] + (to[i] - from[i]) * amount)
}

/// The colour as a screen wants it: whole numbers.
pub fn to_bytes(color: Color) -> [u8; 3] {
    color.map(|part| (part + 0.5) as u8)
}

/// The colour as we paint with it.
pub fn from_bytes(color: [u8; 3]) -> Color {
    color.map(f32::from)
}

/// Rounds to the nearest whole number, halves always up (Rust's own `round` takes -0.5 to -1).
pub fn round(number: f64) -> i32 {
    (number + 0.5).floor() as i32
}

/// A pattern of 4 by 4 dots between 0 and 1. Adding it before rounding turns hard stripes into
/// dots, the old way of showing more colours than there are.
pub fn dither(x: i32, y: i32) -> f64 {
    const PATTERN: [u8; 16] = [0, 8, 2, 10, 12, 4, 14, 6, 3, 11, 1, 9, 15, 7, 13, 5];
    let place = (y & 3) * 4 + (x & 3);
    (f64::from(PATTERN[place as usize]) + 0.5) / 16.0
}

/// A picture being painted. It is a window onto the land: `left` is the land's column at the
/// window's left edge, and painting outside the window does nothing.
pub struct Canvas {
    pub left: i32,
    pub width: i32,
    pub height: i32,
    dots: Vec<Color>,
}

impl Canvas {
    /// An empty canvas in one colour.
    pub fn new(left: i32, width: u32, height: u32, color: Color) -> Canvas {
        Canvas {
            left,
            width: width as i32,
            height: height as i32,
            dots: vec![color; width as usize * height as usize],
        }
    }

    /// The land's column just past the right edge.
    pub fn right(&self) -> i32 {
        self.left + self.width
    }

    /// The dot at a place on the land, when it's inside the window.
    fn get(&mut self, x: i32, y: i32) -> Option<&mut Color> {
        let column = x - self.left;
        if column < 0 || column >= self.width || y < 0 || y >= self.height {
            return None;
        }
        self.dots.get_mut((y * self.width + column) as usize)
    }

    /// Paints one dot.
    pub fn dot(&mut self, x: i32, y: i32, color: Color) {
        if let Some(dot) = self.get(x, y) {
            *dot = color;
        }
    }

    /// Paints one dot with see-through paint: 0 leaves it alone, 1 covers it.
    pub fn tint(&mut self, x: i32, y: i32, color: Color, amount: f32) {
        if let Some(dot) = self.get(x, y) {
            *dot = mix(*dot, color, amount);
        }
    }

    /// Covers the whole canvas with see-through paint.
    pub fn tint_all(&mut self, color: Color, amount: f32) {
        for dot in &mut self.dots {
            *dot = mix(*dot, color, amount);
        }
    }

    /// Shines light on one dot, which can only make it brighter.
    pub fn shine(&mut self, x: i32, y: i32, color: Color, amount: f32) {
        if let Some(dot) = self.get(x, y) {
            for (part, light) in dot.iter_mut().zip(color) {
                *part = (*part + light * amount).min(255.0);
            }
        }
    }

    /// Paints a rectangle.
    pub fn rect(&mut self, x: i32, y: i32, width: i32, height: i32, color: Color) {
        for row in y..y + height {
            for column in x..x + width {
                self.dot(column, row, color);
            }
        }
    }

    /// A round light that gets weaker towards its edge. `flat` above 1 makes it wider than high.
    pub fn glow(&mut self, x: i32, y: i32, radius: i32, color: Color, amount: f32, flat: f64) {
        for down in -radius..=radius {
            for across in -radius..=radius {
                let distance = f64::from(across).hypot(f64::from(down) * flat) / f64::from(radius);
                if distance >= 1.0 {
                    continue;
                }
                let strength = (1.0 - distance) * (1.0 - distance);
                let step = (strength * 16.0 + dither(x + across, y + down)).floor() / 16.0;
                if step > 0.0 {
                    self.shine(x + across, y + down, color, step as f32 * amount);
                }
            }
        }
    }

    /// The finished picture.
    pub fn into_picture(self) -> RgbaImage {
        let mut picture = RgbaImage::new(self.width as u32, self.height as u32);
        for (pixel, dot) in picture.pixels_mut().zip(self.dots) {
            let [red, green, blue] = to_bytes(dot);
            pixel.0 = [red, green, blue, 255];
        }
        picture
    }
}
