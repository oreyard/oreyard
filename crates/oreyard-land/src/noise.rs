//! Numbers that look random but always come out the same, so the land never changes between two
//! paintings.

/// A source of numbers that look random. The same start gives the same numbers in the same order.
pub struct Dice(u32);

impl Dice {
    /// Starts a new row of numbers.
    pub fn new(start: i32) -> Dice {
        let mixed = (i64::from(start) * 0x9e37_79b9) as u32;
        Dice(mixed.max(1))
    }

    /// The next number, from 0 up to (not including) 1.
    pub fn roll(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        f64::from(self.0) / 4_294_967_296.0
    }

    /// The next whole number, from 0 up to (not including) `limit`.
    pub fn below(&mut self, limit: i32) -> i32 {
        (self.roll() * f64::from(limit)) as i32
    }
}

/// A number from 0 to 1 that belongs to one place on a line.
pub fn at(x: f64, seed: i32) -> f64 {
    // Going through i64 keeps only the lowest 32 bits, whatever the size or sign.
    let start = (x * 374_761_393.0 + f64::from(seed) * 668_265_263.0) as i64 as u32;
    let mut mixed = start.wrapping_mul(1_274_126_177);
    mixed ^= mixed >> 13;
    mixed = mixed.wrapping_mul(1_103_515_245);
    f64::from(mixed ^ (mixed >> 16)) / 4_294_967_296.0
}

/// A number from 0 to 1 that belongs to one place on a surface.
pub fn at_point(x: f64, y: f64, seed: i32) -> f64 {
    at(x * 7919.0 + y * 104_729.0, seed)
}

/// Like [`at_point`], for one dot of the picture.
pub fn at_dot(x: i32, y: i32, seed: i32) -> f64 {
    at_point(f64::from(x), f64::from(y), seed)
}

/// A wavy line: like [`at`], but flowing smoothly from one whole number to the next.
pub fn wave(x: f64, seed: i32) -> f64 {
    let whole = x.floor();
    let part = ease(x - whole);
    at(whole, seed) * (1.0 - part) + at(whole + 1.0, seed) * part
}

/// A wavy line with smaller waves on top of the big ones, like the outline of a mountain.
pub fn rough_wave(mut x: f64, seed: i32, layers: i32) -> f64 {
    let (mut sum, mut total, mut strength) = (0.0, 0.0, 0.5);
    for layer in 0..layers {
        sum += strength * wave(x, seed + layer * 31);
        total += strength;
        strength *= 0.5;
        x *= 2.0;
    }
    sum / total
}

/// Soft patches on a surface.
pub fn patches(x: f64, y: f64, seed: i32) -> f64 {
    let (left, top) = (x.floor(), y.floor());
    let (across, down) = (ease(x - left), ease(y - top));
    let row = |y| at_point(left, y, seed) * (1.0 - across) + at_point(left + 1.0, y, seed) * across;
    row(top) * (1.0 - down) + row(top + 1.0) * down
}

/// Makes a straight way from 0 to 1 start and end gently.
fn ease(t: f64) -> f64 {
    t * t * (3.0 - 2.0 * t)
}
