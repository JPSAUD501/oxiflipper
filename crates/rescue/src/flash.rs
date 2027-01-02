// SPDX-License-Identifier: GPL-3.0-only

use core::ops::{Range, RangeInclusive};

/// How many bytes are erased at once.
pub const PAGE: usize = 4096;
/// What is written at once, and only once after its page was erased.
pub type Piece = [u8; 8];
/// How many pieces a page has.
pub const PIECES: usize = PAGE / size_of::<Piece>();

/// From `firmware/memory.x`.
mod map {
    include!(concat!(env!("OUT_DIR"), "/map.rs"));
}

/// A page of the flash that is ours to write.
///
/// This is the one place where an address becomes something that can be erased or written. The flash goes on for
/// another 164 KB, with the radio stack that comes on the Flipper and the part where ST keeps its keys, and the option
/// bytes and the one-time memory have addresses of their own. There is no `Page` for any of them.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Page(u8);

const _: () = {
    assert!(map::RESIDENT.start == 0 && map::RESIDENT.end == map::JOURNAL.start, "the chip starts the resident part");
    assert!(map::JOURNAL.end == map::FLASH.start && map::FLASH.end == map::THEME.start, "nothing is between them");
    assert!(map::THEME.end == map::STORE.start && map::STORE.end == Page::COUNT, "and these are the last ones");
};

impl Page {
    pub const START: u32 = 0x0800_0000;
    /// Where the radio stack that comes on the Flipper starts. A device can have one that starts before it, so
    /// [`Flash::end`] has the last word.
    pub const END: u32 = 0x080d_7000;
    /// How many there are.
    pub const COUNT: u8 = ((Self::END - Self::START) / PAGE as u32) as u8;
    /// How many the resident part has, from the first on.
    pub const RESIDENT: u8 = map::RESIDENT.end;
    /// The first of the firmware. The journal is between the two.
    pub const FIRMWARE: u8 = map::FLASH.start;
    /// The letters and icons that the person chose. The firmware ends before these, and an update of ours leaves them
    /// and the next ones alone. Another firmware takes them as its own.
    pub const THEME: Range<u8> = map::THEME;
    /// Where the firmware keeps its settings, with `crates/kept`: what has to outlive a restart and an update. These are
    /// the last ones that are ours.
    pub const STORE: Range<u8> = map::STORE;

    pub const FIRST: Self = Self(0);

    pub const fn new(number: u8) -> Option<Self> {
        if number < Self::COUNT { Some(Self(number)) } else { None }
    }

    /// The page that starts at this address.
    pub const fn at(address: u32) -> Option<Self> {
        let Some(offset) = address.checked_sub(Self::START) else { return None };
        if !offset.is_multiple_of(PAGE as u32) || address >= Self::END {
            return None;
        }
        Some(Self((offset / PAGE as u32) as u8))
    }

    /// Those with these numbers, as far as they are ours.
    pub fn span(numbers: Range<u8>) -> impl DoubleEndedIterator<Item = Self> + Clone {
        (numbers.start..numbers.end.min(Self::COUNT)).map(Self)
    }

    pub const fn number(self) -> u8 {
        self.0
    }

    pub const fn address(self) -> u32 {
        Self::START + self.0 as u32 * PAGE as u32
    }

    /// Whether what is here begins as a program does that starts here.
    pub fn has_program(self, flash: &mut impl Flash) -> bool {
        let mut first = [0; 8];
        flash.read(self, 0, &mut first).is_ok() && Vectors::read(&first).fit(self.address()..Self::END)
    }
}

/// What was there cannot be told anymore, because the power went while it was written or erased.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Torn;

/// The chip did not take it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct NotWritten;

/// The flash. Nothing else runs while it is written, so nothing here waits.
pub trait Flash {
    /// The number after the last page that can be written on this device.
    fn end(&self) -> u8;
    fn read(&mut self, page: Page, from: usize, into: &mut [u8]) -> Result<(), Torn>;
    fn erase(&mut self, page: Page) -> Result<(), NotWritten>;
    /// The piece is counted from the start of the page.
    fn write(&mut self, page: Page, piece: usize, bytes: &Piece) -> Result<(), NotWritten>;
}

/// The first two words of a program: where its stack starts, and where it does.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Vectors {
    pub stack: u32,
    pub reset: u32,
}

impl Vectors {
    const MEMORY: RangeInclusive<u32> = 0x2000_0000..=0x2004_0000;

    pub fn read(bytes: &Piece) -> Self {
        let [a, b, c, d, e, f, g, h] = *bytes;
        Self { stack: u32::from_le_bytes([a, b, c, d]), reset: u32::from_le_bytes([e, f, g, h]) }
    }

    /// Whether they can be those of a program that has these addresses.
    pub fn fit(&self, program: Range<u32>) -> bool {
        Self::MEMORY.contains(&self.stack)
            && self.stack.is_multiple_of(4)
            && self.reset & 1 == 1
            && program.contains(&self.reset)
    }
}
