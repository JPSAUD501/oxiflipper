// SPDX-License-Identifier: GPL-3.0-only

//! Reads a PNG of any kind into dots.

use oxiflipper_archive::{Zlib, ZlibFault};

use crate::{
    album::{LONGEST_SIDE, Size},
    read::{Fault, Source},
};

pub const SIGNATURE: [u8; 8] = *b"\x89PNG\r\n\x1a\n";

/// What came of the rows of a large picture while it is read. A PNG may copy from 32 KB before, which is more than there is
/// memory for.
const ROWS: &str = "rows.part";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Color {
    pub red: u8,
    pub green: u8,
    pub blue: u8,
    /// 0 is clear.
    pub alpha: u8,
}

/// What becomes a dark dot.
pub type Rule = fn(Color) -> bool;

/// The darker half of what can be seen. Momentum's IconEdit takes only pure black, and does not look at what is clear.
pub fn is_dark(color: Color) -> bool {
    let light = 299 * u32::from(color.red) + 587 * u32::from(color.green) + 114 * u32::from(color.blue);
    color.alpha >= 128 && light < 128_000
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Gray,
    Color,
    Palette,
    GrayAndAlpha,
    ColorAndAlpha,
}

#[derive(Clone, Copy)]
struct Header {
    size: Size,
    kind: Kind,
    /// Bits for each sample.
    depth: usize,
    is_interlaced: bool,
}

/// Where the first dot is, and how far the next ones are.
struct Pass {
    first: [u16; 2],
    step: [u16; 2],
}

const WHOLE: [Pass; 1] = [Pass { first: [0, 0], step: [1, 1] }];
const INTERLACED: [Pass; 7] = [
    Pass { first: [0, 0], step: [8, 8] },
    Pass { first: [4, 0], step: [8, 8] },
    Pass { first: [0, 4], step: [4, 8] },
    Pass { first: [2, 0], step: [4, 4] },
    Pass { first: [0, 2], step: [2, 4] },
    Pass { first: [1, 0], step: [2, 2] },
    Pass { first: [0, 1], step: [1, 2] },
];

const COLORS: usize = 256;

impl Header {
    /// Whatever comes first in the file has to be this.
    fn read(bytes: &mut dyn Iterator<Item = u8>) -> Result<Self, Fault> {
        let mut chunk = [0; 8 + 13 + 4];
        fill(bytes, &mut chunk)?;
        let [.., b'I', b'H', b'D', b'R'] = chunk[..8] else { return Err(Fault::Damaged) };
        let side = |at: usize| u32::from_be_bytes([chunk[at], chunk[at + 1], chunk[at + 2], chunk[at + 3]]);
        let side = |at| match side(at) {
            0 => Err(Fault::Damaged),
            side => u16::try_from(side).ok().filter(|side| *side <= LONGEST_SIDE).ok_or(Fault::TooLarge),
        };
        let size = Size { width: side(8)?, height: side(12)? };
        let (depth, kind) = match (chunk[16], chunk[17]) {
            (depth @ (1 | 2 | 4 | 8 | 16), 0) => (depth, Kind::Gray),
            (depth @ (8 | 16), 2) => (depth, Kind::Color),
            (depth @ (1 | 2 | 4 | 8), 3) => (depth, Kind::Palette),
            (depth @ (8 | 16), 4) => (depth, Kind::GrayAndAlpha),
            (depth @ (8 | 16), 6) => (depth, Kind::ColorAndAlpha),
            _ => return Err(Fault::Damaged),
        };
        Ok(Self { size, kind, depth: depth.into(), is_interlaced: chunk[20] == 1 })
    }

    const fn bits(&self) -> usize {
        let samples = match self.kind {
            Kind::Gray | Kind::Palette => 1,
            Kind::GrayAndAlpha => 2,
            Kind::Color => 3,
            Kind::ColorAndAlpha => 4,
        };
        samples * self.depth
    }

    fn passes(&self) -> &'static [Pass] {
        if self.is_interlaced { &INTERLACED } else { &WHOLE }
    }
}

fn fill(bytes: &mut dyn Iterator<Item = u8>, into: &mut [u8]) -> Result<(), Fault> {
    into.iter_mut().try_for_each(|place| bytes.next().map(|byte| *place = byte)).ok_or(Fault::Damaged)
}

fn skip(bytes: &mut dyn Iterator<Item = u8>, count: u32) {
    // A length that is not true ends with the file.
    _ = (0..count).try_for_each(|_| bytes.next().map(drop));
}

/// How long the next chunk is, and of which kind.
fn next_chunk(bytes: &mut dyn Iterator<Item = u8>) -> Option<(u32, [u8; 4])> {
    let mut head = [0; 8];
    fill(bytes, &mut head).ok()?;
    let [a, b, c, d, kind @ ..] = head;
    Some((u32::from_be_bytes([a, b, c, d]), kind))
}

/// What is in all chunks of the picture, one after the other.
struct Body<'b, 'a> {
    bytes: &'b mut Source<'a>,
    left: u32,
    has_ended: bool,
}

