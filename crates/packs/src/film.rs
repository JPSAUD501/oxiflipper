// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_files::Place;

use crate::{Flaw, Size};

/// How the file of a film starts, read back. All of an animation is in that one file: what its `meta.txt` would say, and
/// its pictures behind each other. Which byte is what is in docs/architecture/packs.md.
///
/// Whoever has the file reads the [`Cut`] of a picture at [`Film::place`], and then the picture where that says.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Film {
    upright: Option<Size>,
    pictures: u16,
    text: Cut,
}

/// How the display is held. A film can have each of its pictures twice, drawn for both.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Held {
    /// The size of these pictures is in the text.
    Landscape,
    Portrait,
}

/// Where a part of the file is, and the sum that tells whether it is whole.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Cut {
    pub at: u32,
    pub length: u16,
    pub sum: u16,
}

/// CRC-16 with 0x1021, the highest bit first, from 0xffff on. The bytes can come in pieces of any size.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Sum(u16);

const MARK: [u8; 4] = *b"OXFM";
const VERSION: u8 = 1;
/// The steps name a picture with one byte.
const MOST_PICTURES: u16 = 256;

impl Film {
    /// What the file starts with. The table comes after it: a [`Cut`] for each picture in landscape, and then one for each
    /// in portrait.
    pub const BYTES: usize = 24;

    /// Takes the first [`BYTES`](Self::BYTES) bytes of the file, or as many as there are, and how long the file is.
    pub fn read(start: &[u8], length: u64) -> Result<Self, Flaw> {
        if !start.starts_with(&MARK) {
            return Err(Flaw::OtherKind);
        }
        let start: &[u8; Self::BYTES] = start.first_chunk().ok_or(Flaw::CutShort)?;
        let [_, _, _, _, version, width, height, _, text @ .., l0, l1, l2, l3, p0, p1, s0, s1] = *start;
        if version != VERSION {
            return Err(Flaw::OtherKind);
        }
        if Sum::of(&start[..Self::BYTES - 2]) != u16::from_le_bytes([s0, s1]) {
            return Err(Flaw::Damaged);
        }
        if length < u32::from_le_bytes([l0, l1, l2, l3]).into() {
            return Err(Flaw::CutShort);
        }
        let upright = if (width, height) == (0, 0) { None } else { Some(Size::upright(width, height)?) };
        let film = Self { upright, pictures: u16::from_le_bytes([p0, p1]), text: Cut::of(text) };
        match film.pictures {
            0 => Err(Flaw::Empty),
            // The text is the last of the file, so whoever reads it stops at the end.
            1..=MOST_PICTURES if film.text.at >= film.table_end() && film.text.end() == length => Ok(film),
            _ => Err(Flaw::Damaged),
        }
    }

    /// The bytes that [`Film::read`] takes.
    #[cfg(feature = "make")]
    pub(crate) fn write(&self) -> [u8; Self::BYTES] {
        let (width, height) = self.upright.map_or((0, 0), |size| (size.width(), size.height()));
        let mut start = [0; Self::BYTES];
        start[..4].copy_from_slice(&MARK);
        start[4..7].copy_from_slice(&[VERSION, width, height]);
        start[8..16].copy_from_slice(&self.text.write());
        start[16..20].copy_from_slice(&(self.text.end() as u32).to_le_bytes());
        start[20..22].copy_from_slice(&self.pictures.to_le_bytes());
        let sum = Sum::of(&start[..Self::BYTES - 2]);
        start[Self::BYTES - 2..].copy_from_slice(&sum.to_le_bytes());
        start
    }

    /// With so many pictures each way.
    #[cfg(feature = "make")]
    pub(crate) fn new(pictures: usize, upright: Option<Size>, text: Cut) -> Result<Self, Flaw> {
        let pictures = u16::try_from(pictures).ok().filter(|count| *count <= MOST_PICTURES).ok_or(Flaw::TooLarge)?;
        if pictures == 0 { Err(Flaw::Empty) } else { Ok(Self { upright, pictures, text }) }
    }

    /// How many pictures there are, each way that there are any.
    pub const fn pictures(&self) -> u16 {
        self.pictures
    }

    /// The size of the pictures for a display that is held upright, when it has them.
    pub const fn upright(&self) -> Option<Size> {
        self.upright
    }

    /// Where the text starts. It has all that a `meta.txt` has, and goes on to the end of the file.
    pub const fn text(&self) -> Place {
        Place { offset: self.text.at, line: 1 }
    }

    /// The sum of the text.
    pub const fn text_sum(&self) -> Sum {
        Sum(self.text.sum)
    }

    /// Where the [`Cut`] of a picture is. None when the film does not have that one.
    pub fn place(&self, held: Held, number: u8) -> Option<u64> {
        let number = u16::from(number);
        let before = match held {
            Held::Landscape => 0,
            Held::Portrait => self.upright.map(|_| self.pictures)?,
        };
        (number < self.pictures).then(|| Self::BYTES as u64 + u64::from(before + number) * Cut::BYTES as u64)
    }

    /// Reads the [`Cut::BYTES`] bytes of a [`Film::place`].
    pub fn cut(&self, bytes: &[u8]) -> Result<Cut, Flaw> {
        let cut = Cut::of(*bytes.first_chunk().ok_or(Flaw::CutShort)?);
        let is_inside = cut.at >= self.table_end() && cut.end() <= self.text.at.into();
        // The byte that says whether it is packed, and the dots.
        let is_picture = (1..=1 + Size::MOST_BYTES).contains(&cut.length.into());
        if is_inside && is_picture { Ok(cut) } else { Err(Flaw::Damaged) }
    }

    fn table_end(&self) -> u32 {
        let ways = 1 + u32::from(self.upright.is_some());
        Self::BYTES as u32 + ways * u32::from(self.pictures) * Cut::BYTES as u32
    }
}

impl Cut {
    /// What it takes in the table.
    pub const BYTES: usize = 8;

    fn of([a0, a1, a2, a3, l0, l1, s0, s1]: [u8; Self::BYTES]) -> Self {
        Self {
            at: u32::from_le_bytes([a0, a1, a2, a3]),
            length: u16::from_le_bytes([l0, l1]),
            sum: u16::from_le_bytes([s0, s1]),
        }
    }

    #[cfg(feature = "make")]
    pub(crate) fn write(self) -> [u8; Self::BYTES] {
        let ([a0, a1, a2, a3], [l0, l1], [s0, s1]) =
            (self.at.to_le_bytes(), self.length.to_le_bytes(), self.sum.to_le_bytes());
        [a0, a1, a2, a3, l0, l1, s0, s1]
    }

    fn end(self) -> u64 {
        u64::from(self.at) + u64::from(self.length)
    }

    /// Whether this is the sum of the bytes that were written there.
    pub fn is_whole(self, sum: Sum) -> bool {
        self.sum == sum.0
    }
}

impl Default for Sum {
    fn default() -> Self {
        Self(0xffff)
    }
}

impl Sum {
    pub fn add(&mut self, bytes: &[u8]) {
        for byte in bytes {
            self.0 ^= u16::from(*byte) << 8;
            for _ in 0..8 {
                self.0 = self.0 << 1 ^ if self.0 & 0x8000 != 0 { 0x1021 } else { 0 };
            }
        }
    }

    pub(crate) fn of(bytes: &[u8]) -> u16 {
        let mut sum = Self::default();
        sum.add(bytes);
        sum.0
    }
}
