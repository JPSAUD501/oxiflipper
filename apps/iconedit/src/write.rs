// SPDX-License-Identifier: GPL-3.0-only

//! What a file holds, and what is typed on a computer, byte by byte. Nothing here is kept: each byte is worked out as it
//! is asked for.

use core::{fmt, iter::once, ops::Range};

use oxiflipper_design::Line;

use crate::{
    album::{Album, Bitmap},
    packed::icon,
};

/// How many bytes of a file go on a line, as it is typed.
const ACROSS: usize = 64;

/// How many digits the number of a frame has, so that the names of all of them are in order.
pub const fn digits(count: u16) -> usize {
    match count {
        0..=9 => 1,
        10..=99 => 2,
        100..=999 => 3,
        1000..=9999 => 4,
        _ => 5,
    }
}

fn text(text: fmt::Arguments<'_>) -> impl Iterator<Item = u8> + use<> {
    let line = Line::from_format(text);
    (0..line.as_str().len()).map(move |at| line.as_str().as_bytes()[at])
}

/// A name as C takes it. After `I_` it may begin with a digit.
fn identifier(name: &str) -> Line {
    let mut line = Line::default();
    for letter in name.chars() {
        line.push(if letter.is_ascii_alphanumeric() { letter } else { '_' });
    }
    line
}

/// One picture of a PNG: one bit for each dot, dark is black and light is clear.
pub fn png(frame: Bitmap<'_>) -> impl Iterator<Item = u8> {
    let (size, row) = (frame.size, frame.size.row());
    let [width, height] = [size.width, size.height].map(|side| u32::from(side).to_be_bytes());
    let header = width.into_iter().chain(height).chain([1, 3, 0, 0, 0]);
    let rows = frame.bytes.chunks_exact(row).flat_map(|row| once(0).chain(row.iter().map(|byte| byte.reverse_bits())));
    // It fits in one block that is not packed: 40 KB for the rows and at most 1 KB for their filters.
    let length = (size.bytes() + usize::from(size.height)) as u16;
    let ([low, high], [not_low, not_high]) = (length.to_le_bytes(), (!length).to_le_bytes());
    let block = [0x78, 0x01, 1, low, high, not_low, not_high].into_iter().chain(Summed::new(rows, Adler::default()));
    b"\x89PNG\r\n\x1a\n"
        .iter()
        .copied()
        .chain(chunk(*b"IHDR", 13, header))
        .chain(chunk(*b"PLTE", 6, [0xff, 0xff, 0xff, 0, 0, 0].into_iter()))
        .chain(chunk(*b"tRNS", 1, once(0)))
        .chain(chunk(*b"IDAT", 7 + u32::from(length) + 4, block))
        .chain(chunk(*b"IEND", 0, [].into_iter()))
}

fn chunk(kind: [u8; 4], length: u32, body: impl Iterator<Item = u8>) -> impl Iterator<Item = u8> {
    length.to_be_bytes().into_iter().chain(Summed::new(kind.into_iter().chain(body), Crc(!0)))
}

pub trait Sum {
    fn add(&mut self, byte: u8);
    fn end(&self) -> u32;
}

pub struct Adler(u32, u32);

impl Default for Adler {
    fn default() -> Self {
        Self(1, 0)
    }
}

impl Sum for Adler {
    fn add(&mut self, byte: u8) {
        self.0 = (self.0 + u32::from(byte)) % 65521;
        self.1 = (self.1 + self.0) % 65521;
    }

    fn end(&self) -> u32 {
        self.1 << 16 | self.0
    }
}

struct Crc(u32);

impl Sum for Crc {
    fn add(&mut self, byte: u8) {
        self.0 ^= u32::from(byte);
        for _ in 0..8 {
            self.0 = self.0 >> 1 ^ if self.0 & 1 == 1 { 0xedb8_8320 } else { 0 };
        }
    }

    fn end(&self) -> u32 {
        !self.0
    }
}

/// The bytes, and then their sum, from its highest byte on.
struct Summed<I, S> {
    bytes: I,
    sum: S,
    given: usize,
}

impl<I: Iterator<Item = u8>, S: Sum> Summed<I, S> {
    fn new(bytes: I, sum: S) -> Self {
        Self { bytes, sum, given: 0 }
    }
}