impl Iterator for Body<'_, '_> {
    type Item = u8;

    fn next(&mut self) -> Option<u8> {
        while self.left == 0 && !self.has_ended {
            skip(self.bytes, 4);
            match next_chunk(self.bytes) {
                Some((length, [b'I', b'D', b'A', b'T'])) => self.left = length,
                _ => self.has_ended = true,
            }
        }
        if self.has_ended {
            return None;
        }
        self.left -= 1;
        self.bytes.next()
    }
}

/// Reads what comes after the [`SIGNATURE`]. The dots go to the start of `free`, and the rest of it is for the work.
/// Says whether the file was whole. Of one that is not, there is what came before the fault.
pub fn read(bytes: &mut Source<'_>, free: &mut [u8], rule: Rule) -> Result<(Size, bool), Fault> {
    let header = Header::read(bytes)?;
    let size = header.size;
    if !size.fits(1) {
        return Err(Fault::TooLarge);
    }
    let (dots, free) = free.split_at_mut_checked(size.bytes()).ok_or(Fault::NoRoom)?;
    dots.fill(0);
    // Clear is only what the file says.
    let (palette, free) = free.split_first_chunk_mut::<{ 4 * COLORS }>().ok_or(Fault::NoRoom)?;
    palette.as_chunks_mut().0.fill([0, 0, 0, 0xff]);
    let row = (usize::from(size.width) * header.bits()).div_ceil(8);
    let (now, free) = free.split_at_mut_checked(row).ok_or(Fault::NoRoom)?;
    let (before, window) = free.split_at_mut_checked(row).ok_or(Fault::NoRoom)?;

    let mut clear = None;
    let left = loop {
        let (length, kind) = next_chunk(bytes).ok_or(Fault::Damaged)?;
        let mut taken = 0;
        let mut inside = bytes.take(length as usize).inspect(|_| taken += 1);
        match &kind {
            b"IDAT" => break length,
            b"PLTE" => palette.as_chunks_mut::<4>().0.iter_mut().for_each(|color| {
                (0..3).zip(&mut inside).for_each(|(at, byte)| color[at] = byte);
            }),
            b"tRNS" if header.kind == Kind::Palette => {
                palette.as_chunks_mut::<4>().0.iter_mut().zip(&mut inside).for_each(|(color, alpha)| color[3] = alpha);
            }
            b"tRNS" => {
                let mut samples = [0; 6];
                samples.iter_mut().zip(&mut inside).for_each(|(place, byte)| *place = byte);
                clear = Some([0, 2, 4].map(|at| u16::from_be_bytes([samples[at], samples[at + 1]])));
            }
            _ => {}
        }
        drop(inside);
        skip(bytes, (length - taken).saturating_add(4));
    };

    before.fill(0);
    let mut rows = Rows { header, clear, palette, dots, now, before, filter: None, at: 0, pass: 0, y: 0, rule };
    rows.settle();
    // Nothing is there but after a reset, and what is not there cannot be deleted.
    _ = bytes.files.delete(ROWS);
    let is_whole = unpack(&mut Body { bytes, left, has_ended: false }, window, &mut rows);
    _ = bytes.files.delete(ROWS);
    Ok((size, is_whole?))
}

/// Says whether all rows were there.
fn unpack(body: &mut Body<'_, '_>, window: &mut [u8], rows: &mut Rows<'_>) -> Result<bool, Fault> {
    let mut stream = Zlib::new();
    let (mut piece, mut old) = ([0; 64], [0; 64]);
    // How many bytes are on the card, when not all of them are in the window until the end.
    let mut kept = (rows.length() > window.len()).then_some(0_u32);
    loop {
        let mut count = 0;
        for (place, byte) in piece.iter_mut().zip(&mut *body) {
            *place = byte;
            count += 1;
        }
        if count == 0 || stream.is_over() {
            return Ok(rows.is_full());
        }
        let mut packed = &piece[..count];
        loop {
            let new = match stream.next(&mut packed, window) {
                Ok([]) => break,
                Ok(new) => new,
                Err(ZlibFault::Damaged) => return Ok(false),
                Err(ZlibFault::NoRoom) => {
                    let (Some((back, count)), Some(kept)) = (stream.wants(window), kept) else {
                        return Err(Fault::NoRoom);
                    };
                    let Some(from) = kept.checked_sub(back as u32) else { return Ok(false) };
                    let old = &mut old[..count.min(64)];
                    if body.bytes.files.read(ROWS, from, old) != Ok(old.len()) {
                        return Err(Fault::NoRoom);
                    }
                    stream.give(old, window);
                    old
                }
            };
            // Without room on the card it opens as long as nothing is copied from there.
            kept = kept.filter(|_| body.bytes.files.add(ROWS, new).is_ok()).map(|kept| kept + new.len() as u32);
            for byte in new {
                if rows.is_full() {
                    return Ok(true);
                }
                if !rows.give(*byte) {
                    return Ok(false);
                }
            }
        }
    }
}

