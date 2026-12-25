// SPDX-License-Identifier: GPL-3.0-only

//! What a folder has for each file: a few entries of 32 bytes in a row, with the name, the size and the place.

use crate::{
    Error, Stamp,
    blocks::BLOCK,
    names::{SMALL_ENDING, SMALL_NAME, Short, from_code_page},
    shape::{Chain, Shape, long, wide, word},
};

pub(crate) const ENTRY: usize = 32;
pub(crate) type Raw = [u8; ENTRY];

pub(crate) const READ_ONLY: u8 = 0x01;
pub(crate) const HIDDEN: u8 = 0x02;
pub(crate) const SYSTEM: u8 = 0x04;
pub(crate) const LABEL: u8 = 0x08;
pub(crate) const FOLDER: u8 = 0x10;
pub(crate) const ARCHIVE: u8 = 0x20;
/// How FAT marks an entry that only has letters of a long name.
pub(crate) const LONG_NAME: u8 = 0x0f;
/// The first byte of an entry of FAT that is no longer in use.
pub(crate) const ERASED: u8 = 0xe5;
/// The bit that an entry of exFAT in use has.
pub(crate) const IN_USE: u8 = 0x80;
pub(crate) const BITMAP: u8 = 0x81;
pub(crate) const CASES: u8 = 0x82;
pub(crate) const CARD_LABEL: u8 = 0x83;
pub(crate) const FILE: u8 = 0x85;
pub(crate) const STREAM: u8 = 0xc0;
pub(crate) const LETTERS: u8 = 0xc1;

/// Where the letters of a long name are in an entry of FAT.
const PLACES: [u8; 13] = [1, 3, 5, 7, 9, 14, 16, 18, 20, 22, 24, 28, 30];
pub(crate) const PER_LONG: usize = PLACES.len();
/// And how many an entry of exFAT has, from its third byte on.
pub(crate) const PER_LETTERS: usize = 15;

/// The entry at a place of a block.
pub(crate) fn raw(block: &[u8], at: usize) -> Raw {
    core::array::from_fn(|n| block[at + n])
}

/// Entries in a row in a folder. The longest set has 21 of them, which touches three blocks at most.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Span {
    pieces: [Piece; 3],
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Piece {
    pub block: u32,
    pub at: u16,
    pub count: u8,
}

impl Span {
    pub fn push(&mut self, block: u32, at: usize) {
        for piece in &mut self.pieces {
            if piece.count == 0 {
                *piece = Piece { block, at: at as u16, count: 1 };
                return;
            }
            if piece.block == block {
                piece.count += 1;
                return;
            }
        }
    }

    pub fn len(&self) -> usize {
        self.pieces().map(|piece| usize::from(piece.count)).sum()
    }

    pub fn pieces(&self) -> impl DoubleEndedIterator<Item = Piece> + use<> {
        self.pieces.into_iter().filter(|piece| piece.count > 0)
    }

    /// The block of an entry, and its place in it.
    pub fn place(&self, mut number: usize) -> Option<(u32, usize)> {
        for piece in self.pieces() {
            let count = usize::from(piece.count);
            if number < count {
                return Some((piece.block, usize::from(piece.at) + number * ENTRY));
            }
            number -= count;
        }
        None
    }

    pub fn last(&self) -> Option<(u32, usize)> {
        self.place(self.len().checked_sub(1)?)
    }
}

/// A file or folder, as its folder has it. The letters of its name are in [`crate::Storage::name`].
#[derive(Clone, Copy)]
pub(crate) struct Found {
    /// The number of its first entry, to start a list there.
    pub index: u32,
    pub span: Span,
    /// On FAT the one entry that is not the long name, on exFAT the first.
    pub head: Raw,
    /// The second entry of exFAT.
    pub stream: Raw,
    pub letters: u8,
    pub is_exfat: bool,
}

impl Found {
    pub fn attributes(&self) -> u8 {
        if self.is_exfat { self.head[4] } else { self.head[11] }
    }

    pub fn is_folder(&self) -> bool {
        self.attributes() & FOLDER != 0
    }

    pub fn is_read_only(&self) -> bool {
        self.attributes() & READ_ONLY != 0
    }

    pub fn size(&self) -> u64 {
        if self.is_exfat { wide(&self.stream, 24) } else { u64::from(long(&self.head, 28)) }
    }

    /// How much of the size was ever written. The rest reads as zeros.
    pub fn valid(&self) -> u64 {
        if self.is_exfat { wide(&self.stream, 8).min(self.size()) } else { self.size() }
    }

    /// Where it is. The card says that, and it can say anything, so this is where it is checked.
    pub fn chain(&self, shape: &Shape) -> Result<Chain, Error> {
        if !self.is_exfat {
            let chain = Chain::linked(word(&self.head, 26) | (word(&self.head, 20) & 0x0fff) << 16);
            return if chain.first == 0 || shape.has(chain.first) { Ok(chain) } else { Err(Error::Corrupt) };
        }
        if self.size() == 0 {
            return Ok(Chain::NONE);
        }
        let (first, count) = (long(&self.stream, 20), shape.clusters_for(self.size()));
        let solid = self.stream[1] & 0x02 != 0;
        let most = if solid { (shape.clusters + 2).saturating_sub(first) } else { shape.clusters };
        if shape.has(first) && count <= most { Ok(Chain { first, count, solid }) } else { Err(Error::Corrupt) }
    }

    /// What is free once it is gone. When it does not say where it is, that is nothing, and it can still go.
    pub fn leaves(&self, shape: &Shape) -> Chain {
        self.chain(shape).unwrap_or(Chain::NONE)
    }

    pub fn modified(&self) -> Stamp {
        Stamp::unpacked(if self.is_exfat { long(&self.head, 12) } else { long(&self.head, 22) })
    }
}

