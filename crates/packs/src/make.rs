// SPDX-License-Identifier: GPL-3.0-only

//! What a computer makes for the device. It takes as much memory as it wants, so the device has none of it.

use alloc::vec::Vec;

use crate::{Cut, Film, Flaw, Size, Sum};

/// How far back a copy goes, and how much it has at most: heatshrink with a window of 8 bits and a length of 4.
const WINDOW: usize = 256;
const LONGEST: usize = 16;
const COPY_BITS: u32 = 1 + 8 + 4;
const LITERAL_BITS: u32 = 1 + 8;

/// A `.bm`: the rows of a picture, packed when that is shorter, and plain otherwise. The first dot of a row is the lowest
/// bit.
pub fn picture(rows: &[u8]) -> Vec<u8> {
    let shrunk = shrunk(rows);
    match u16::try_from(shrunk.len()) {
        Ok(length) if shrunk.len() + 4 < rows.len() + 1 => [&[1, 0][..], &length.to_le_bytes(), &shrunk].concat(),
        _ => [&[0][..], rows].concat(),
    }
}

/// The file of a [`Film`]. `text` is a whole `meta.txt`, and each picture a whole `.bm`, in the order of their numbers. The
/// ones for a display that is held upright are as many, and come with their width and height.
pub fn film(text: &str, pictures: &[Vec<u8>], upright: Option<([u8; 2], &[Vec<u8>])>) -> Result<Vec<u8>, Flaw> {
    let (size, others) = match upright {
        Some(([width, height], others)) => (Some(Size::upright(width, height)?), others),
        None => (None, &[][..]),
    };
    if size.is_some() && others.len() != pictures.len() {
        return Err(Flaw::CutShort);
    }
    let cut = |bytes: &[u8], at: usize| {
        let (Ok(at), Ok(length)) = (at.try_into(), bytes.len().try_into()) else { return Err(Flaw::TooLarge) };
        Ok(Cut { at, length, sum: Sum::of(bytes) })
    };
    let first = Film::BYTES + (pictures.len() + others.len()) * Cut::BYTES;
    let (mut table, mut behind) = (Vec::new(), Vec::new());
    for picture in pictures.iter().chain(others) {
        table.extend(cut(picture, first + behind.len())?.write());
        behind.extend(picture);
    }
    let film = Film::new(pictures.len(), size, cut(text.as_bytes(), first + behind.len())?)?;
    Ok([&film.write()[..], &table, &behind, text.as_bytes()].concat())
}

/// The format of heatshrink, by Scott Vokes: a 1 and a byte, or a 0, how far back a copy starts and how long it is. Of two
/// copies that are as long the nearest is taken, and before the first byte there are zeros.
fn shrunk(bytes: &[u8]) -> Vec<u8> {
    let window = [&[0; WINDOW][..], bytes].concat();
    let mut bits = Bits::default();
    let mut at = WINDOW;
    while let Some(byte) = window.get(at) {
        let rest = &window[at..];
        let length = |back: usize| {
            let same = window[at - back..].iter().zip(rest).take(LONGEST).take_while(|(one, other)| one == other);
            same.count()
        };
        let (length, back) =
            (1..=WINDOW).rev().map(|back| (length(back), back)).max_by_key(|copy| copy.0).unwrap_or((0, 0));
        if length > 1 {
            bits.put(((back - 1) << 4 | (length - 1)) as u32, COPY_BITS);
            at += length;
        } else {
            bits.put(1 << 8 | u32::from(*byte), LITERAL_BITS);
            at += 1;
        }
    }
    bits.bytes
}

/// The highest bit of each byte is the first.
#[derive(Default)]
struct Bits {
    bytes: Vec<u8>,
    /// How many of the last byte are taken.
    used: u32,
}

impl Bits {
    fn put(&mut self, number: u32, count: u32) {
        for bit in (0..count).rev() {
            if self.used.is_multiple_of(8) {
                self.bytes.push(0);
                self.used = 0;
            }
            if let Some(last) = self.bytes.last_mut() {
                *last |= ((number >> bit & 1) as u8) << (7 - self.used);
            }
            self.used += 1;
        }
    }
}
