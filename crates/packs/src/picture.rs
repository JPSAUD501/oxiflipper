// SPDX-License-Identifier: GPL-3.0-only

use crate::Flaw;

/// How one holds the display for a picture that fills it. It is as wide when it lies as it is tall when it stands.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Form {
    /// Up to 128 by 64. All that comes from Momentum has this one.
    #[default]
    Wide,
    /// Up to 64 by 128.
    Upright,
}

/// How many dots a picture has. It is never empty, and never larger than the display.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Size {
    width: u8,
    height: u8,
}

/// An icon that moves, as its `meta` file says.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Moving {
    pub size: Size,
    /// How many pictures it shows in a second. With 0 it stands still.
    pub per_second: u8,
    /// At least one.
    pub pictures: u8,
}

/// A file with several pictures to go through, such as what is shown after an update.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Slides {
    pub size: Size,
    /// At least one.
    pub pictures: u8,
}

/// The pictures of an animation for the display held upright, all in one file.
///
/// It starts with the place of each of the 256 that there can be, in four bytes, or 0. What is at that place is the same as
/// in a file of its own.
#[derive(Clone, Copy, Debug)]
pub struct Together;

/// One bit per dot, dark when it is 1. Each row starts on a byte, and its first dot is the highest bit. In the files it is
/// the lowest.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Picture<'a> {
    pub size: Size,
    pub rows: &'a [u8],
}

/// Reads a picture, plain or packed, in pieces of any size.
///
/// A packed one says again what came up to 256 bytes before, and that is still in the rows. So it needs no other memory.
#[derive(Debug)]
pub struct PictureReader<'b> {
    size: Size,
    rows: &'b mut [u8],
    filled: usize,
    state: State,
}

#[derive(Clone, Copy, Debug)]
enum State {
    Start,
    /// The rest of the header of a packed picture: a byte that means nothing, and its length in two.
    Header {
        have: u8,
        length: u8,
    },
    Plain,
    /// `token` has the last `bits` bits, which do not say anything yet.
    Packed {
        left: u16,
        token: u16,
        bits: u8,
    },
}

// Packed with heatshrink, with a window of 8 bits and a length of 4. The first bit tells one from the other.
const LITERAL_BITS: u8 = 1 + 8;
const COPY_BITS: u8 = 1 + 8 + 4;

impl Form {
    /// The most dots that a picture has, across and down.
    pub const fn most(self) -> (u8, u8) {
        match self {
            Self::Wide => (128, 64),
            Self::Upright => (64, 128),
        }
    }
}

impl Size {
    /// What a picture of the whole display takes.
    pub const MOST_BYTES: usize = 128 * 64 / 8;

    /// What an icon that does not move (`.bmx`) starts with. The picture comes after it.
    pub const OF_ICON: usize = 8;

    pub fn new(width: u32, height: u32) -> Result<Self, Flaw> {
        Self::of(Form::Wide, width, height)
    }

    pub fn of(form: Form, width: u32, height: u32) -> Result<Self, Flaw> {
        let (widest, tallest) = form.most();
        match (width, height) {
            (0, _) | (_, 0) => Err(Flaw::Empty),
            _ if width > widest.into() || height > tallest.into() => Err(Flaw::TooLarge),
            _ => Ok(Self { width: width as u8, height: height as u8 }),
        }
    }

    /// Takes the first [`OF_ICON`](Self::OF_ICON) bytes of the file, or as many as there are.
    pub fn of_icon(start: &[u8]) -> Result<Self, Flaw> {
        let [width, height] = numbers(start)?;
        Self::new(width, height)
    }

    pub const fn width(self) -> u8 {
        self.width
    }

    pub const fn height(self) -> u8 {
        self.height
    }

    const fn stride(self) -> usize {
        self.width.div_ceil(8) as usize
    }

    /// How much memory a picture of this size needs.
    pub const fn bytes(self) -> usize {
        self.stride() * self.height as usize
    }
}

impl Moving {
    /// How long a `meta` file is.
    pub const BYTES: usize = 16;

    pub fn read(meta: &[u8]) -> Result<Self, Flaw> {
        let [width, height, per_second, pictures] = numbers(meta)?;
        let size = Size::new(width, height)?;
        let (Ok(per_second), Ok(pictures)) = (per_second.try_into(), pictures.try_into()) else {
            return Err(Flaw::TooLarge);
        };
        if pictures == 0 { Err(Flaw::Empty) } else { Ok(Self { size, per_second, pictures }) }
    }
}

impl Slides {
    /// What the file starts with. After that there is, for each picture, its length in [`LENGTH`](Self::LENGTH) bytes,
    /// and then the picture.
    pub const BYTES: usize = 8;
    pub const LENGTH: usize = 2;

