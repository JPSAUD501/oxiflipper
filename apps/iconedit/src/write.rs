// SPDX-License-Identifier: GPL-3.0-only

//! What a file holds, and what is typed on a computer, byte by byte. Nothing here is kept: each piece is worked out as it
//! is asked for.

use core::{
    fmt::{self, Write},
    ops::Range,
};

use oxiflipper_archive::{Squeeze, squeeze};
use oxiflipper_design::Line;
use oxiflipper_hash::{Adler32, Crc32};

use crate::{
    album::{Album, Bitmap},
    store::Format,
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

/// A name as C takes it. After `I_` it may begin with a digit.
fn identifier(name: &str) -> Line {
    let mut line = Line::default();
    for letter in name.chars() {
        line.push(if letter.is_ascii_alphanumeric() { letter } else { '_' });
    }
    line
}

/// As much as is worked out at once: a line of C code with the longest name, or a row of the widest picture.
struct Piece {
    bytes: [u8; Self::MOST],
    count: usize,
    given: usize,
}

impl Piece {
    const MOST: usize = 320;
    /// So much room is enough for one more byte in C code.
    const FOR_ONE: usize = 8;

    fn put(&mut self, bytes: &[u8]) {
        for (place, byte) in self.bytes.iter_mut().skip(self.count).zip(bytes) {
            *place = *byte;
            self.count += 1;
        }
    }

    /// A chunk of a PNG that is there whole.
    fn put_chunk(&mut self, kind: [u8; 4], body: &[u8]) {
        let mut sum = Crc32::new();
        sum.add(&kind);
        sum.add(body);
        self.put(&(body.len() as u32).to_be_bytes());
        self.put(&kind);
        self.put(body);
        self.put(&sum.sum().to_be_bytes());
    }

    fn write_fmt(&mut self, text: fmt::Arguments<'_>) {
        // There is room for the longest line, and nothing else says no.
        _ = fmt::write(self, text);
    }

    const fn has_room(&self) -> bool {
        self.count + Self::FOR_ONE <= Self::MOST
    }
}

impl Write for Piece {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        self.put(text.as_bytes());
        Ok(())
    }
}

/// What comes after the piece that is there.
#[derive(Clone, Copy)]
enum Step {
    /// The name of a picture that is not saved, as a line that C code does not mind.
    Mark(&'static str),
    Head,
    /// Of the frame with this number, from 0, what is before its bytes.
    Frame(u16),
    Bytes(u16),
    /// In C code, the list of the frames, and each of them in it.
    List,
    Listed(u16),
    Icon,
    Sizes,
    Frames,
    Row(u16),
    Tail,
    Over,
}

/// The bytes of a file.
pub struct Made<'a> {
    format: Format,
    album: &'a Album,
    frames: Range<u16>,
    name: Line,
    step: Step,
    piece: Piece,
    /// What is left of the frame that is packed.
    packed: Squeeze<'a>,
    /// How many of its bytes came until now.
    count: usize,
    sums: (Adler32, Crc32),
}

/// One picture, or in C code any number of them. A PNG has one bit for each dot, where dark is black and light is clear.
pub fn made<'a>(format: Format, album: &'a Album, frames: Range<u16>, name: &str) -> Made<'a> {
    Made {
        format,
        album,
        frames,
        name: Line::from_format(format_args!("{name}")),
        step: Step::Head,
        piece: Piece { bytes: [0; Piece::MOST], count: 0, given: 0 },
        packed: squeeze(&[]),
        count: 0,
        sums: (Adler32::new(), Crc32::new()),
    }
}

impl<'a> Made<'a> {
    /// With the name in a line before it.
    pub fn marked(mut self, mark: &'static str) -> Self {
        self.step = Step::Mark(mark);
        self
    }

