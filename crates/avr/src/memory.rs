// SPDX-License-Identifier: GPL-3.0-only

use core::mem::replace;
use core::ops::Range;

use crate::instruction::{self, Batch, answer};
use crate::{Chip, Fault, Memory, Signature, Step};

/// The most bytes that one [`Write`] or [`Verify`] takes.
pub const LONGEST_WRITE: usize = 256;

/// In milliseconds. New chips take less than 5 to write and old ones up to 20. The ATmega103 is the slowest, with 56 for a
/// page, all of it from the `avrdude.conf` of avrdude.
const PATIENCE: u8 = 60;
/// For what cannot be told apart from a chip that is still writing.
const LONG_ENOUGH: u8 = 20;

/// Where a memory is, and how to get there.
#[derive(Clone, Copy, Debug)]
struct Place {
    memory: Memory,
    start: u32,
    has_segments: bool,
    /// The segment that the chip was told last.
    segment: Option<u8>,
}

/// Reads a piece of a memory. It comes as [`Step::Content`], in pieces that end at every 32 bytes.
#[derive(Clone, Debug)]
pub struct Read {
    place: Place,
    at: u32,
    end: u32,
    signature: Option<Signature>,
    next: Reading,
    is_asked: bool,
    batch: Batch,
    content: [u8; Batch::MOST],
    result: Result<(), Fault>,
}

#[derive(Clone, Copy, Debug)]
enum Reading {
    Segment(u8),
    Read,
    Give,
    Identify,
    Over,
}

/// Writes up to [`LONGEST_WRITE`] bytes, and sees that the chip took each page. It looks at one byte of it, and
/// [`Verify`] looks at all of them.
#[derive(Clone, Debug)]
pub struct Write {
    place: Place,
    page: Option<u16>,
    at: u32,
    /// Two more, because the flash is written in whole words.
    bytes: [u8; LONGEST_WRITE + 2],
    count: usize,
    /// What is written now. All before it is done.
    now: Range<usize>,
    /// How much of that the chip has, but not yet in its flash.
    loaded: usize,
    waited: u8,
    next: Writing,
    is_asked: bool,
    batch: Batch,
    result: Result<(), Fault>,
}

#[derive(Clone, Copy, Debug)]
enum Writing {
    Segment(u8),
    /// Whether the EEPROM already has what it should. It wears out.
    Compare,
    Load,
    Commit,
    Rest(u8),
    Check,
    Over,
}

/// Compares up to [`LONGEST_WRITE`] bytes with those in the chip, and ends at the first that differs.
#[derive(Clone, Debug)]
pub struct Verify {
    read: Read,
    at: u32,
    bytes: [u8; LONGEST_WRITE],
    different: Option<u32>,
}

impl Place {
    const fn of(chip: &Chip, memory: Memory) -> Self {
        let start = match memory {
            Memory::Flash => chip.flash_start,
            Memory::Eeprom => 0,
        };
        let has_segments = matches!(memory, Memory::Flash) && chip.has_segments();
        Self { memory, start, has_segments, segment: None }
    }

    /// For a computer that says itself in which segment it is.
    const fn plain(memory: Memory) -> Self {
        Self { memory, start: 0, has_segments: false, segment: None }
    }

    /// The segment that has to be told before this byte is reached.
    fn segment_for(&self, at: u32) -> Option<u8> {
        let segment = ((self.start + at) >> 17) as u8;
        (self.has_segments && self.segment != Some(segment)).then_some(segment)
    }
}

impl Read {
    /// What is past the end of the memory is left out. At the end it looks whether the chip is still the same one.
    pub fn new(chip: &Chip, memory: Memory, range: Range<u32>) -> Self {
        let end = range.end.min(chip.size(memory));
        Self::start(Place::of(chip, memory), range.start.min(end)..end, Some(chip.signature))
    }

    pub(crate) fn plain(memory: Memory, range: Range<u32>) -> Self {
        Self::start(Place::plain(memory), range, None)
    }

    fn start(place: Place, range: Range<u32>, signature: Option<Signature>) -> Self {
        let mut read = Self {
            place,
            at: range.start,
            end: range.end,
            signature,
            next: Reading::Over,
            is_asked: false,
            batch: Batch::new(),
            content: [0; Batch::MOST],
            result: Ok(()),
        };
        read.next = read.go_on();
        read
    }

    /// The address up to which all is read.
    pub const fn at(&self) -> u32 {
        self.at
    }

