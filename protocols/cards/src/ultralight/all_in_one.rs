// SPDX-License-Identifier: GPL-3.0-only

//! All-In-One, a ticket for buses and trains, as Momentum's `all_in_one.c` reads it.

use oxiflipper_ultralight::Card;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct AllInOne {
    pub number: u32,
    pub layout: Layout,
    /// None is a layout in which nobody knows where they are. Momentum says 137 then.
    pub rides_left: Option<u8>,
}

/// How the ticket is written.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Layout {
    A,
    D,
    Two,
    Other(u8),
}

impl AllInOne {
    pub fn new(card: &Card) -> Option<Self> {
        let [mark, first, high, second] = card.page(4)?;
        let [third, fourth, last, _] = card.page(5)?;
        if [mark, first] != [0x45, 0xD9] {
            return None;
        }
        let (layout, rides_left) = match last & 0x0F {
            0x0A => (Layout::A, Some(card.page(8)?[0])),
            0x0D => (Layout::D, Some(card.page(9)?[1])),
            0x02 => (Layout::Two, None),
            code => (Layout::Other(code), None),
        };
        // It starts and ends in the middle of a byte.
        let around = u64::from_be_bytes([0, 0, 0, high, second, third, fourth, last]);
        Some(Self { number: (around >> 4) as u32, layout, rides_left })
    }
}
