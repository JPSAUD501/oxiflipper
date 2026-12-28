// SPDX-License-Identifier: GPL-3.0-only

use core::str;

use crate::{Crc, Flash, NotWritten, PAGE, Page, Piece, Text, Torn};

/// Where a package is on the card: the path to its description, without the `/ext` in front.
pub type Path = Text<255>;

/// What was being done to the firmware.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum State {
    /// Nothing. The firmware that is there said that it works, or nobody ever wrote anything down.
    Settled,
    /// The firmware is not whole, or could be not whole.
    Writing(Path),
    /// The firmware is whole. Its files on the card are not in their place yet.
    Files(Path),
    /// All of it is in its place, and the firmware has not said yet that it works.
    Trying(Path),
}

impl State {
    pub fn package(&self) -> Option<&Path> {
        match self {
            Self::Settled => None,
            Self::Writing(path) | Self::Files(path) | Self::Trying(path) => Some(path),
        }
    }
}

/// Keeps a [`State`] in two pages, so that it is the old one or the new one after a loss of power, and never none.
///
/// A page has eight slots, written one after the other. The last piece of a slot has its number and its sum, so a slot
/// counts only once all of it is there, and the newest one counts. A page is erased only when the newest slot is in the
/// other one.
#[derive(Clone, Copy, Debug)]
pub struct Journal {
    state: State,
    /// None is for a journal where nothing was written yet.
    newest: Option<Slot>,
}

#[derive(Clone, Copy, Debug)]
struct Slot {
    place: usize,
    number: u32,
}

const SLOT: usize = 512;
const PER_PAGE: usize = PAGE / SLOT;
const PAGES: usize = (Page::FIRMWARE - Page::RESIDENT) as usize;
const SLOTS: usize = PER_PAGE * PAGES;
const TAIL: usize = SLOT - size_of::<Piece>();
const PATH: usize = 8;
const MARK: &[u8; 4] = b"OXI1";

impl Journal {
    pub fn read(flash: &mut impl Flash) -> Self {
        Self::read_with(&mut |page, from, into| flash.read(page, from, into))
    }

    /// The same for whoever only reads the flash.
    pub fn read_with(read: &mut dyn FnMut(Page, usize, &mut [u8]) -> Result<(), Torn>) -> Self {
        let mut journal = Self { state: State::Settled, newest: None };
        let mut bytes = [0; SLOT];
        for place in 0..SLOTS {
            let Some((page, from)) = Self::at(place) else { break };
            if read(page, from, &mut bytes).is_ok()
                && let Some((number, state)) = parse(&bytes)
                && journal.newest.is_none_or(|newest| number > newest.number)
            {
                journal = Self { state, newest: Some(Slot { place, number }) };
            }
        }
        journal
    }

    pub const fn state(&self) -> &State {
        &self.state
    }

    /// Writes this down, if it is not what is there.
    pub fn note(&mut self, flash: &mut impl Flash, state: State) -> Result<(), NotWritten> {
        if self.state == state && self.newest.is_some() {
            return Ok(());
        }
        let number = self.newest.map_or(1, |newest| newest.number + 1);
        let bytes = write(number, &state);
        let first = self.newest.map_or(0, |newest| (newest.place + 1) % SLOTS);
        // One that was cut before, or that is worn out, is left behind.
        for place in (first..first + SLOTS).map(|place| place % SLOTS) {
            let (page, from) = Self::at(place).ok_or(NotWritten)?;
            if from == 0 {
                if self.newest.is_some_and(|newest| newest.place / PER_PAGE == place / PER_PAGE) {
                    break;
                }
                flash.erase(page)?;
            }
            if (from == 0 || is_blank(flash, page, from)) && put(flash, page, from, &bytes).is_ok() {
                *self = Self { state, newest: Some(Slot { place, number }) };
                return Ok(());
            }
        }
        Err(NotWritten)
    }

    fn at(place: usize) -> Option<(Page, usize)> {
        Some((Page::new(Page::RESIDENT + (place / PER_PAGE) as u8)?, place % PER_PAGE * SLOT))
    }
}

fn is_blank(flash: &mut impl Flash, page: Page, from: usize) -> bool {
    let mut bytes = [0; SLOT];
    flash.read(page, from, &mut bytes).is_ok() && bytes.iter().all(|byte| *byte == 0xff)
}

fn put(flash: &mut impl Flash, page: Page, from: usize, bytes: &[u8; SLOT]) -> Result<(), NotWritten> {
    for (at, piece) in bytes.as_chunks().0.iter().enumerate() {
        flash.write(page, from / size_of::<Piece>() + at, piece)?;
    }
    let mut there = [0; SLOT];
    match flash.read(page, from, &mut there) {
        Ok(()) if there == *bytes => Ok(()),
        _ => Err(NotWritten),
    }
}

fn write(number: u32, state: &State) -> [u8; SLOT] {
    let mut bytes = [0; SLOT];
    bytes[..4].copy_from_slice(MARK);
    bytes[4] = match state {
        State::Settled => 0,
        State::Writing(_) => 1,
        State::Files(_) => 2,
        State::Trying(_) => 3,
    };
    let path = state.package().map_or("", |path| path);
    bytes[5] = path.len() as u8;
    bytes[PATH..PATH + path.len()].copy_from_slice(path.as_bytes());
    bytes[TAIL..TAIL + 4].copy_from_slice(&number.to_le_bytes());
    let sum = Crc::of(&bytes[..TAIL + 4]);
    bytes[TAIL + 4..].copy_from_slice(&sum.to_le_bytes());
    bytes
}

fn parse(bytes: &[u8; SLOT]) -> Option<(u32, State)> {
    let (rest, sum) = bytes.split_last_chunk()?;
    if !bytes.starts_with(MARK) || Crc::of(rest) != u32::from_le_bytes(*sum) {
        return None;
    }
    let path = Path::of(&[str::from_utf8(&bytes[PATH..PATH + usize::from(bytes[5])]).ok()?])?;
    let state = match bytes[4] {
        0 => State::Settled,
        1 => State::Writing(path),
        2 => State::Files(path),
        3 => State::Trying(path),
        _ => return None,
    };
    Some((u32::from_le_bytes(*bytes[TAIL..].first_chunk()?), state))
}