    pub fn step(&mut self, heard: &[u8]) -> Step<'_, Result<(), Fault>> {
        self.hear(heard);
        self.ask()
    }

    pub(crate) fn ask(&self) -> Step<'_, Result<(), Fault>> {
        match self.next {
            Reading::Segment(_) | Reading::Read | Reading::Identify => Step::Exchange(self.batch.bytes()),
            Reading::Give => Step::Content { at: self.at, bytes: &self.content[..self.count()] },
            Reading::Over => Step::Done(self.result),
        }
    }

    pub(crate) fn hear(&mut self, heard: &[u8]) {
        if !replace(&mut self.is_asked, true) {
            return;
        }
        self.next = match self.next {
            Reading::Segment(segment) => {
                self.place.segment = Some(segment);
                self.go_on()
            }
            Reading::Read => {
                for (at, byte) in self.content.iter_mut().enumerate() {
                    *byte = answer(heard, at);
                }
                Reading::Give
            }
            Reading::Give => {
                self.at += self.count() as u32;
                self.go_on()
            }
            Reading::Identify => {
                let signature = Signature([0, 1, 2].map(|at| answer(heard, at)));
                if self.signature != Some(signature) {
                    self.result = Err(Fault::OtherChip(signature));
                }
                Reading::Over
            }
            Reading::Over => Reading::Over,
        };
    }

    fn go_on(&mut self) -> Reading {
        if self.at == self.end {
            if self.signature.is_none() {
                return Reading::Over;
            }
            self.batch.fill([0, 1, 2].map(instruction::signature));
            return Reading::Identify;
        }
        if let Some(segment) = self.place.segment_for(self.at) {
            self.batch.fill([instruction::segment(segment)]);
            return Reading::Segment(segment);
        }
        let Place { memory, start, .. } = self.place;
        let end = self.at + self.count() as u32;
        self.batch.fill((self.at..end).map(|at| instruction::read(memory, start + at)));
        Reading::Read
    }

    fn count(&self) -> usize {
        let most = Batch::MOST as u32;
        (most - self.at % most).min(self.end - self.at) as usize
    }
}

impl Verify {
    /// None when it is too much at once, or goes past the end of the memory.
    pub fn new(chip: &Chip, memory: Memory, at: u32, bytes: &[u8]) -> Option<Self> {
        let end = at.checked_add(u32::try_from(bytes.len()).ok()?)?;
        if end > chip.size(memory) {
            return None;
        }
        let mut wanted = [0; LONGEST_WRITE];
        wanted.get_mut(..bytes.len())?.copy_from_slice(bytes);
        Some(Self { read: Read::new(chip, memory, at..end), at, bytes: wanted, different: None })
    }

    pub fn step(&mut self, heard: &[u8]) -> Step<'_, Result<(), Fault>> {
        if self.different.is_none() {
            self.read.hear(heard);
            if let Step::Content { at, bytes } = self.read.ask() {
                let wanted = &self.bytes[(at - self.at) as usize..];
                let same = bytes.iter().zip(wanted).take_while(|(found, wanted)| found == wanted).count();
                self.different = (same < bytes.len()).then_some(at + same as u32);
                self.read.hear(&[]);
            }
        }
        match self.different {
            Some(at) => Step::Done(Err(Fault::Unwritten(at))),
            None => self.read.ask(),
        }
    }
}

impl Write {
    /// None when it is too much at once, or goes past the end of the memory.
    ///
    /// Flash is written where it was erased, and nowhere else. Bytes that stay FF take no time.
    pub fn new(chip: &Chip, memory: Memory, at: u32, bytes: &[u8]) -> Option<Self> {
        let end = at.checked_add(u32::try_from(bytes.len()).ok()?)?;
        if end > chip.size(memory) {
            return None;
        }
        Self::start(Place::of(chip, memory), chip.page, at, bytes)
    }

    pub(crate) fn plain(memory: Memory, page: Option<u16>, at: u32, bytes: &[u8]) -> Option<Self> {
        Self::start(Place::plain(memory), page, at, bytes)
    }

    fn start(place: Place, page: Option<u16>, at: u32, new: &[u8]) -> Option<Self> {
        if new.len() > LONGEST_WRITE {
            return None;
        }
        // Half a word goes with an FF, which changes nothing.
        let (before, after) = match place.memory {
            Memory::Flash => (at as usize & 1, (at as usize + new.len()) & 1),
            Memory::Eeprom => (0, 0),
        };
        let mut bytes = [0xFF; LONGEST_WRITE + 2];
        bytes[before..before + new.len()].copy_from_slice(new);
        let mut write = Self {
            place,
            page: page.filter(|page| *page > 1 && place.memory == Memory::Flash),
            at: at - before as u32,
            bytes,
            count: if new.is_empty() { 0 } else { before + new.len() + after },
            now: 0..0,
            loaded: 0,
            waited: 0,
            next: Writing::Over,
            is_asked: false,
            batch: Batch::new(),
            result: Ok(()),
        };
        write.next = write.go_on();
        Some(write)
    }