impl<I: Iterator<Item = u8>, S: Sum> Iterator for Summed<I, S> {
    type Item = u8;

    fn next(&mut self) -> Option<u8> {
        if self.given == 0
            && let Some(byte) = self.bytes.next()
        {
            self.sum.add(byte);
            return Some(byte);
        }
        self.given += 1;
        self.sum.end().to_be_bytes().get(self.given - 1).copied()
    }
}

/// The size, and then the frame as an icon.
pub fn bmx(frame: Bitmap<'_>) -> impl Iterator<Item = u8> {
    let [width, height] = [frame.size.width, frame.size.height].map(|side| u32::from(side).to_le_bytes());
    width.into_iter().chain(height).chain(icon(frame.bytes))
}

pub fn xbm(frame: Bitmap<'_>, name: &str) -> impl Iterator<Item = u8> {
    let name = identifier(name);
    let first = if name.as_str().starts_with(|letter: char| letter.is_ascii_digit()) { "_" } else { "" };
    let (size, name) = (frame.size, name.as_str());
    text(format_args!("#define {first}{name}_width {}\n", size.width))
        .chain(text(format_args!("#define {first}{name}_height {}\n", size.height)))
        .chain(text(format_args!("static unsigned char {first}{name}_bits[] = {{\n")))
        .chain(frame.bytes.iter().enumerate().flat_map(|(at, byte)| {
            let before = if at == 0 { "" } else { ",\n" };
            // As many on a line as the programs that make these files put there.
            let before = if at % 12 == 0 { before } else { "," };
            text(format_args!("{before}0x{byte:02x}"))
        }))
        .chain(text(format_args!(" }};\n")))
}

/// The icon that an app has compiled in. A single frame does not move, so it has no speed.
pub fn code<'a>(album: &'a Album, frames: Range<u16>, name: &str) -> impl Iterator<Item = u8> + use<'a> {
    let (name, size, count) = (identifier(name), album.size(), frames.end - frames.start);
    let (rate, digits) = (if count > 1 { album.rate } else { 0 }, digits(count));
    let [of_frame, of_list] = [name.clone(), name.clone()];
    let name = name.as_str();
    text(format_args!("#include <gui/icon_i.h>\n"))
        .chain((0..count).flat_map(move |at| {
            let bytes = icon(album.frame(frames.start + at).bytes).enumerate().flat_map(|(at, byte)| {
                let before = if at == 0 { "" } else { "," };
                text(format_args!("{before} 0x{byte:02x}"))
            });
            text(format_args!("const uint8_t _I_{}_{at:0digits$}[] = {{", of_frame.as_str()))
                .chain(bytes)
                .chain(text(format_args!("}};\n")))
        }))
        .chain(text(format_args!("const uint8_t* const _I_{name}[] = {{")))
        .chain((0..count).flat_map(move |at| {
            let before = if at == 0 { "" } else { "," };
            text(format_args!("{before}_I_{}_{at:0digits$}", of_list.as_str()))
        }))
        .chain(text(format_args!("}};\nconst Icon I_{name} = {{")))
        .chain(text(format_args!(
            ".width={},.height={},.frame_count={count},.frame_rate={rate},",
            size.width, size.height
        )))
        .chain(text(format_args!(".frames=_I_{name}}};\n")))
}

pub fn number(number: u8) -> impl Iterator<Item = u8> {
    text(format_args!("{number}"))
}

/// A file as it is typed: in hexadecimal digits, with an empty line after them.
pub fn typed(bytes: impl Iterator<Item = u8>) -> impl Iterator<Item = u8> {
    let digit = |half: u8| b"0123456789abcdef"[usize::from(half)];
    let digits = bytes.enumerate().flat_map(move |(at, byte)| {
        let line = (at > 0 && at % ACROSS == 0).then_some(b'\n');
        line.into_iter().chain([digit(byte >> 4), digit(byte & 15)])
    });
    digits.chain(*b"\n\n")
}

/// The name of a file, or of an animation, before what is in it.
pub fn typed_name(name: &str) -> impl Iterator<Item = u8> {
    name.bytes().chain(*b"\n\n")
}
