// SPDX-License-Identifier: GPL-3.0-only

//! From the text to the bytes of the code, with those that correct errors.

use crate::{LETTERS, LONGEST, Level, Mode, side};

/// How the bytes of a code are shared out. The text is cut into blocks, and each has its own correction.
pub struct Shape {
    /// All of the bytes.
    all: usize,
    blocks: usize,
    /// How many correct errors, in each block.
    checks: usize,
}

impl Shape {
    pub fn of(version: u8, level: Level) -> Self {
        // From table 9 of the standard, for versions 1 to 11 and from the lowest level to the highest.
        const CHECKS: [[u8; 11]; 4] = [
            [7, 10, 15, 20, 26, 18, 20, 24, 30, 18, 20],
            [10, 16, 26, 18, 24, 16, 18, 22, 22, 26, 30],
            [13, 22, 18, 26, 18, 24, 18, 22, 20, 24, 28],
            [17, 28, 22, 16, 22, 28, 26, 26, 24, 28, 24],
        ];
        const BLOCKS: [[u8; 11]; 4] = [
            [1, 1, 1, 1, 1, 2, 2, 2, 2, 4, 4],
            [1, 1, 1, 2, 2, 4, 4, 4, 5, 5, 5],
            [1, 1, 2, 2, 4, 4, 6, 6, 8, 8, 8],
            [1, 1, 2, 4, 4, 4, 5, 6, 8, 8, 11],
        ];
        let at = usize::from(version) - 1;
        Self {
            all: free_dots(version) / 8,
            blocks: BLOCKS[level as usize][at].into(),
            checks: CHECKS[level as usize][at].into(),
        }
    }

    /// How many bytes are for the text.
    pub const fn data(&self) -> usize {
        self.all - self.blocks * self.checks
    }
}

/// How many dots are not a part of the patterns that every code has.
const fn free_dots(version: u8) -> usize {
    let side = side(version);
    // Three corners with their edges, both lines of dots between them, and what says the level and the mask.
    let mut fixed = 3 * 64 + 2 * (side - 16) + 31;
    if version >= 2 {
        // Small squares, on a grid that has no place for the three corners. Some share dots with the lines.
        let across = version as usize / 7 + 2;
        fixed += 25 * (across * across - 3) - 10 * (across - 2);
    }
    if version >= 7 {
        fixed += 36;
    }
    side * side - fixed
}

/// The bytes in the order in which they are drawn.
pub struct Words {
    bytes: [u8; LONGEST],
    length: usize,
}

/// Puts numbers of any size one after the other.
struct Packer {
    bytes: [u8; LONGEST],
    bits: usize,
}

impl Packer {
    fn put(&mut self, value: usize, bits: usize) {
        for bit in (0..bits).rev() {
            self.bytes[self.bits / 8] |= ((value >> bit & 1) as u8) << (7 - self.bits % 8);
            self.bits += 1;
        }
    }
}

/// Of a letter in [`LETTERS`], or of a digit.
fn value(letter: u8) -> usize {
    LETTERS.iter().position(|other| *other == letter).unwrap_or_default()
}

/// The text has to fit.
fn pack(text: &[u8], mode: Mode, version: u8, room: usize) -> [u8; LONGEST] {
    let mut packer = Packer { bytes: [0; LONGEST], bits: 0 };
    packer.put(1 << mode as usize, 4);
    packer.put(text.len(), mode.count_bits(version));
    match mode {
        Mode::Numbers => text.chunks(3).for_each(|digits| {
            packer.put(digits.iter().fold(0, |sum, digit| 10 * sum + value(*digit)), 1 + 3 * digits.len());
        }),
        Mode::Capitals => text.chunks(2).for_each(|pair| match *pair {
            [one, other] => packer.put(45 * value(one) + value(other), 11),
            _ => packer.put(value(pair[0]), 6),
        }),
        Mode::Bytes => text.iter().for_each(|byte| packer.put((*byte).into(), 8)),
    }
    // Up to four clear bits end the text, and then what is left of the byte.
    let end = (packer.bits + 4).min(8 * room).div_ceil(8);
    for (byte, filler) in packer.bytes[end..room].iter_mut().zip([0xec, 0x11].into_iter().cycle()) {
        *byte = filler;
    }
    packer.bytes
}

impl Words {
    pub fn new(text: &[u8], mode: Mode, version: u8, level: Level) -> Self {
        let shape = Shape::of(version, level);
        let data = pack(text, mode, version, shape.data());
        let Shape { all, blocks, checks } = shape;
        // The last blocks have one byte more when they cannot all have the same.
        let (short, longer) = (shape.data() / blocks, shape.data() % blocks);
        let first_long = blocks - longer;
        let factors = factors(checks);
        let mut bytes = [0; LONGEST];
        let mut start = 0;
        for block in 0..blocks {
            let length = short + usize::from(block >= first_long);
            let part = &data[start..start + length];
            start += length;
            // The first of each block, then the second of each, and in the end what only the long ones have.
            for (at, byte) in part.iter().enumerate() {
                let place = if at < short { at * blocks + block } else { short * blocks + block - first_long };
                bytes[place] = *byte;
            }
            for (at, byte) in check(part, &factors[..checks]).into_iter().take(checks).enumerate() {
                bytes[shape.data() + at * blocks + block] = byte;
            }
        }
        Self { bytes, length: all }
    }

    /// From the first bit on. After the last one there may be some dots left, which stay clear.
    pub fn bit(&self, at: usize) -> bool {
        at < 8 * self.length && self.bytes[at / 8] >> (7 - at % 8) & 1 == 1
    }
}

/// The most that a block has.
const MOST_CHECKS: usize = 30;

/// In the field with 256 numbers where x⁸ is x⁴ + x³ + x² + 1.
fn multiply(one: u8, other: u8) -> u8 {
    (0..8).rev().fold(0, |sum: u8, bit| {
        let carry = if sum & 0x80 != 0 { 0x1d } else { 0 };
        (sum << 1) ^ carry ^ if other >> bit & 1 == 1 { one } else { 0 }
    })
}

/// Of the polynomial (x + 1)(x + 2)(x + 4)… of this degree, from the highest power and without its own.
fn factors(degree: usize) -> [u8; MOST_CHECKS] {
    let mut factors = [0; MOST_CHECKS];
    factors[degree - 1] = 1;
    let mut root = 1;
    for _ in 0..degree {
        for at in 0..degree {
            let next = if at + 1 < degree { factors[at + 1] } else { 0 };
            factors[at] = multiply(factors[at], root) ^ next;
        }
        root = multiply(root, 2);
    }
    factors
}

/// What is left of the block after it is divided by the polynomial with these factors.
fn check(block: &[u8], factors: &[u8]) -> [u8; MOST_CHECKS] {
    let mut rest = [0; MOST_CHECKS];
    for byte in block {
        let lead = byte ^ rest[0];
        rest.rotate_left(1);
        rest[factors.len() - 1] = 0;
        for (rest, factor) in rest.iter_mut().zip(factors) {
            *rest ^= multiply(*factor, lead);
        }
    }
    rest
}