/// What an entry has for as long as the file keeps its name: the name itself, and when it was made. The rest becomes
/// zeros.
pub(crate) fn lasting(mut entry: Raw, is_exfat: bool) -> Raw {
    // A bit for each byte that stays.
    let stays: u32 = match entry[0] {
        FILE if is_exfat => 0x0010_0f03,
        // The length of the name, and its sum.
        STREAM if is_exfat => 0x39,
        _ if is_exfat || entry[11] & 0x3f == LONG_NAME => u32::MAX,
        _ => 0x0003_f7ff,
    };
    entry.iter_mut().enumerate().filter(|(at, _)| stays >> at & 1 == 0).for_each(|(_, byte)| *byte = 0);
    entry
}

/// The sum that ties the entries of a long name to the short one.
pub(crate) fn short_sum(letters: &[u8]) -> u8 {
    letters[..11].iter().fold(0, |sum: u8, &letter| sum.rotate_right(1).wrapping_add(letter))
}

/// Adds an entry to the sum of a set of exFAT. The sum itself, in the first entry, is left out.
pub(crate) fn set_sum(sum: u16, entry: &Raw, is_first: bool) -> u16 {
    entry
        .iter()
        .enumerate()
        .filter(|&(at, _)| !is_first || !(2..4).contains(&at))
        .fold(sum, |sum, (_, &byte)| sum.rotate_right(1).wrapping_add(u16::from(byte)))
}

/// The letters of a long name that an entry of FAT has.
pub(crate) fn long_letters(entry: &Raw) -> [u16; PER_LONG] {
    PLACES.map(|at| word(entry, usize::from(at)) as u16)
}

/// The name that the short form alone makes. Gives how many letters it has.
pub(crate) fn short_letters(head: &Raw, into: &mut [u16]) -> usize {
    let mut length = 0;
    for (part, small) in [(0..8, SMALL_NAME), (8..11, SMALL_ENDING)] {
        let letters = &head[part.clone()];
        let count = letters.iter().rposition(|&letter| letter != b' ').map_or(0, |last| last + 1);
        if part.start == 8 && count > 0 {
            into[length] = u16::from(b'.');
            length += 1;
        }
        for (at, &letter) in letters[..count].iter().enumerate() {
            // The mark of an erased entry is a letter in some code pages, and this is how it is kept.
            let letter = if at == 0 && part.start == 0 && letter == 0x05 { ERASED } else { letter };
            let letter = if head[12] & small != 0 { letter.to_ascii_lowercase() } else { letter };
            into[length] = from_code_page(letter);
            length += 1;
        }
    }
    length
}

/// The entries that a file is going to have.
pub(crate) struct NewSet<'a> {
    pub name: &'a str,
    /// As in [`Found`].
    pub head: Raw,
    pub stream: Raw,
    pub is_exfat: bool,
    pub count: usize,
}

impl<'a> NewSet<'a> {
    /// For FAT, with a short name that nobody has. For exFAT, with the sum of the name.
    pub fn new(shape: &Shape, name: &'a str, mut head: Raw, mut stream: Raw, short: Short, sum: u16) -> Self {
        let is_exfat = shape.is_exfat();
        let length = name.encode_utf16().count();
        if is_exfat {
            head[0] = FILE;
            head[1] = 1 + length.div_ceil(PER_LETTERS) as u8;
            stream[0] = STREAM;
            stream[3] = length as u8;
            stream[4..6].copy_from_slice(&sum.to_le_bytes());
        } else {
            head[..11].copy_from_slice(&short.letters);
            head[12] = short.small;
        }
        let mut set = Self { name, head, stream, is_exfat, count: Self::needs(shape, name, &short) };
        if is_exfat {
            let sum = (0..set.count).fold(0, |sum, number| set_sum(sum, &set.entry(number), number == 0));
            set.head[2..4].copy_from_slice(&sum.to_le_bytes());
        }
        set
    }

    pub fn needs(shape: &Shape, name: &str, short: &Short) -> usize {
        let length = name.encode_utf16().count();
        match shape.is_exfat() {
            true => 2 + length.div_ceil(PER_LETTERS),
            false if short.whole => 1,
            false => 1 + length.div_ceil(PER_LONG),
        }
    }

    pub fn entry(&self, number: usize) -> Raw {
        let mut entry = [0; ENTRY];
        if self.is_exfat {
            match number {
                0 => return self.head,
                1 => return self.stream,
                _ => {
                    entry[0] = LETTERS;
                    let letters = self.name.encode_utf16().skip((number - 2) * PER_LETTERS);
                    for (pair, letter) in entry[2..].as_chunks_mut().0.iter_mut().zip(letters) {
                        *pair = letter.to_le_bytes();
                    }
                    return entry;
                }
            }
        }
        // The long name comes before the short one, its last part first.
        let parts = self.count - 1;
        if number == parts {
            return self.head;
        }
        let part = parts - number;
        entry[0] = part as u8 | if number == 0 { 0x40 } else { 0 };
        entry[11] = LONG_NAME;
        entry[13] = short_sum(&self.head);
        let mut letters = self.name.encode_utf16().skip((part - 1) * PER_LONG).map(Some).chain([Some(0)]);
        for at in PLACES.map(usize::from) {
            let letter = letters.next().flatten().unwrap_or(0xffff);
            entry[at..at + 2].copy_from_slice(&letter.to_le_bytes());
        }
        entry
    }
}

/// The first byte of an entry once it is no longer in use.
pub(crate) fn asleep(first: u8, is_exfat: bool) -> u8 {
    if is_exfat { first & !IN_USE } else { ERASED }
}

/// How many entries a block has.
pub(crate) const PER_BLOCK: u32 = (BLOCK / ENTRY) as u32;
