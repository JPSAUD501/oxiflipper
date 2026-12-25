// SPDX-License-Identifier: GPL-3.0-only

use crate::sentence::Position;

/// How to get from one place to another, on a round Earth with a radius of 6371 km.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Way {
    /// It is right to a few centimeters and a millionth, which is far better than any receiver.
    pub centimeters: u32,
    /// None when both are the same place.
    pub direction: Option<Direction>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    North,
    NorthEast,
    East,
    SouthEast,
    South,
    SouthWest,
    West,
    NorthWest,
}

impl Direction {
    /// Clockwise.
    const ALL: [Self; 8] = [
        Self::North,
        Self::NorthEast,
        Self::East,
        Self::SouthEast,
        Self::South,
        Self::SouthWest,
        Self::West,
        Self::NorthWest,
    ];
}

impl Position {
    pub fn way_to(&self, there: &Self) -> Way {
        if self == there {
            return Way { centimeters: 0, direction: None };
        }
        let angle = |millionths: i64| millionths << FRACTION;
        let (cos_here, sin_here) = rotate(angle(self.latitude.0));
        let (cos_there, sin_there) = rotate(angle(there.latitude.0));
        let (cos_between, sin_between) = rotate(angle(there.longitude.0 - self.longitude.0));

        let north = multiply(cos_here, sin_there) - multiply(multiply(sin_here, cos_there), cos_between);
        let east = multiply(cos_there, sin_between);
        let up = multiply(sin_here, sin_there) + multiply(multiply(cos_here, cos_there), cos_between);

        let (along, bearing) = point(north, east);
        let (_, arc) = point(up, multiply(along, UNGROWN));
        // An arc has at most 48 bits, and the number that it is multiplied with has 24.
        let centimeters = (arc.max(0) >> 12) * CENTIMETERS_PER_MILLION / (1_000_000 << (FRACTION - 12));
        let place = (bearing + CIRCLE + CIRCLE / 16) % CIRCLE / (CIRCLE / 8);
        Way { centimeters: centimeters as u32, direction: Some(Direction::ALL[place as usize]) }
    }
}

/// An angle is in millionths of a degree, with this many bits after the point.
const FRACTION: u32 = 20;
const CIRCLE: i64 = 360_000_000 << FRACTION;
/// A million millionths of a degree, on the ground.
const CENTIMETERS_PER_MILLION: i64 = 11_119_493;

/// A length is a number with 40 bits after the point.
const ONE: u32 = 40;
/// With this many steps an angle is right to a millimeter on the ground.
const STEPS: usize = 34;
/// Each step of CORDIC makes a vector longer. All together undo this.
const UNGROWN: i64 = 667_681_663_043;
/// The angles whose tangents are 1, 1/2, 1/4 and so on. After the last one, each is half of the one before.
const ANGLES: [i64; 13] = [
    47_185_920_000_000,
    27_855_475_103_056,
    14_718_068_030_624,
    7_471_121_143_066,
    3_750_058_393_597,
    1_876_857_305_952,
    938_657_668_358,
    469_357_476_824,
    234_682_319_234,
    117_341_607_235,
    58_670_859_570,
    29_335_436_779,
    14_667_719_264,
];

fn step(place: usize) -> i64 {
    ANGLES.get(place).copied().unwrap_or_else(|| ANGLES[12] >> (place - 12))
}

fn multiply(a: i64, b: i64) -> i64 {
    // The last ten bits of each are less than a centimeter on the ground, and would not fit.
    ((a >> 10) * (b >> 10)) >> (ONE - 20)
}

/// The cosine and the sine, by CORDIC: it needs only shifts and additions, and so neither floats nor tables of them.
fn rotate(angle: i64) -> (i64, i64) {
    // It reaches 99 degrees to each side.
    let angle = (angle + CIRCLE / 2).rem_euclid(CIRCLE) - CIRCLE / 2;
    let (mut left, is_behind) = match angle {
        ..QUARTER_BACK => (angle + CIRCLE / 2, true),
        QUARTER.. => (angle - CIRCLE / 2, true),
        _ => (angle, false),
    };
    let (mut x, mut y) = (UNGROWN, 0);
    for place in 0..STEPS {
        if left >= 0 {
            (x, y) = (x - (y >> place), y + (x >> place));
            left -= step(place);
        } else {
            (x, y) = (x + (y >> place), y - (x >> place));
            left += step(place);
        }
    }
    if is_behind { (-x, -y) } else { (x, y) }
}

const QUARTER: i64 = CIRCLE / 4;
const QUARTER_BACK: i64 = -QUARTER;

/// Where a vector points, from -180 to 180 degrees, and its length, grown by CORDIC.
fn point(x: i64, y: i64) -> (i64, i64) {
    let (mut angle, mut x, mut y) = match (x < 0, y < 0) {
        (false, _) => (0, x, y),
        (true, false) => (CIRCLE / 2, -x, -y),
        (true, true) => (-CIRCLE / 2, -x, -y),
    };
    for place in 0..STEPS {
        if y >= 0 {
            (x, y) = (x + (y >> place), y - (x >> place));
            angle += step(place);
        } else {
            (x, y) = (x - (y >> place), y + (x >> place));
            angle -= step(place);
        }
    }
    (x, angle)
}
