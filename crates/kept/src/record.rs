// SPDX-License-Identifier: GPL-3.0-only

//! One change as it lies in the flash: a piece with the sum of all the rest, the length, the version and the length of
//! the name, and then the name and the value, with zeros up to the end of the last piece.

use core::array;

use oxiflipper_rescue::{Crc, Piece};

use crate::{
    Bytes, Key, LONGEST_NAME, Pages, Unkept, Writer,
    pages::{PIECE, piece, set},
};

/// The length of a value that somebody took away.
const GONE: u16 = u16::MAX;
pub const LONGEST_VALUE: usize = GONE as usize - 1;

/// What a change takes, with a value of this length.
pub const fn size(name: usize, value: usize) -> usize {
    PIECE + (name + value).next_multiple_of(PIECE)
}

/// One that is there, whole.
#[derive(Clone, Copy)]
pub struct Record {
    at: usize,
    pub size: usize,
    /// `None` is for one that says that the value is gone.
    pub length: Option<usize>,
    pub version: u8,
    name: [u8; LONGEST_NAME],
    name_length: usize,
}

impl Record {
    fn read(pages: &impl Pages, at: usize, end: usize) -> Option<Self> {
        let head = piece(pages, at).ok()?;
        let [a, b, c, d, low, high, version, name_length] = head;
        let length = u16::from_le_bytes([low, high]);
        let length = (length != GONE).then_some(usize::from(length));
        let name_length = usize::from(name_length);
        let size = size(name_length, length.unwrap_or(0));
        if !(1..=LONGEST_NAME).contains(&name_length) || at + size > end {
            return None;
        }
        let mut sum = Crc::new();
        sum.add(&head[4..]);
        let mut bytes = [0; 64];
        for from in (at + PIECE..at + size).step_by(bytes.len()) {
            let count = bytes.len().min(at + size - from);
            pages.read(from, &mut bytes[..count]).ok()?;
            sum.add(&bytes[..count]);
        }
        if sum.sum() != u32::from_le_bytes([a, b, c, d]) {
            return None;
        }
        let mut name = [0; LONGEST_NAME];
        pages.read(at + PIECE, &mut name[..name_length]).ok()?;
        Some(Self { at, size, length, version, name, name_length })
    }

    /// Whether one of this name was here whole and is damaged by now. The first piece came last, so nothing that was cut
    /// has it. A part of the name can be what is damaged.
    fn was_here(pages: &impl Pages, at: usize, end: usize, key: &Key<'_>, version: u8) -> bool {
        let name = key.name().as_bytes();
        let Ok([.., low, high, its_version, name_length]) = piece(pages, at) else { return false };
        let length = usize::from(u16::from_le_bytes([low, high]));
        let is_like_it = usize::from(name_length) == name.len() && its_version == version && length <= key.limit();
        is_like_it
            && at + size(name.len(), length) <= end
            && name
                .chunks(PIECE)
                .zip(1..)
                .all(|(part, number)| piece(pages, at + number * PIECE).map_or(true, |there| there.starts_with(part)))
    }

    pub fn name(&self) -> &[u8] {
        &self.name[..self.name_length]
    }

    /// Where the value starts.
    pub const fn value(&self) -> usize {
        self.at + PIECE + self.name_length
    }
}

/// Goes from one change to the next. What is damaged is passed over, piece by piece, so it takes nothing with it.
#[derive(Clone, Copy)]
pub struct Walk {
    pub at: usize,
    pub end: usize,
}

impl Walk {
    pub fn next(&mut self, pages: &impl Pages) -> Option<Record> {
        while self.at < self.end {
            if let Some(record) = Record::read(pages, self.at, self.end) {
                self.at += record.size;
                return Some(record);
            }
            self.at += PIECE;
        }
        None
    }

    /// Whether the newest one of this name was whole and is not anymore. The first piece has the sum of all of it, so
    /// nothing is lost when the one before it has the same.
    pub fn ends_damaged(mut self, pages: &impl Pages, key: &Key<'_>, version: u8) -> bool {
        let (mut is_damaged, mut last) = (false, None);
        while self.at < self.end {
            let first = piece(pages, self.at).ok();
            if let Some(record) = Record::read(pages, self.at, self.end) {
                if record.name() == key.name().as_bytes() {
                    (is_damaged, last) = (false, first);
                }
                self.at += record.size;
            } else {
                if Record::was_here(pages, self.at, self.end, key, version) {
                    is_damaged = first != last;
                }
                self.at += PIECE;
            }
        }
        is_damaged
    }
}

/// What is to be written.
#[derive(Clone, Copy)]
pub enum Source<'a> {
    New {
        name: &'a [u8],
        version: u8,
        /// `None` takes the value away.
        value: Option<&'a dyn Bytes>,
    },
    /// As it is in another place.
    Copy(&'a Record),
}

impl Source<'_> {
    pub fn name(&self) -> &[u8] {
        match self {
            Self::New { name, .. } => name,
            Self::Copy(record) => record.name(),
        }
    }

    pub const fn is_value(&self) -> bool {
        match self {
            Self::New { value, .. } => value.is_some(),
            Self::Copy(record) => record.length.is_some(),
        }
    }

    pub fn size(&self) -> usize {
        match self {
            Self::New { name, value, .. } => size(name.len(), value.map_or(0, Bytes::length)),
            Self::Copy(record) => record.size,
        }
    }

    /// The first piece comes last, so nothing counts before all of it is there.
    pub async fn write(&self, pages: &mut impl Writer, at: usize) -> Result<(), Unkept> {
        for from in (PIECE..self.size()).step_by(PIECE) {
            let piece = self.body(pages.pages(), from)?;
            set(pages, at + from, &piece).await?;
        }
        let head = self.head(pages.pages())?;
        Ok(set(pages, at, &head).await?)
    }

    fn head(&self, pages: &impl Pages) -> Result<Piece, Unkept> {
        let (name, version, value) = match *self {
            Self::New { name, version, value } => (name, version, value),
            Self::Copy(record) => return Ok(piece(pages, record.at)?),
        };
        let [low, high] = value.map_or(GONE, |value| value.length() as u16).to_le_bytes();
        let rest = [low, high, version, name.len() as u8];
        let mut sum = Crc::new();
        sum.add(&rest);
        for from in (PIECE..self.size()).step_by(PIECE) {
            sum.add(&self.body(pages, from)?);
        }
        let mut head = [0; PIECE];
        head[..4].copy_from_slice(&sum.sum().to_le_bytes());
        head[4..].copy_from_slice(&rest);
        Ok(head)
    }

    /// The piece that starts so many bytes after the first one does.
    fn body(&self, pages: &impl Pages, from: usize) -> Result<Piece, Unkept> {
        let (name, value) = match *self {
            Self::New { name, value, .. } => (name, value),
            Self::Copy(record) => return Ok(piece(pages, record.at + from)?),
        };
        let start = from - PIECE;
        let mut piece: Piece = array::from_fn(|at| name.get(start + at).copied().unwrap_or(0));
        if let Some(value) = value {
            let into = &mut piece[name.len().saturating_sub(start).min(PIECE)..];
            let from = start.saturating_sub(name.len());
            let count = value.length().saturating_sub(from).min(into.len());
            value.read(from, &mut into[..count])?;
        }
        Ok(piece)
    }
}
