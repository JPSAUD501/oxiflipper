// SPDX-License-Identifier: GPL-3.0-only

//! A Flipper of which only the flash and the card are there, and that can lose its power at any write.

#![allow(dead_code, reason = "each test uses a part of it")]

use std::collections::{BTreeMap, BTreeSet};

use oxiflipper_bundle::{Parts, image, updater};
use oxiflipper_pretend::{Card, Device as Pretend, run as finish};
use oxiflipper_rescue::{
    Disk, Flash, Journal, LARGEST_UPDATER, NotWritten, Notes, PAGE, PIECES, POINTER, Page, Piece, Program, Seen, Start,
    State, Torn, Vectors, find_updater, start,
};
use oxiflipper_storage::{Fault, Storage};
use oxiflipper_update::{Device, End, Problem, Step, Workspace, run};

/// How a piece of flash is after the power went in the middle of it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cut {
    /// It was not begun.
    Before,
    /// What is there now cannot be read. For an erase, that is all of the page.
    Torn,
    /// An erase that reads as if it was done, or a write that reads as if it was not. Neither holds for sure.
    Weak,
}

/// The flash, with all of the chip's 1 MB, to see that nothing outside of our part changes.
#[derive(Clone)]
pub struct Chip {
    pub bytes: Vec<u8>,
    torn: BTreeSet<usize>,
    pub power: Power,
}

/// What the flash and the card share: after so many writes, of either, it is gone.
#[derive(Clone)]
pub struct Power {
    left: Option<usize>,
    cut: Cut,
    card: Card,
    is_gone: bool,
    pub writes: usize,
}

const START: usize = Page::START as usize;

impl Chip {
    /// All of the flash, with this from its start on. The radio stack is made up, like all of the rest.
    pub fn new(image: &[u8], card: &Card) -> Self {
        let mut bytes: Vec<u8> = (0..1024 * 1024_usize).map(|at| (at * 31 / 8) as u8).collect();
        bytes[..Page::COUNT as usize * PAGE].fill(0xff);
        bytes[..image.len()].copy_from_slice(image);
        let power = Power { left: None, cut: Cut::Before, card: card.clone(), is_gone: false, writes: 0 };
        Self { bytes, torn: BTreeSet::new(), power }
    }

    pub fn cut_after(&mut self, writes: usize, cut: Cut) {
        (self.power.left, self.power.cut) = (Some(writes), cut);
    }

    /// The power is back.
    pub fn restart(&mut self) {
        (self.power.left, self.power.is_gone) = (None, false);
        self.power.card.heal();
    }

    pub fn was_cut(&self) -> bool {
        self.power.is_gone
    }

    pub fn has(&self, image: &[u8]) -> bool {
        self.torn.range(..image.len().div_ceil(8)).next().is_none() && self.bytes.starts_with(image)
    }

    /// Whether the firmware behind the resident part is this one.
    pub fn has_firmware(&self, image: &[u8]) -> bool {
        let from = Page::FIRMWARE as usize * PAGE;
        self.torn.range(from / 8..image.len().div_ceil(8)).next().is_none()
            && self.bytes[from..image.len()] == image[from..]
    }

    fn place(page: Page, piece: usize) -> usize {
        page.address() as usize - START + piece * size_of::<Piece>()
    }
}

impl Power {
    /// True when it goes now.
    fn goes(&mut self) -> Result<bool, NotWritten> {
        if self.is_gone {
            return Err(NotWritten);
        }
        self.writes += 1;
        if let Some(left) = &mut self.left {
            if *left == 0 {
                self.is_gone = true;
                self.card.fail_after(0, Fault::Gone);
                return Ok(true);
            }
            *left -= 1;
        }
        Ok(false)
    }
}

impl Flash for Chip {
    fn end(&self) -> u8 {
        Page::COUNT
    }

    fn read(&mut self, page: Page, from: usize, into: &mut [u8]) -> Result<(), Torn> {
        let at = Self::place(page, 0) + from;
        assert!(from + into.len() <= PAGE, "a read goes past its page");
        if self.torn.range(at / 8..(at + into.len()).div_ceil(8)).next().is_some() {
            return Err(Torn);
        }
        into.copy_from_slice(&self.bytes[at..at + into.len()]);
        Ok(())
    }

    fn erase(&mut self, page: Page) -> Result<(), NotWritten> {
        let at = Self::place(page, 0);
        let pieces = at / 8..at / 8 + PIECES;
        let goes = self.power.goes()?;
        match self.power.cut {
            Cut::Before if goes => return Err(NotWritten),
            Cut::Torn if goes => {
                self.torn.extend(pieces);
                return Err(NotWritten);
            }
            _ => {}
        }
        self.torn.retain(|piece| !pieces.contains(piece));
        self.bytes[at..at + PAGE].fill(0xff);
        if goes { Err(NotWritten) } else { Ok(()) }
    }

    fn write(&mut self, page: Page, piece: usize, bytes: &Piece) -> Result<(), NotWritten> {
        assert!(piece < PIECES, "a write goes past its page");
        let at = Self::place(page, piece);
        let is_erased = self.bytes[at..at + 8] == [0xff; 8] && !self.torn.contains(&(at / 8));
        assert!(is_erased, "page {} is written twice at piece {piece}", page.number());
        if self.power.goes()? {
            if self.power.cut == Cut::Torn {
                self.torn.insert(at / 8);
            }
            return Err(NotWritten);
        }
        self.bytes[at..at + 8].copy_from_slice(bytes);
        Ok(())
    }
}

/// What the device does when it is turned on.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Boot {
    /// The bootloader in the ROM of the chip, for which a computer is needed.
    Rom,
    /// What is at the start of the flash is not ours.
    Another,
    Firmware,
    Updater,
    Recovery,
}