    pub fn read(start: &[u8]) -> Result<Self, Flaw> {
        let start: &[u8; Self::BYTES] = start.first_chunk().ok_or(Flaw::CutShort)?;
        let [b'h', b'd', b'g', b'r', 0..=1, width, height, pictures] = *start else {
            return Err(Flaw::OtherKind);
        };
        let size = Size::new(width.into(), height.into())?;
        if pictures == 0 { Err(Flaw::Empty) } else { Ok(Self { size, pictures }) }
    }
}

impl Together {
    /// How long a place is.
    pub const PLACE: usize = 4;
    /// How long the places are, and so where the first picture can be.
    pub const PLACES: usize = 256 * Self::PLACE;

    /// Where the place of this picture is.
    pub const fn at(number: u8) -> u64 {
        number as u64 * Self::PLACE as u64
    }

    /// Where the picture itself is, when there is one.
    pub fn place(bytes: &[u8]) -> Option<u64> {
        let place = u32::from_le_bytes(*bytes.first_chunk()?);
        (place as usize >= Self::PLACES).then_some(place.into())
    }
}

/// How many bytes of the file the next picture of a [`Slides`] has.
pub fn slide_length(start: &[u8]) -> Result<u16, Flaw> {
    start.first_chunk().map(|length| u16::from_le_bytes(*length)).ok_or(Flaw::CutShort)
}

impl<'b> PictureReader<'b> {
    /// The rows go to the start of `room`.
    pub fn new(size: Size, room: &'b mut [u8]) -> Result<Self, Flaw> {
        let rows = room.get_mut(..size.bytes()).ok_or(Flaw::TooLarge)?;
        Ok(Self { size, rows, filled: 0, state: State::Start })
    }

    /// Whether it needs more. What a file has after the last dot does not matter, and nobody has to read it.
    pub fn read(&mut self, bytes: &[u8]) -> bool {
        for byte in bytes {
            if self.is_full() {
                break;
            }
            self.take(*byte);
        }
        !self.is_full()
    }

    pub fn finish(self) -> Result<Picture<'b>, Flaw> {
        if self.is_full() { Ok(Picture { size: self.size, rows: self.rows }) } else { Err(Flaw::CutShort) }
    }

    fn is_full(&self) -> bool {
        self.filled == self.rows.len()
    }

    fn take(&mut self, byte: u8) {
        self.state = match self.state {
            State::Start if byte == 0 => State::Plain,
            State::Start => State::Header { have: 0, length: 0 },
            State::Header { have: have @ 0..=1, .. } => State::Header { have: have + 1, length: byte },
            State::Header { length, .. } => {
                State::Packed { left: u16::from_le_bytes([length, byte]), token: 0, bits: 0 }
            }
            State::Plain => {
                self.put(byte.reverse_bits());
                State::Plain
            }
            State::Packed { left: 0, .. } => self.state,
            State::Packed { left, mut token, mut bits } => {
                for at in (0..8).rev() {
                    token = token << 1 | u16::from(byte >> at & 1);
                    bits += 1;
                    let is_literal = token >> (bits - 1) == 1;
                    match (is_literal, bits) {
                        (true, LITERAL_BITS) => self.put((token as u8).reverse_bits()),
                        (false, COPY_BITS) => self.copy(usize::from(token >> 4) + 1, (token & 0xF) + 1),
                        _ => continue,
                    }
                    (token, bits) = (0, 0);
                }
                State::Packed { left: left - 1, token, bits }
            }
        };
    }

    fn put(&mut self, dots: u8) {
        if let Some(place) = self.rows.get_mut(self.filled) {
            *place = dots;
            self.filled += 1;
        }
    }

    /// What comes before the first byte is clear.
    fn copy(&mut self, back: usize, count: u16) {
        for _ in 0..count {
            self.put(self.filled.checked_sub(back).map_or(0, |from| self.rows[from]));
        }
    }
}

impl Picture<'_> {
    /// Outside the picture is clear.
    pub fn is_dark(&self, x: i32, y: i32) -> bool {
        let (Ok(x), Ok(y)) = (u8::try_from(x), u8::try_from(y)) else { return false };
        let byte = usize::from(y) * self.size.stride() + usize::from(x / 8);
        x < self.size.width && y < self.size.height && self.rows[byte] & (0x80 >> (x % 8)) != 0
    }
}

/// The numbers that a file starts with, in four bytes each. A negative one comes out as too large for anything.
fn numbers<const COUNT: usize>(bytes: &[u8]) -> Result<[u32; COUNT], Flaw> {
    let (words, _) = bytes.as_chunks::<4>();
    let words: &[[u8; 4]; COUNT] = words.first_chunk().ok_or(Flaw::CutShort)?;
    Ok(words.map(u32::from_le_bytes))
}