    fn frame(&self, at: u16) -> Bitmap<'a> {
        self.album.frame(self.frames.start + at)
    }

    /// Works out the next piece.
    fn go_on(&mut self) {
        (self.piece.count, self.piece.given) = (0, 0);
        match (self.format, self.step) {
            (_, Step::Mark(mark)) => {
                self.step = Step::Head;
                writeln!(self.piece, "{mark}{}", self.name.as_str());
            }
            (Format::Png, _) => self.png(),
            (Format::C, _) => self.code(),
            (Format::Xbm, _) => self.xbm(),
            (Format::Bmx, _) => self.bmx(),
        }
    }

    fn png(&mut self) {
        let frame = self.frame(0);
        let (size, piece, sums) = (frame.size, &mut self.piece, &mut self.sums);
        self.step = match self.step {
            Step::Head => {
                let mut header = [0, 0, 0, 0, 0, 0, 0, 0, 1, 3, 0, 0, 0];
                header[..4].copy_from_slice(&u32::from(size.width).to_be_bytes());
                header[4..8].copy_from_slice(&u32::from(size.height).to_be_bytes());
                piece.put(b"\x89PNG\r\n\x1a\n");
                piece.put_chunk(*b"IHDR", &header);
                piece.put_chunk(*b"PLTE", &[0xff, 0xff, 0xff, 0, 0, 0]);
                piece.put_chunk(*b"tRNS", &[0]);
                // It fits in one block that is not packed: what an album holds, and at most 1 KB for the filters of the rows.
                let length = (size.bytes() + usize::from(size.height)) as u16;
                piece.put(&(7 + u32::from(length) + 4).to_be_bytes());
                let from = piece.count;
                piece.put(b"IDAT\x78\x01\x01");
                piece.put(&length.to_le_bytes());
                piece.put(&(!length).to_le_bytes());
                sums.1.add(&piece.bytes[from..piece.count]);
                Step::Row(0)
            }
            Step::Row(row) if row < size.height => {
                piece.put(&[0]);
                for byte in &frame.bytes[usize::from(row) * size.row()..][..size.row()] {
                    piece.put(&[byte.reverse_bits()]);
                }
                sums.0.add(&piece.bytes[..piece.count]);
                sums.1.add(&piece.bytes[..piece.count]);
                Step::Row(row + 1)
            }
            Step::Row(_) => {
                let sum = sums.0.sum().to_be_bytes();
                sums.1.add(&sum);
                piece.put(&sum);
                piece.put(&sums.1.sum().to_be_bytes());
                piece.put_chunk(*b"IEND", &[]);
                Step::Tail
            }
            _ => Step::Over,
        };
    }

    /// The size, and then the frame as an icon.
    fn bmx(&mut self) {
        let frame = self.frame(0);
        if let Step::Head = self.step {
            self.piece.put(&u32::from(frame.size.width).to_le_bytes());
            self.piece.put(&u32::from(frame.size.height).to_le_bytes());
            (self.packed, self.step) = (squeeze(frame.bytes), Step::Bytes(0));
        }
        while self.piece.has_room()
            && let Some(byte) = self.packed.next()
        {
            self.piece.put(&[byte]);
        }
        if self.piece.count == 0 {
            self.step = Step::Over;
        }
    }

    fn xbm(&mut self) {
        let (frame, piece) = (self.frame(0), &mut self.piece);
        let first = if self.name.as_str().starts_with(|letter: char| letter.is_ascii_digit()) { "_" } else { "" };
        match self.step {
            Step::Head => {
                self.name = identifier(self.name.as_str());
                self.step = Step::Sizes;
                writeln!(piece, "#define {first}{}_width {}", self.name.as_str(), frame.size.width);
            }
            Step::Sizes => {
                self.step = Step::List;
                writeln!(piece, "#define {first}{}_height {}", self.name.as_str(), frame.size.height);
            }
            Step::List => {
                self.step = Step::Bytes(0);
                writeln!(piece, "static unsigned char {first}{}_bits[] = {{", self.name.as_str());
            }
            Step::Bytes(_) => {
                while piece.has_room() {
                    let Some(byte) = frame.bytes.get(self.count) else {
                        self.step = Step::Tail;
                        writeln!(piece, " }};");
                        break;
                    };
                    // As many on a line as the programs that make these files put there.
                    let before = match self.count {
                        0 => "",
                        count if count.is_multiple_of(12) => ",\n",
                        _ => ",",
                    };
                    write!(piece, "{before}0x{byte:02x}");
                    self.count += 1;
                }
            }
            _ => self.step = Step::Over,
        }
    }

    /// The icon that an app has compiled in. A single frame does not move, so it has no speed.
    fn code(&mut self) {
        let size = self.album.size();
        let count = self.frames.end - self.frames.start;
        let digits = digits(count);
        let after = |at, step: fn(u16) -> Step, then| if at < count { step(at) } else { then };
        match self.step {
            Step::Head => {
                self.name = identifier(self.name.as_str());
                self.step = Step::Frame(0);
                writeln!(self.piece, "#include <gui/icon_i.h>");
            }
            Step::Frame(at) => {
                (self.packed, self.count, self.step) = (squeeze(self.frame(at).bytes), 0, Step::Bytes(at));
                write!(self.piece, "const uint8_t _I_{}_{at:0digits$}[] = {{", self.name.as_str());
            }
            Step::Bytes(at) => {
                while self.piece.has_room() {
                    let Some(byte) = self.packed.next() else {
                        self.step = after(at + 1, Step::Frame, Step::List);
                        writeln!(self.piece, "}};");
                        break;
                    };
                    write!(self.piece, "{} 0x{byte:02x}", if self.count == 0 { "" } else { "," });
                    self.count += 1;
                }
            }
            Step::List => {
                self.step = Step::Listed(0);
                write!(self.piece, "const uint8_t* const _I_{}[] = {{", self.name.as_str());
            }
            Step::Listed(at) => {
                self.step = after(at + 1, Step::Listed, Step::Icon);
                write!(self.piece, "{}_I_{}_{at:0digits$}", if at == 0 { "" } else { "," }, self.name.as_str());
            }
            Step::Icon => {
                self.step = Step::Sizes;
                write!(self.piece, "}};\nconst Icon I_{} = {{", self.name.as_str());
            }
            Step::Sizes => {
                self.step = Step::Frames;
                let rate = if count > 1 { self.album.rate } else { 0 };
                write!(self.piece, ".width={},.height={},", size.width, size.height);
                write!(self.piece, ".frame_count={count},.frame_rate={rate},");
            }
            Step::Frames => {
                self.step = Step::Tail;
                writeln!(self.piece, ".frames=_I_{}}};", self.name.as_str());
            }
            _ => self.step = Step::Over,
        }
    }
}

impl Iterator for Made<'_> {
    type Item = u8;

    fn next(&mut self) -> Option<u8> {
        while self.piece.given == self.piece.count {
            if let Step::Over = self.step {
                return None;
            }
            self.go_on();
        }
        self.piece.given += 1;
        Some(self.piece.bytes[self.piece.given - 1])
    }
}

/// Gives a file as it is typed: in hexadecimal digits, with an empty line after them.
pub fn type_bytes(bytes: Made<'_>, give: &mut dyn FnMut(char) -> bool) -> bool {
    let digit = |half: u8| char::from(b"0123456789abcdef"[usize::from(half)]);
    for (at, byte) in bytes.enumerate() {
        let is_new = at > 0 && at % ACROSS == 0;
        if is_new && !give('\n') || !give(digit(byte >> 4)) || !give(digit(byte & 15)) {
            return false;
        }
    }
    give('\n') && give('\n')
}