pub struct Flipper {
    pub chip: Chip,
    pub card: Card,
    /// The word that survives a restart, and not a loss of power.
    pub notes: Notes,
    pub is_asked: bool,
    /// What a firmware from before there was `.fupdate` left, to say which package it is.
    pub old_number: Option<u32>,
    /// What the updater said about how far it is.
    pub told: Vec<(Step, u8)>,
}

impl Flipper {
    pub fn new(image: &[u8]) -> Self {
        let card = Pretend::new().card;
        Self {
            chip: Chip::new(image, &card),
            card,
            notes: Notes::default(),
            is_asked: false,
            old_number: None,
            told: Vec::new(),
        }
    }

    /// Copies a package to the card, and leaves the word that it waits.
    pub fn put(&self, name: &str, package: &BTreeMap<String, Vec<u8>>) {
        for (file, bytes) in package {
            self.card.put(&format!("update/{name}/{file}"), bytes);
        }
    }

    pub fn ask(&mut self, name: &str) {
        self.card.put(POINTER, format!("/ext/update/{name}/update.fuf").as_bytes());
        self.is_asked = true;
    }

    /// As `firmware/rescue` does it, with a chip that begins at the start of the flash.
    pub fn boot(&mut self) -> Boot {
        self.chip.restart();
        let mut first = [0; 8];
        let is_empty = self.chip.read(Page::FIRST, 0, &mut first).is_err() || first[..4] == [0xff; 4];
        if is_empty {
            return Boot::Rom;
        }
        if !Program::is_resident_there(&mut self.chip) {
            return Boot::Another;
        }
        let journal = Journal::read(&mut self.chip);
        let firmware = Page::new(Page::FIRMWARE).expect("a page");
        let has_firmware =
            self.chip.read(firmware, 0, &mut first).is_ok() && Vectors::read(&first).fit(firmware.address()..Page::END);
        let mut seen = Seen {
            state: journal.state(),
            has_firmware,
            wants_recovery: false,
            is_asked: self.is_asked,
            notes: self.notes,
            has_no_updater: false,
        };
        self.is_asked = false;
        if start(&seen) == Start::Updater && self.updater(journal.state()).is_none() {
            seen.has_no_updater = true;
        }
        match start(&seen) {
            Start::Firmware => Boot::Firmware,
            Start::Updater => Boot::Updater,
            Start::Recovery => Boot::Recovery,
        }
    }

    /// The updater that the resident part finds on the card.
    pub fn updater(&self, state: &State) -> Option<Vec<u8>> {
        let mut memory = vec![0; LARGEST_UPDATER];
        let mut disk = finish(Disk::mount(self.card.clone())).ok()?;
        let length = finish(find_updater(&mut disk, state, &mut memory)).ok()?;
        memory.truncate(length);
        Some(memory)
    }

    pub fn update(&mut self) -> Result<End, Problem> {
        // The word is taken before the updater starts, so that a failure is not asked for forever.
        self.is_asked = false;
        let mut files = Storage::new(self.card.clone());
        let device = Device { target: 7, end: Page::COUNT, options: [0; 128], radio: None };
        let mut work = Box::new(Workspace::new());
        let myself = updater(&program(9, 300));
        run(&mut files, &mut self.chip, &device, self.old_number, &myself, &mut work, &mut |step, done| {
            self.told.push((step, done))
        })
    }
}

/// Bytes that no other seed gives, and that begin as a program does at this address.
pub fn made_up(seed: u32, address: u32, length: usize) -> Vec<u8> {
    let mut now = seed.wrapping_mul(0x9e37_79b9) | 1;
    let mut bytes: Vec<u8> = std::iter::repeat_with(|| {
        now ^= now << 13;
        now ^= now >> 17;
        now ^= now << 5;
        now as u8
    })
    .take(length)
    .collect();
    bytes[..4].copy_from_slice(&0x2002_0000_u32.to_le_bytes());
    bytes[4..8].copy_from_slice(&(address + 0x101).to_le_bytes());
    bytes
}

pub fn program(seed: u32, length: usize) -> Vec<u8> {
    made_up(seed, 0x2000_0000, length)
}

/// The flash of a device that has our firmware, of so many bytes.
pub fn ours(seed: u32, length: usize) -> Vec<u8> {
    let firmware = made_up(seed, Page::START + Page::FIRMWARE as u32 * PAGE as u32, length);
    // The same resident part in all of them, as an update does not change it.
    image(&made_up(1, Page::START, 20_000), &firmware)
}

/// The flash of a device that has the firmware of someone else.
pub fn theirs(seed: u32, length: usize) -> Vec<u8> {
    made_up(seed, Page::START, length)
}

pub fn resources(files: &[(&str, &str)]) -> Option<BTreeMap<String, Vec<u8>>> {
    Some(files.iter().map(|(name, text)| ((*name).to_owned(), text.as_bytes().to_vec())).collect())
}

/// A package of ours.
pub fn package(image: Option<&[u8]>, files: &[(&str, &str)]) -> Parts {
    Parts {
        info: "Oxiflipper 0.2".to_owned(),
        image: image.map(<[u8]>::to_vec),
        updater: updater(&program(5, 900)),
        resources: if files.is_empty() { None } else { resources(files) },
        news: [None, None],
        pictures: None,
        time: 1_766_620_800,
    }
}

/// A package of someone else, whose own updater must never be started here.
pub fn package_of_another(image: &[u8]) -> Parts {
    Parts {
        info: "mntm-012".to_owned(),
        updater: program(6, 700),
        ..package(Some(image), &[("dolphin/a.txt", "theirs")])
    }
}
