// SPDX-License-Identifier: GPL-3.0-only

//! Pages of flash whose power can go in the middle of anything.

#![allow(dead_code, reason = "each test uses a part of it")]

use std::collections::BTreeSet;

use oxiflipper_kept::{Key, NotWritten, PAGE, Pages, Piece, Store, Torn, Unkept, Writer};

pub const PIECES: usize = PAGE / size_of::<Piece>();

/// How the flash is after the power went in the middle of something.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cut {
    /// It was not begun.
    Before,
    /// What is there cannot be read. For an erase, that is all of the page.
    Torn,
    /// It reads as if nothing was written, but takes no other write. For an erase, it reads as if it was done.
    Hidden,
    /// It reads as if it was done, and at the start after the next one it cannot be read anymore.
    Fading,
}

impl Cut {
    pub const ALL: [Self; 4] = [Self::Before, Self::Torn, Self::Hidden, Self::Fading];
}

/// So many pages of flash.
#[derive(Clone)]
pub struct Flash<const COUNT: usize> {
    pub bytes: Vec<u8>,
    pub torn: BTreeSet<usize>,
    hidden: BTreeSet<usize>,
    pub fading: BTreeSet<usize>,
    /// Places that take no write anymore.
    pub worn: BTreeSet<usize>,
    pub erased: [usize; COUNT],
    /// The power goes after so many of them.
    pub left: Option<usize>,
    pub cut: Cut,
    pub is_gone: bool,
    pub writes: usize,
}

impl<const COUNT: usize> Flash<COUNT> {
    /// With what somebody's program left there.
    pub fn new() -> Self {
        Self {
            bytes: (0..COUNT * PAGE).map(|at| (at * 31 / 8) as u8).collect(),
            torn: BTreeSet::new(),
            hidden: BTreeSet::new(),
            fading: BTreeSet::new(),
            worn: BTreeSet::new(),
            erased: [0; COUNT],
            left: None,
            cut: Cut::Before,
            is_gone: false,
            writes: 0,
        }
    }

    pub fn restart(&mut self) {
        (self.left, self.is_gone) = (None, false);
    }

    /// What read as if it was written, and never was.
    pub fn fade(&mut self) {
        self.torn.append(&mut self.fading);
    }

    /// True when it goes now.
    fn goes(&mut self) -> Result<bool, NotWritten> {
        if self.is_gone {
            return Err(NotWritten);
        }
        self.writes += 1;
        self.is_gone = self.left == Some(0);
        self.left = self.left.map(|left| left.saturating_sub(1));
        Ok(self.is_gone)
    }
}

impl<const COUNT: usize> Pages for Flash<COUNT> {
    const COUNT: usize = COUNT;

    fn read(&self, from: usize, into: &mut [u8]) -> Result<(), Torn> {
        if self.torn.range(from / 8..(from + into.len()).div_ceil(8)).next().is_some() {
            return Err(Torn);
        }
        into.copy_from_slice(&self.bytes[from..from + into.len()]);
        Ok(())
    }
}

impl<const COUNT: usize> Writer for Flash<COUNT> {
    type Pages = Self;

    fn pages(&self) -> &Self {
        self
    }

    fn erase(&mut self, page: usize) -> Result<(), NotWritten> {
        let pieces = page * PIECES..(page + 1) * PIECES;
        let goes = self.goes()?;
        self.erased[page] += 1;
        match self.cut {
            Cut::Before if goes => return Err(NotWritten),
            Cut::Torn if goes => {
                self.torn.extend(pieces);
                return Err(NotWritten);
            }
            _ => {}
        }
        for marks in [&mut self.torn, &mut self.hidden, &mut self.fading] {
            marks.retain(|piece| !pieces.contains(piece));
        }
        self.bytes[pieces.start * 8..pieces.end * 8].fill(0xff);
        if goes {
            self.hidden.extend(pieces);
            return Err(NotWritten);
        }
        Ok(())
    }

    fn write(&mut self, piece: usize, bytes: &Piece) -> Result<(), NotWritten> {
        let place = piece * 8..piece * 8 + 8;
        let is_erased = self.bytes[place.clone()] == [0xff; 8] && !self.torn.contains(&piece);
        assert!(is_erased || self.is_gone, "piece {piece} is written twice");
        if self.goes()? {
            match self.cut {
                Cut::Before => {}
                Cut::Torn => _ = self.torn.insert(piece),
                Cut::Hidden => _ = self.hidden.insert(piece),
                Cut::Fading => {
                    self.bytes[place].copy_from_slice(bytes);
                    self.fading.insert(piece);
                }
            }
            return Err(NotWritten);
        }
        if self.hidden.remove(&piece) || self.worn.contains(&piece) {
            self.torn.insert(piece);
            return Err(NotWritten);
        }
        self.bytes[place].copy_from_slice(bytes);
        Ok(())
    }
}

/// Keeps a value, whose bytes are all there.
pub fn keep(store: &mut Store, flash: &mut impl Writer, key: Key, version: u8, value: &[u8]) -> Result<(), Unkept> {
    let all = [&[version], value].concat();
    store.keep(flash, key, all.len(), &|from, into| {
        into.copy_from_slice(&all[from..from + into.len()]);
        true
    })
}

/// The version and the bytes that are there.
pub fn value(store: &Store, flash: &impl Pages, number: u8) -> Option<(u8, Vec<u8>)> {
    let (value, mut bytes) = (store.find(flash, number)?, Vec::new());
    assert!(store.show(flash, value, &mut |part| bytes.extend(part)), "it was found");
    assert_eq!(value.length(), bytes.len());
    Some((value.version, bytes))
}
