// SPDX-License-Identifier: GPL-3.0-only

//! A PNG as the pictures of a theme are: a dot is dark or not, a row starts on a byte, and its first dot is the lowest bit.
//!
//! The dots and the bytes are those that Momentum's packer makes, so a theme is the same file from both. What decides that
//! was found out with pictures of ours, which are in `packs/packer` of the recorded files.

use std::io::Cursor;

use png::{BitDepth, ColorType, Decoder, Limits, Transformations};

/// More than any picture of a theme has, and little enough to have in memory.
const MOST_DOTS: u64 = 1 << 24;

/// How far back a copy goes, and how much it has at most: heatshrink with a window of 8 bits and a length of 4.
const WINDOW: usize = 256;
const LONGEST: usize = 16;
const COPY_BITS: u32 = 1 + 8 + 4;
const LITERAL_BITS: u32 = 1 + 8;

pub struct Picture {
    pub width: u32,
    pub height: u32,
    rows: Vec<u8>,
    /// A dot that is transparent came out dark, by the color that is under it.
    pub has_dark_glass: bool,
    /// Some of its colors are neither black nor white.
    pub has_grays: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Unreadable {
    TooLarge,
    Damaged,
}

impl From<png::DecodingError> for Unreadable {
    fn from(error: png::DecodingError) -> Self {
        match error {
            png::DecodingError::LimitsExceeded => Self::TooLarge,
            _ => Self::Damaged,
        }
    }
}

impl Picture {
    pub fn read(file: &[u8]) -> Result<Self, Unreadable> {
        let mut decoder = Decoder::new_with_limits(Cursor::new(file), Limits { bytes: 1 << 27 });
        decoder.set_transformations(Transformations::IDENTITY);
        let header = decoder.read_header_info()?;
        let (width, height) = (header.width, header.height);
        if u64::from(width) * u64::from(height) > MOST_DOTS {
            return Err(Unreadable::TooLarge);
        }
        let mut reader = decoder.read_info()?;
        let mut bytes = vec![0; reader.output_buffer_size().ok_or(Unreadable::TooLarge)?];
        let shape = reader.next_frame(&mut bytes)?;
        let info = reader.info();
        let (palette, clear) = (info.palette.as_deref().unwrap_or_default(), info.trns.as_deref().unwrap_or_default());

        let color = |at: u8| {
            let color = palette.get(usize::from(at) * 3..).and_then(|rest| rest.first_chunk()).copied();
            color.unwrap_or_default()
        };
        let parts = shape.color_type.samples();
        let mut dots = Vec::with_capacity(width as usize * height as usize);
        for row in bytes.chunks_exact(shape.line_size) {
            let numbers = numbers(row, shape.bit_depth, width as usize * parts);
            dots.extend(numbers.chunks_exact(parts).map(|numbers| match (shape.color_type, numbers) {
                (ColorType::Indexed, [at]) => {
                    Dot { color: color(*at), is_clear: clear.get(usize::from(*at)) == Some(&0) }
                }
                (_, [red, green, blue, rest @ ..]) => {
                    Dot { color: [*red, *green, *blue], is_clear: rest.first() == Some(&0) }
                }
                (_, [gray, rest @ ..]) => Dot { color: [scaled(*gray, shape.bit_depth); 3], is_clear: rest == [0] },
                (_, []) => Dot::default(),
            }));
        }

        let darks = if shape.color_type == ColorType::Indexed {
            dots.iter().map(|dot| dot.light() < 128_000).collect()
        } else {
            dithered(&dots, width as usize)
        };
        let mut rows = Vec::with_capacity(width.div_ceil(8) as usize * height as usize);
        for line in darks.chunks(width as usize) {
            let byte = |dots: &[bool]| dots.iter().rev().fold(0, |byte, dot| byte << 1 | u8::from(*dot));
            rows.extend(line.chunks(8).map(byte));
        }
        Ok(Self {
            width,
            height,
            rows,
            has_dark_glass: dots.iter().zip(&darks).any(|(dot, is_dark)| dot.is_clear && *is_dark),
            has_grays: dots.iter().any(|dot| !dot.is_clear && ![[0; 3], [255; 3]].contains(&dot.color)),
        })
    }

    /// As one picture of several, which has its size in another file.
    pub fn as_bm(&self) -> Vec<u8> {
        packed(&self.rows)
    }

    /// As an icon, which has its size before it.
    pub fn as_bmx(&self) -> Vec<u8> {
        [&self.width.to_le_bytes()[..], &self.height.to_le_bytes(), &self.as_bm()].concat()
    }
}

#[derive(Clone, Copy, Default)]
struct Dot {
    color: [u8; 3],
    is_clear: bool,
}

impl Dot {
    /// From 0 to 255,000 (ITU-R BT.601).
    fn light(self) -> i32 {
        let [red, green, blue] = self.color.map(i32::from);
        red * 299 + green * 587 + blue * 114
    }
}

/// The numbers of a row. Of one in two bytes the high one counts.
fn numbers(row: &[u8], depth: BitDepth, count: usize) -> Vec<u8> {
    match depth {
        BitDepth::Eight => row.to_vec(),
        BitDepth::Sixteen => row.iter().step_by(2).copied().collect(),
        BitDepth::One | BitDepth::Two | BitDepth::Four => {
            let bits = depth as usize;
            let number = |at: usize| row[at * bits / 8] >> (8 - bits - at * bits % 8) & ((1 << bits) - 1);
            (0..count).map(number).collect()
        }
    }
}

const fn scaled(gray: u8, depth: BitDepth) -> u8 {
    match depth {
        BitDepth::One => gray * 255,
        BitDepth::Two => gray * 85,
        BitDepth::Four => gray * 17,
        BitDepth::Eight | BitDepth::Sixteen => gray,
    }
}

/// Which dots are dark, by Floyd and Steinberg: what a dot is too light or too dark goes on to those around it, in 16ths.
/// A picture without grays stays as it is.
fn dithered(dots: &[Dot], width: usize) -> Vec<bool> {
    let mut darks = Vec::with_capacity(dots.len());
    // One more on each side needs no exception.
    let mut below = vec![0; width + 2];
    for line in dots.chunks(width) {
        let here = std::mem::replace(&mut below, vec![0; width + 2]);
        let mut right = 0;
        for (x, dot) in line.iter().enumerate() {
            let wanted = (dot.light() / 1000 + (right + here[x + 1]) / 16).clamp(0, 255);
            let is_dark = wanted <= 128;
            let left = if is_dark { wanted } else { wanted - 255 };
            right = 7 * left;
            below[x] += 3 * left;
            below[x + 1] += 5 * left;
            below[x + 2] += left;
            darks.push(is_dark);
        }
    }
    darks
}

/// The rows as the device reads them: packed when that is shorter, and plain otherwise.
fn packed(rows: &[u8]) -> Vec<u8> {
    let shrunk = shrunk(rows);
    match u16::try_from(shrunk.len()) {
        Ok(length) if shrunk.len() + 4 < rows.len() + 1 => [&[1, 0][..], &length.to_le_bytes(), &shrunk].concat(),
        _ => [&[0][..], rows].concat(),
    }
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
