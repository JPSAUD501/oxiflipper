// SPDX-License-Identifier: GPL-3.0-only

//! The pictures of the Flipper: a bit for each dot, in rows of whole bytes, where 1 is dark.

use oxiflipper_viewer::Document;

/// What the display has.
pub const BYTES: usize = 1024;
/// A `.bm` does not say how wide it is. Those of Momentum's app, and the pictures that move, are as wide as the display.
const ROW: u32 = 16;

/// Which bit of a byte is the dot on the left.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Order {
    /// Those made for Momentum's app.
    HighestFirst,
    /// Those of the firmware: its icons and the pictures that move.
    LowestFirst,
}

impl Order {
    pub const fn other(self) -> Self {
        match self {
            Self::HighestFirst => Self::LowestFirst,
            Self::LowestFirst => Self::HighestFirst,
        }
    }

    pub const fn bit(self, x: u32) -> u8 {
        match self {
            Self::HighestFirst => 0x80 >> (x % 8),
            Self::LowestFirst => 1 << (x % 8),
        }
    }
}

/// How large it is, and how its dots are kept.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Shape {
    pub width: u32,
    pub height: u32,
    pub order: Order,
}

/// Reads a `.bm`, or a `.bmx`, which has its size before the same data. All of it is in memory. None is that it is no
/// such picture.
pub fn read(document: &Document, has_size: bool, into: &mut [u8; BYTES]) -> Option<Shape> {
    let start = if has_size { 8 } else { 0 };
    let data = document.bytes(start, document.size());
    let (count, is_packed) = match *data.first()? {
        0 => {
            let data = &data[1..];
            into.get_mut(..data.len())?.copy_from_slice(data);
            (data.len() as u32, false)
        }
        1 => {
            let count = u16::from_le_bytes([*data.get(2)?, *data.get(3)?]);
            (unpack(data.get(4..4 + usize::from(count))?, into)? as u32, true)
        }
        _ => return None,
    };
    if has_size {
        let number = |at| document.bytes(at, at + 4).try_into().ok().map(u32::from_le_bytes);
        let (width, height) = (number(0)?, number(4)?);
        let is_whole = width.div_ceil(8).checked_mul(height)? <= count;
        let is_shown = matches!((width, height), (1..=128, 1..=64) | (1..=64, 1..=128));
        return (is_whole && is_shown).then_some(Shape { width, height, order: Order::LowestFirst });
    }
    let order = if is_packed { Order::LowestFirst } else { Order::HighestFirst };
    (count > 0 && count % ROW == 0).then_some(Shape { width: ROW * 8, height: count / ROW, order })
}

/// Undoes the packing of the firmware, which is heatshrink with a window of 8 bits and a length of 4. A 1 is before a
/// byte. A 0 is before how far back to go and how much to take from there, both less one. None is that it is broken, or
/// more than there is room for.
fn unpack(packed: &[u8], into: &mut [u8; BYTES]) -> Option<usize> {
    let mut bits = packed.iter().flat_map(|byte| (0..8).rev().map(move |bit| byte >> bit & 1));
    let mut count = 0;
    // What is left at the end is too little for another step, and only fills the last byte.
    while let Some(is_byte) = bits.next() {
        let mut number =
            |size| (0..size).try_fold(0_usize, |number, _| bits.next().map(|bit| number << 1 | usize::from(bit)));
        if is_byte == 1 {
            let Some(byte) = number(8) else { break };
            *into.get_mut(count)? = byte as u8;
            count += 1;
        } else {
            let Some((back, length)) = number(8).zip(number(4)) else { break };
            for _ in 0..=length {
                // Before the start there are zeros to take from.
                let byte = count.checked_sub(back + 1).map_or(0, |at| into[at]);
                *into.get_mut(count)? = byte;
                count += 1;
            }
        }
    }
    Some(count)
}
