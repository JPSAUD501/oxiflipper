// SPDX-License-Identifier: GPL-3.0-only

use core::ops::{Deref, DerefMut};

use oxiflipper_stays::Stays;

use crate::lite::{Block, LiteBlock, Permissions};
use crate::records::{self, LONGEST, Record, System};
use crate::{Identity, Kind};

/// What each block of a Lite takes: what the card said about it, and its data.
const CELL: usize = 18;

/// The memory that a Lite takes. A card has at least that.
pub const ROOM_OF_LITE: usize = LiteBlock::COUNT * CELL;

/// The most systems that a card can have, because their numbers have four bits.
pub(crate) const MOST_SYSTEMS: usize = 16;

/// All that is known of a card. `M` is its memory.
///
/// Of a Standard, each service takes 3 bytes, each area 7, each system 1 and each block 20. A card of Japanese trains with
/// 40 services and 100 blocks fits in 2300 bytes. What does not fit counts as not read.
#[derive(Clone, PartialEq, Eq, Debug, Stays)]
pub struct Card<M: ?Sized = [u8]> {
    pub identity: Identity,
    pub(crate) kind: Kind,
    /// A bit for each block of a Lite that the card said something about.
    asked: u32,
    /// What a file says about how many blocks there are, and how many of them the card gave.
    pub(crate) blocks: u8,
    pub(crate) read: u8,
    codes: [u16; MOST_SYSTEMS],
    systems: u8,
    /// The card said which systems it has, and that was lost.
    pub(crate) has_more_systems: bool,
    /// How much of the memory a Standard has filled.
    used: usize,
    memory: M,
}

impl<const ROOM: usize> Card<[u8; ROOM]> {
    #[inline]
    pub const fn new() -> Self {
        const { assert!(ROOM >= ROOM_OF_LITE, "a Lite has to fit") };
        Self {
            identity: Identity { idm: [0; 8], pmm: [0; 8] },
            kind: Kind::Other,
            asked: 0,
            blocks: 0,
            read: 0,
            codes: [0; MOST_SYSTEMS],
            systems: 0,
            has_more_systems: false,
            used: 0,
            memory: [0; ROOM],
        }
    }
}

impl<const ROOM: usize> Default for Card<[u8; ROOM]> {
    fn default() -> Self {
        Self::new()
    }
}

impl<const ROOM: usize> Deref for Card<[u8; ROOM]> {
    type Target = Card;

    fn deref(&self) -> &Card {
        self
    }
}

impl<const ROOM: usize> DerefMut for Card<[u8; ROOM]> {
    fn deref_mut(&mut self) -> &mut Card {
        self
    }
}

impl Card {
    /// Starts over with a card of which nothing is known but who it is.
    pub fn clear(&mut self, identity: Identity, kind: Kind) {
        (self.identity, self.kind) = (identity, kind);
        (self.asked, self.blocks, self.read) = (0, if kind == Kind::Lite { LiteBlock::COUNT as u8 } else { 0 }, 0);
        (self.codes, self.systems, self.used) = ([0; MOST_SYSTEMS], 0, 0);
        self.has_more_systems = false;
        self.memory.fill(0);
    }

    pub fn kind(&self) -> Kind {
        self.kind
    }

    /// Whether everything is there that the card gives to a reader like this one.
    pub fn is_whole(&self) -> bool {
        match self.kind {
            Kind::Lite => self.missing().next().is_none(),
            Kind::Standard => {
                !self.has_more_systems && self.systems > 0 && self.systems().all(|system| system.is_whole())
            }
            Kind::Other => true,
        }
    }

    /// Whether a part of a Standard is missing because the memory is full. What did not fit was no longer than the longest
    /// record, and nothing leaves the memory.
    pub fn is_cut(&self) -> bool {
        self.kind == Kind::Standard && !self.is_whole() && self.memory.len() - self.used < LONGEST
    }

    /// A block of a Lite, when the card said something about it.
    pub fn block(&self, block: LiteBlock) -> Option<Block<'_>> {
        let at = block.position();
        let (status, data) = self.cell(at).split_first_chunk()?;
        (self.asked >> at & 1 != 0).then_some(Block { status: *status, data: data.try_into().ok()? })
    }

    /// The blocks of a Lite that nobody knows anything about, because the card left or the file does not have them.
    pub fn missing(&self) -> impl Iterator<Item = LiteBlock> {
        LiteBlock::all().take(self.blocks.into()).filter(|block| self.asked >> block.position() & 1 == 0)
    }

    pub fn permissions(&self) -> Permissions {
        Permissions(self.data(LiteBlock::Mc))
    }

    /// The data of a block of a Lite, or zeros.
    pub(crate) fn data(&self, block: LiteBlock) -> [u8; 16] {
        self.block(block).map_or([0; 16], |block| *block.data)
    }

    pub(crate) fn write(&mut self, block: LiteBlock, status: [u8; 2], data: &[u8; 16]) {
        let at = block.position();
        self.asked |= 1 << at;
        let cell = &mut self.memory[at * CELL..][..CELL];
        cell[..2].copy_from_slice(&status);
        cell[2..].copy_from_slice(data);
    }

    pub(crate) fn forget(&mut self, block: LiteBlock) {
        self.write(block, [0; 2], &[0; 16]);
        self.asked &= !(1 << block.position());
    }

    /// The bytes of a block of a Lite as a file has them.
    pub(crate) fn cell(&self, at: usize) -> &[u8] {
        &self.memory[at * CELL..][..CELL]
    }

    /// The systems of a Standard.
    pub fn systems(&self) -> impl Iterator<Item = System<'_>> {
        (0..usize::from(self.systems)).filter_map(|index| self.system(index))
    }

    pub(crate) fn system(&self, index: usize) -> Option<System<'_>> {
        System::find(&self.memory[..self.used], &self.codes[..self.systems.into()], index)
    }

    /// Adds a system, whose records come later.
    pub(crate) fn add_system(&mut self, code: u16) -> bool {
        let Some(place) = self.codes.get_mut(usize::from(self.systems)) else { return false };
        *place = code;
        self.systems += 1;
        true
    }

    /// Adds a record after the others, when there is room, and gives its place.
    pub(crate) fn add(&mut self, record: Record<'_>) -> Option<usize> {
        let mut bytes = [0; LONGEST];
        let length = record.write(&mut bytes);
        let at = self.used;
        self.memory.get_mut(at..at + length)?.copy_from_slice(&bytes[..length]);
        self.used += length;
        Some(at)
    }

    pub(crate) fn record(&self, at: usize) -> Option<Record<'_>> {
        records::first(self.memory.get(at..self.used)?).map(|(record, _)| record)
    }

    /// Puts a record where one of the same kind was.
    pub(crate) fn change(&mut self, at: usize, record: Record<'_>) {
        let mut bytes = [0; LONGEST];
        let length = record.write(&mut bytes);
        if let Some(place) = self.memory.get_mut(at..at + length) {
            place.copy_from_slice(&bytes[..length]);
        }
    }

    /// The services from this place on, with their own.
    pub(crate) fn next_public_service(&self, from: usize) -> Option<(usize, u16)> {
        records::all(self.memory.get(from..self.used)?, from).find_map(|(at, record)| match record {
            Record::Service(service) if service.is_public() && !service.is_read => Some((at, service.code)),
            _ => None,
        })
    }
}
