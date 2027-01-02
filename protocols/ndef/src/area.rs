// SPDX-License-Identifier: GPL-3.0-only

use core::iter;

use crate::{Memory, Record, bytes};

/// The first byte of what says that a tag is for NDEF.
const MAGIC: u8 = 0xE1;
/// What a MIFARE Classic has in its directory for a sector with NDEF, as it lies in the memory.
const IN_DIRECTORY: [u8; 2] = [0x03, 0xE1];

/// Where a card has its messages, and how to get at the bytes there.
#[derive(Clone, Copy)]
pub struct Area<'m> {
    memory: &'m dyn Memory,
    layout: Layout,
    /// Of the bytes of the area itself.
    end: usize,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Layout {
    /// Side by side from here on, with a mark before each message.
    Marked(usize),
    /// The data blocks of these sectors of a MIFARE Classic, a bit for each, in the same way.
    Sectors(u64),
    /// One message and nothing else, from here on.
    One(usize),
}

/// A part of an [`Area`] that has one message in it.
#[derive(Clone, Copy)]
pub struct Message<'m> {
    area: Area<'m>,
    start: usize,
    end: usize,
}

impl<'m> Area<'m> {
    /// Of an Ultralight or an NTAG, by its pages of 4 bytes. None is a tag that is not made for NDEF.
    pub fn type_2(memory: &'m dyn Memory) -> Option<Self> {
        let [magic, _, size] = bytes(memory, 12)?;
        (magic == MAGIC).then_some(Self { memory, layout: Layout::Marked(16), end: usize::from(size) * 8 })
    }

    /// Of a card of ISO15693, by its blocks of any size.
    pub fn type_5(memory: &'m dyn Memory) -> Option<Self> {
        let [magic, _, size, _] = bytes(memory, 0)?;
        // E2 is one whose blocks have numbers of two bytes.
        if !matches!(magic, MAGIC | 0xE2) {
            return None;
        }
        // A large card has no room for its size in one byte, and says it in the second half of a longer start.
        let (start, size) = match size {
            0 => (8, u16::from_be_bytes(bytes(memory, 6)?)),
            size => (4, size.into()),
        };
        Some(Self { memory, layout: Layout::Marked(start), end: usize::from(size) * 8 })
    }

    /// Of a FeliCa, by its blocks of 16 bytes from the first one on. This is Type 3.
    pub fn type_3(memory: &'m dyn Memory) -> Option<Self> {
        let start: [u8; 16] = bytes(memory, 0)?;
        let [version, .., high, middle, low, sum_high, sum_low] = start;
        let sum = start[..14].iter().map(|byte| u16::from(*byte)).sum::<u16>();
        let end = u32::from_be_bytes([0, high, middle, low]) as usize;
        let is_right = matches!(version >> 4, 1..=2) && sum == u16::from_be_bytes([sum_high, sum_low]);
        is_right.then_some(Self { memory, layout: Layout::One(16), end })
    }

    /// The file of a Type 4 Tag, without the length in front.
    pub fn type_4(memory: &'m dyn Memory, length: usize) -> Self {
        Self { memory, layout: Layout::One(0), end: length }
    }

    /// Of a MIFARE Classic, by its blocks of 16 bytes, those with the keys too. Its directory says which sectors.
    pub fn classic(memory: &'m dyn Memory) -> Option<Self> {
        let mut sectors = 0;
        let mut end = 0;
        // Sector 16 of a large card has the second half of the directory.
        for sector in (1..16).chain(17..40) {
            let entry = if sector < 16 { 16 + 2 * sector } else { 64 * 16 + 2 * (sector - 16) };
            if bytes(memory, entry) == Some(IN_DIRECTORY) {
                sectors |= 1 << sector;
                end += data_in(sector);
            }
        }
        (sectors != 0).then_some(Self { memory, layout: Layout::Sectors(sectors), end })
    }

    /// How many bytes it has, with the marks around each message.
    pub fn room(&self) -> usize {
        self.end
    }

    /// Where a byte of the area is in the memory of the card.
    pub fn address(&self, at: usize) -> Option<usize> {
        if at >= self.end {
            return None;
        }
        match self.layout {
            Layout::Marked(start) | Layout::One(start) => Some(start + at),
            Layout::Sectors(sectors) => {
                let mut before = 0;
                let sector = (0..40).filter(|sector| sectors >> sector & 1 != 0).find(|sector| {
                    let is_here = at < before + data_in(*sector);
                    before += if is_here { 0 } else { data_in(*sector) };
                    is_here
                })?;
                let first = if sector < 32 { sector * 4 } else { 128 + (sector - 32) * 16 };
                Some(first * 16 + at - before)
            }
        }
    }