    pub fn step(&mut self, heard: &[u8]) -> Step<'_, Result<(), Fault>> {
        self.hear(heard);
        self.ask()
    }

    pub(crate) fn ask(&self) -> Step<'_, Result<(), Fault>> {
        match self.next {
            Writing::Rest(milliseconds) => Step::Wait(milliseconds.into()),
            Writing::Over => Step::Done(self.result),
            _ => Step::Exchange(self.batch.bytes()),
        }
    }

    pub(crate) fn hear(&mut self, heard: &[u8]) {
        if !replace(&mut self.is_asked, true) {
            return;
        }
        self.next = match self.next {
            Writing::Segment(segment) => {
                self.place.segment = Some(segment);
                self.begin()
            }
            Writing::Compare if answer(heard, 0) == self.bytes[self.now.start] => self.go_on(),
            Writing::Compare => self.load(),
            Writing::Load => {
                self.loaded += Batch::MOST.min(self.now.end - self.loaded);
                if self.loaded < self.now.end {
                    self.load()
                } else if self.page.is_some() {
                    self.batch.fill([instruction::commit(self.address(self.now.start))]);
                    Writing::Commit
                } else {
                    self.rest(self.first_wait())
                }
            }
            Writing::Commit => self.rest(1),
            Writing::Rest(_) => {
                self.batch.fill([instruction::read(self.place.memory, self.address(self.sample()))]);
                Writing::Check
            }
            Writing::Check if answer(heard, 0) == self.bytes[self.sample()] => self.go_on(),
            Writing::Check if self.waited < PATIENCE => self.rest(1),
            Writing::Check => {
                self.result = Err(Fault::Unwritten(self.at + self.sample() as u32));
                Writing::Over
            }
            Writing::Over => Writing::Over,
        };
    }

    /// The next piece that is written at once, if there is one.
    fn go_on(&mut self) -> Writing {
        loop {
            let from = self.now.end;
            if from >= self.count {
                return Writing::Over;
            }
            let count = match self.page {
                Some(page) => page as usize - self.address(from) as usize % page as usize,
                None => 1,
            };
            self.now = from..(from + count).min(self.count);
            // Nothing can be told from FF in the flash, and nothing has to be done for it.
            let is_there = self.place.memory == Memory::Flash && self.bytes[self.now.clone()].iter().all(is_blank);
            if !is_there {
                break;
            }
        }
        match self.place.segment_for(self.at + self.now.start as u32) {
            Some(segment) => {
                self.batch.fill([instruction::segment(segment)]);
                Writing::Segment(segment)
            }
            None => self.begin(),
        }
    }

    fn begin(&mut self) -> Writing {
        self.loaded = self.now.start;
        self.waited = 0;
        match self.place.memory {
            Memory::Flash => self.load(),
            Memory::Eeprom => {
                self.batch.fill([instruction::read(Memory::Eeprom, self.address(self.now.start))]);
                Writing::Compare
            }
        }
    }

    fn load(&mut self) -> Writing {
        let (memory, first) = (self.place.memory, self.address(self.loaded));
        let bytes = self.bytes[self.loaded..self.now.end].iter();
        self.batch.fill((first..).zip(bytes).map(|(at, value)| instruction::write(memory, at, *value)));
        Writing::Load
    }

    fn rest(&mut self, milliseconds: u8) -> Writing {
        self.waited += milliseconds;
        Writing::Rest(milliseconds)
    }

    /// While it writes a byte, a chip gives one of these when it is read, or the opposite of the highest bit.
    fn first_wait(&self) -> u8 {
        match self.bytes[self.now.start] {
            0x00 | 0x7F | 0x80 | 0xFF => LONG_ENOUGH,
            _ => 1,
        }
    }

    /// The byte that says whether the piece is written. A page that is not reads as FF everywhere.
    fn sample(&self) -> usize {
        let piece = &self.bytes[self.now.clone()];
        self.now.start + piece.iter().position(|byte| !is_blank(byte)).unwrap_or(0)
    }

    const fn address(&self, at: usize) -> u32 {
        self.place.start + self.at + at as u32
    }
}

const fn is_blank(byte: &u8) -> bool {
    *byte == 0xFF
}
