// SPDX-License-Identifier: GPL-3.0-only

//! The `.bmp` that every program that paints can save, so nobody has to convert a picture for the Flipper. It can be of
//! any size: only the dots that are shown are read.

use oxiflipper_kit::{Files, Trouble};
use oxiflipper_viewer::Document;

use crate::bits::{BYTES, Order, Shape};

const HEADER: u32 = 54;
/// Where red is in four bytes of a dot, in a picture that says it. Every program that we know of uses this one.
const RED: u32 = 0x00ff_0000;

/// How light a dot has to be to stay clear, by its place, so that a gray becomes a pattern of dark and clear.
const PATTERN: [[u8; 4]; 4] = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];

pub struct Bmp {
    pub width: u32,
    pub height: u32,
    /// Where its dots start in the file, and how many bytes each row of them takes.
    start: u32,
    stride: u32,
    is_top_first: bool,
    /// Bits for each dot.
    depth: u32,
    /// How light each color is, when a dot is the number of one.
    colors: [u8; 256],
}

/// The part of a picture that is shown, and how large.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Crop {
    pub left: u32,
    pub top: u32,
    /// In dots of the picture.
    pub width: u32,
    pub height: u32,
    /// On the display.
    pub shape: Shape,
}

const fn light(blue: u8, green: u8, red: u8) -> u8 {
    ((blue as u32 * 29 + green as u32 * 150 + red as u32 * 77) >> 8) as u8
}

impl Bmp {
    pub fn is_one(document: &Document) -> bool {
        document.bytes(0, 2) == b"BM"
    }

    /// None is one of a kind that is not known here, or one that is not whole.
    pub fn read(document: &mut Document, files: &mut dyn Files) -> Result<Option<Self>, Trouble> {
        document.read_on(0, HEADER + 4, files)?;
        let Some((bmp, palette, count)) = Self::read_header(document) else { return Ok(None) };
        document.read_on(palette, count * 4, files)?;
        let mut colors = [0; 256];
        let (known, _) = document.bytes(palette, palette + count * 4).as_chunks();
        colors.iter_mut().zip(known).for_each(|(color, [blue, green, red, _])| *color = light(*blue, *green, *red));
        Ok(Some(Self { colors, ..bmp }))
    }

    /// The picture, and where its colors are and how many.
    fn read_header(document: &Document) -> Option<(Self, u32, u32)> {
        let number = |at: u32| document.bytes(at, at + 4).try_into().ok().map(u32::from_le_bytes);
        let (start, size, width, height) = (number(10)?, number(14)?, number(18)?, number(22)?.cast_signed());
        let (depth, packing, used) = (number(28)? & 0xffff, number(30)?, number(46)?);
        let is_plain = packing == 0 || packing == 3 && depth == 32 && number(HEADER)? == RED;
        let is_known = size >= 40 && is_plain && matches!(depth, 1 | 4 | 8 | 24 | 32);
        let (is_top_first, height) = (height < 0, height.unsigned_abs());
        // Each row fills whole groups of four bytes.
        let stride = width.checked_mul(depth)?.div_ceil(32).checked_mul(4)?;
        let end = stride.checked_mul(height)?.checked_add(start)?;
        if !is_known || width == 0 || height == 0 || end > document.size() {
            return None;
        }
        let count = match depth {
            1 | 4 | 8 if used == 0 => 1 << depth,
            1 | 4 | 8 => used.min(1 << depth),
            _ => 0,
        };
        let palette = size.checked_add(14).filter(|at| at + count * 4 <= document.size())?;
        Some((Self { width, height, start, stride, is_top_first, depth, colors: [0; 256] }, palette, count))
    }

    /// How large the display shows it. Turned on its side there is as much room for one that is tall.
    fn room(&self) -> (u32, u32) {
        if self.height > self.width { (64, 128) } else { (128, 64) }
    }

    pub fn is_larger(&self) -> bool {
        let (width, height) = self.room();
        self.width > width || self.height > height
    }

    /// All of it, as large as there is room for.
    pub fn whole(&self) -> Crop {
        let (mut width, mut height) = self.room();
        if !self.is_larger() {
            (width, height) = (self.width, self.height);
        } else if u64::from(self.width) * u64::from(height) >= u64::from(self.height) * u64::from(width) {
            height = (u64::from(self.height) * u64::from(width) / u64::from(self.width)).max(1) as u32;
        } else {
            width = (u64::from(self.width) * u64::from(height) / u64::from(self.height)).max(1) as u32;
        }
        let shape = Shape { width, height, order: Order::HighestFirst };
        Crop { left: 0, top: 0, width: self.width, height: self.height, shape }
    }

    /// The part around here, with each dot of the picture as one of the display.
    pub fn part(&self, left: u32, top: u32) -> Crop {
        let (width, height) = self.room();
        let (width, height) = (width.min(self.width), height.min(self.height));
        let (left, top) = (left.min(self.width - width), top.min(self.height - height));
        Crop { left, top, width, height, shape: Shape { width, height, order: Order::HighestFirst } }
    }

    /// How many bytes there are for a dot, or the one that it is in.
    const fn bytes(&self) -> u32 {
        self.depth.div_ceil(8)
    }

    /// The dot that comes at this turn, on the display and in the picture. They come as the file has them.
    fn dot(&self, crop: Crop, turn: u32) -> (u32, u32, u32, u32) {
        let Shape { width, height, .. } = crop.shape;
        let (x, row) = (turn % width, turn / width);
        let y = if self.is_top_first { row } else { height - 1 - row };
        // The middle of what this dot stands for.
        let middle =
            |at: u32, of: u32, all: u32| ((2 * u64::from(at) + 1) * u64::from(all) / (2 * u64::from(of))) as u32;
        (x, y, crop.left + middle(x, width, crop.width), crop.top + middle(y, height, crop.height))
    }

    /// Paints from this turn on, for as long as one read of the card goes, and says which one is next. None is that it
    /// is done.
    pub fn paint(
        &self,
        crop: Crop,
        mut turn: u32,
        into: &mut [u8; BYTES],
        document: &mut Document,
        files: &mut dyn Files,
    ) -> Result<Option<u32>, Trouble> {
        let Shape { width, height, order } = crop.shape;
        let stride = width.div_ceil(8);
        let mut has_read = false;
        while turn < width * height {
            let (x, y, column, line) = self.dot(crop, turn);
            let line = if self.is_top_first { line } else { self.height - 1 - line };
            let at = self.start + line * self.stride + (u64::from(column) * u64::from(self.depth) / 8) as u32;
            let mut bytes = document.bytes(at, at + self.bytes());
            if bytes.len() < self.bytes() as usize {
                if has_read {
                    return Ok(Some(turn));
                }
                has_read = true;
                document.read_on(at, self.bytes(), files)?;
                bytes = document.bytes(at, at + self.bytes());
            }
            let light = match (self.depth, bytes) {
                (1, [byte]) => self.colors[usize::from(byte >> (7 - column % 8) & 1)],
                (4, [byte]) => self.colors[usize::from(byte >> (4 - column % 2 * 4) & 15)],
                (8, [byte]) => self.colors[usize::from(*byte)],
                (_, [blue, green, red, ..]) => light(*blue, *green, *red),
                // The file is shorter than it was.
                _ => return Err(Trouble::Damaged),
            };
            let is_dark = light < PATTERN[y as usize % 4][x as usize % 4] * 16 + 8;
            let byte = &mut into[(y * stride + x / 8) as usize];
            *byte = *byte & !order.bit(x) | if is_dark { order.bit(x) } else { 0 };
            turn += 1;
        }
        Ok(None)
    }
}