    fn byte(&self, at: usize) -> Option<u8> {
        self.memory.byte(self.address(at)?)
    }

    /// Where a new message goes: after the marks that say which bytes are not for messages.
    pub fn free(&self) -> usize {
        let mut at = 0;
        while let Some((1 | 2, start, length)) = self.mark(at) {
            at = start + length;
        }
        at
    }

    /// The mark at this place: its kind, and where the value starts and how long it is.
    fn mark(&self, at: usize) -> Option<(u8, usize, usize)> {
        let kind = self.byte(at)?;
        match (kind, self.byte(at + 1)) {
            (0x00 | 0xFE, _) => Some((kind, at + 1, 0)),
            (_, None) => None,
            (_, Some(0xFF)) => {
                Some((kind, at + 4, u16::from_be_bytes([self.byte(at + 2)?, self.byte(at + 3)?]).into()))
            }
            (_, Some(length)) => Some((kind, at + 2, length.into())),
        }
    }

    /// Every message, in order. Nearly always there is one.
    pub fn messages(&self) -> impl Iterator<Item = Message<'m>> {
        let area = *self;
        let mut at = 0;
        iter::from_fn(move || {
            if let Layout::One(_) = area.layout {
                let is_there = at == 0 && area.end != 0;
                at = 1;
                return is_there.then_some(Message { area, start: 0, end: area.end });
            }
            loop {
                let (kind, start, length) = area.mark(at)?;
                at = start + length;
                match kind {
                    0x03 => return Some(Message { area, start, end: at.min(area.end) }),
                    0xFE => {
                        at = area.end;
                        return None;
                    }
                    _ => {}
                }
            }
        })
    }
}

/// How many bytes of data a sector of a MIFARE Classic has. The last block has the keys.
const fn data_in(sector: usize) -> usize {
    if sector < 32 { 3 * 16 } else { 15 * 16 }
}

impl<'m> Message<'m> {
    /// How many bytes it has.
    pub fn length(&self) -> usize {
        self.end - self.start.min(self.end)
    }

    /// A message can end before its last byte. A record that makes no sense is there too, and says so.
    pub fn records(&self) -> impl Iterator<Item = Record<'m>> + use<'m> {
        let (area, end) = (self.area, self.end);
        let mut at = Some(self.start);
        iter::from_fn(move || {
            let (record, next) = Record::read(area, at?, end)?;
            at = next;
            Some(record)
        })
    }
}

impl<'m> Area<'m> {
    pub(crate) fn at(&self, at: usize) -> Option<u8> {
        self.byte(at)
    }
}

impl PartialEq for Area<'_> {
    /// Two parts of the same card.
    fn eq(&self, other: &Self) -> bool {
        core::ptr::addr_eq(self.memory, other.memory) && (self.layout, self.end) == (other.layout, other.end)
    }
}

impl core::fmt::Debug for Area<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Area").field("layout", &self.layout).field("end", &self.end).finish_non_exhaustive()
    }
}

impl core::fmt::Debug for Message<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "Message({}..{})", self.start, self.end)
    }
}

/// A message as it goes on every card but a Type 4 Tag: with the mark in front, and one that ends them all.
pub fn wrapped(message: &[u8]) -> impl Iterator<Item = u8> {
    let [high, low] = (message.len() as u16).to_be_bytes();
    let (start, length) = if message.len() < 0xFF { ([3, low, 0, 0], 2) } else { ([3, 0xFF, high, low], 4) };
    start.into_iter().take(length).chain(message.iter().copied()).chain([0xFE])
}

/// The same for a message that is already in its memory, from [`AHEAD`] on. It says how long all of it is, or None when
/// there is no room for the end.
pub fn wrap(memory: &mut [u8], length: usize) -> Option<usize> {
    let [high, low] = (length as u16).to_be_bytes();
    let start = if length < 0xFF {
        memory.copy_within(AHEAD..AHEAD + length, 2);
        memory[..2].copy_from_slice(&[3, low]);
        2
    } else {
        memory[..AHEAD].copy_from_slice(&[3, 0xFF, high, low]);
        AHEAD
    };
    *memory.get_mut(start + length)? = 0xFE;
    Some(start + length + 1)
}

/// The longest mark in front of a message.
pub const AHEAD: usize = 4;