/// Takes the filters off, and draws each row as it is there.
struct Rows<'a> {
    header: Header,
    /// The color that is clear, where that is not in each dot.
    clear: Option<[u16; 3]>,
    palette: &'a [u8; 4 * COLORS],
    dots: &'a mut [u8],
    now: &'a mut [u8],
    before: &'a mut [u8],
    /// Of the row that comes in. Its first byte says it.
    filter: Option<u8>,
    at: usize,
    pass: usize,
    /// The row in this pass.
    y: u16,
    rule: Rule,
}

impl Rows<'_> {
    const fn is_full(&self) -> bool {
        self.pass >= if self.header.is_interlaced { INTERLACED.len() } else { WHOLE.len() }
    }

    /// How many bytes all rows have at most, with their filters.
    fn length(&self) -> usize {
        let Size { width, height } = self.header.size;
        // A row of an interlaced picture ends with a whole byte too, and there are at most twice as many.
        let rows = usize::from(height) * if self.header.is_interlaced { 2 } else { 1 };
        (usize::from(width) * self.header.bits()).div_ceil(8) * usize::from(height) + 2 * rows
    }

    /// How many dots the pass has across, and how many down.
    fn sides(&self) -> [u16; 2] {
        let Size { width, height } = self.header.size;
        let Some(pass) = self.header.passes().get(self.pass) else { return [0; 2] };
        [0, 1].map(|at| [width, height][at].saturating_sub(pass.first[at]).div_ceil(pass.step[at]))
    }

    /// Goes to the next pass that has any dots.
    fn settle(&mut self) {
        while !self.is_full() && (self.sides()[0] == 0 || self.y >= self.sides()[1]) {
            (self.pass, self.y) = (self.pass + 1, 0);
            self.before.fill(0);
        }
    }

    /// Whether there is such a filter.
    fn give(&mut self, byte: u8) -> bool {
        let Some(filter) = self.filter else {
            self.filter = Some(byte);
            return byte <= 4;
        };
        let before = |row: &[u8]| self.at.checked_sub(self.header.bits().div_ceil(8)).map_or(0, |at| row[at]);
        let (left, up, corner) = (before(self.now), self.before[self.at], before(self.before));
        self.now[self.at] = byte.wrapping_add(match filter {
            1 => left,
            2 => up,
            3 => u8::midpoint(left, up),
            4 => {
                let guess = i16::from(left) + i16::from(up) - i16::from(corner);
                let nearest = [left, up, corner].into_iter().min_by_key(|byte| (guess - i16::from(*byte)).abs());
                nearest.unwrap_or(0)
            }
            _ => 0,
        });
        self.at += 1;
        if self.at == (usize::from(self.sides()[0]) * self.header.bits()).div_ceil(8) {
            self.draw();
            self.before[..self.at].copy_from_slice(&self.now[..self.at]);
            (self.filter, self.at, self.y) = (None, 0, self.y + 1);
            self.settle();
        }
        true
    }

    fn draw(&mut self) {
        let Pass { first, step } = &self.header.passes()[self.pass];
        let y = usize::from(first[1] + self.y * step[1]);
        for column in 0..self.sides()[0] {
            if (self.rule)(self.color(column.into())) {
                let x = usize::from(first[0] + column * step[0]);
                self.dots[y * self.header.size.row() + x / 8] |= 1 << (x % 8);
            }
        }
    }

    fn color(&self, column: usize) -> Color {
        let depth = self.header.depth;
        let samples = self.header.bits() / depth;
        let sample = |at: usize| {
            let at = column * samples + at;
            match depth {
                16 => u16::from_be_bytes([self.now[2 * at], self.now[2 * at + 1]]),
                _ => u16::from(self.now[at * depth / 8] >> (8 - depth - at * depth % 8)) & ((1 << depth) - 1),
            }
        };
        // Rounded, so 128 of 65,535 is still black.
        let most = (1 << depth) - 1;
        let short = |sample: u16| ((u32::from(sample) * 255 + most / 2) / most) as u8;
        let is_clear = |own: &[u16]| self.clear.is_some_and(|clear| clear.starts_with(own));
        let alpha = |own: &[u16]| if is_clear(own) { 0 } else { 0xff };
        match self.header.kind {
            Kind::Palette => {
                let at = 4 * usize::from(sample(0));
                let [red, green, blue, alpha] = [0, 1, 2, 3].map(|part| self.palette[at + part]);
                Color { red, green, blue, alpha }
            }
            Kind::Gray | Kind::GrayAndAlpha => {
                let gray = short(sample(0));
                let alpha = if self.header.kind == Kind::Gray { alpha(&[sample(0)]) } else { short(sample(1)) };
                Color { red: gray, green: gray, blue: gray, alpha }
            }
            Kind::Color | Kind::ColorAndAlpha => {
                let own = [0, 1, 2].map(sample);
                let [red, green, blue] = own.map(short);
                let alpha = if self.header.kind == Kind::Color { alpha(&own) } else { short(sample(3)) };
                Color { red, green, blue, alpha }
            }
        }
    }
}
