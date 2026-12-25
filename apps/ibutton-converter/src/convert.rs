// SPDX-License-Identifier: GPL-3.0-only

//! The ways in which a door with a reader for all three sorts of keys may see the number of one of them as that of
//! another. Which one a door has nobody can tell from the key.

use oxiflipper_ibutton::{Cyfral, Metakom, Rom};

/// A key that a blank for Dallas keys can stand in for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Source {
    Cyfral(Cyfral),
    Metakom(Metakom),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Way {
    Direct,
    Reversed,
    /// The name that it has among those who copy keys.
    Named(&'static str),
}

type Serial = [u8; 6];
type Convert = fn([u8; 2]) -> Serial;

const CYFRAL: [(&str, Convert); 8] = [
    ("C1", |[a, b]| [a, b, 1, 0, 0, 0]),
    ("C2", |[a, b]| [a | (b & 0x02) << 5, b | (b & 0x08) >> 3, 1, 0, 0, 0]),
    ("C2 Alt", |[a, b]| {
        let high = b & 0xAA;
        [a | high << 5, b | high >> 3, 1, 0, 0, 0]
    }),
    ("C3", |[a, b]| [one_of_four(b >> 4), one_of_four(b), one_of_four(a >> 4), one_of_four(a), 0, 0]),
    // Some readers see every Cyfral key as this one.
    ("C4", |_| [0xFF, 0xFF, 0xFF, 0xFF, 0, 0]),
    ("C5", |[a, b]| [swapped(a), swapped(b) & 0x0F, 0x80, 0, 0, 0]),
    ("C6", |[a, b]| [swapped(a), swapped(b), 0x80, 0, 0, 0]),
    ("C7", |[a, b]| [!a, !b, 0, 0, 0, 0]),
];

/// Each of the two lowest pairs of bits as four bits of which one is set.
const fn one_of_four(half: u8) -> u8 {
    8 >> (half >> 2 & 3) << 4 | 8 >> (half & 3)
}

/// The two pairs of bits in each half change places, and every bit is the other one.
const fn swapped(byte: u8) -> u8 {
    !((byte & 0x33) << 2 | (byte & 0xCC) >> 2)
}

impl Source {
    /// How many ways there are for it.
    pub const fn count(self) -> usize {
        match self {
            Self::Cyfral(_) => CYFRAL.len(),
            Self::Metakom(_) => 2,
        }
    }

    /// The number of a DS1990. None is that there are not so many ways.
    pub fn convert(self, at: usize) -> Option<(Way, Rom)> {
        let (way, serial) = match (self, at) {
            (Self::Cyfral(Cyfral(code)), _) => {
                let (name, convert) = CYFRAL.get(at)?;
                (Way::Named(name), convert(code))
            }
            (Self::Metakom(Metakom([a, b, c, d])), 0) => (Way::Direct, [a, b, c, d, 0, 0]),
            (Self::Metakom(Metakom([a, b, c, d])), 1) => (Way::Reversed, [d, c, b, a, 0, 0]),
            (Self::Metakom(_), _) => return None,
        };
        let [a, b, c, d, e, f] = serial;
        Some((way, Rom([1, a, b, c, d, e, f, 0]).corrected()))
    }
}
