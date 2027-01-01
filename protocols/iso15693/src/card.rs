// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_stays::Stays;

use core::ops::{Deref, DerefMut, Range};

/// The most bytes that a block can have.
pub const LARGEST_BLOCK: usize = 32;

/// What comes before the data of a block: whether it was read, and its security byte.
const BEFORE: usize = 2;
/// The bit of the security byte that says the block is locked. Some chips use the others for passwords.
const LOCKED: u8 = 0x01;

/// All that is known of a tag. `M` is its memory, of which each block takes its size and two bytes more.
///
/// A tag of 28 blocks with 4 bytes takes 168 bytes, and one of 256 blocks with 32 bytes takes 8704.
#[derive(Clone, PartialEq, Eq, Debug, Stays)]
pub struct Card<M: ?Sized = [u8]> {
    /// As it is written. The first byte is always `E0`, and the second one is the maker of the chip.
    pub uid: [u8; 8],
    /// How the data is laid out. A tag does not have to say it, and the same goes for the next two.
    pub dsfid: Option<u8>,
    /// What the tag is for.
    pub afi: Option<u8>,
    /// Whatever the maker wants to say about the chip.
    pub ic: Option<u8>,
    pub is_dsfid_locked: bool,
    pub is_afi_locked: bool,
    /// What the tag says about itself was lost, so it may be larger than this.
    pub(crate) has_lost_info: bool,
    /// Nobody heard which blocks are locked, and all of them look as if they were not.
    pub(crate) has_lost_locks: bool,
    blocks: u16,
    size: u8,
    memory: M,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Block<'a> {
    /// Zeros while they are not known.
    pub data: &'a [u8],
    pub security: u8,
    pub is_read: bool,
}

impl<const ROOM: usize> Card<[u8; ROOM]> {
    #[inline]
    pub const fn new() -> Self {
        Self {
            uid: [0; 8],
            dsfid: None,
            afi: None,
            ic: None,
            is_dsfid_locked: false,
            is_afi_locked: false,
            has_lost_info: false,
            has_lost_locks: false,
            blocks: 0,
            size: 0,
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

impl Block<'_> {
    pub fn is_locked(&self) -> bool {
        self.security & LOCKED != 0
    }
}

impl Card {
    /// Forgets everything.
    pub fn clear(&mut self) {
        self.uid = [0; 8];
        (self.dsfid, self.afi, self.ic) = (None, None, None);
        (self.is_dsfid_locked, self.is_afi_locked) = (false, false);
        self.has_lost_info = false;
        self.has_lost_locks = false;
        self.format(0, 0);
    }

    /// Gives it blocks of which nothing is known yet.
    pub fn format(&mut self, blocks: u16, size: u8) {
        self.size = size.min(LARGEST_BLOCK as u8);
        self.blocks = if self.size == 0 { 0 } else { blocks };
        self.memory.fill(0);
    }

    /// How many blocks the tag has.
    pub fn blocks(&self) -> u16 {
        self.blocks
    }

    /// How many of them there is room for here, from the first one on.
    pub fn kept(&self) -> u16 {
        let room = self.memory.len() / (usize::from(self.size) + BEFORE);
        usize::from(self.blocks).min(room) as u16
    }

    /// How many bytes a block has.
    pub fn size(&self) -> u8 {
        self.size
    }

    pub(crate) fn size_ref(&self) -> &u8 {
        &self.size
    }

    /// None when the tag has no such block, or it is not kept.
    pub fn block(&self, at: u16) -> Option<Block<'_>> {
        let (&[is_read, security], data) = self.memory.get(self.cell(at)?)?.split_first_chunk()?;
        Some(Block { data, security, is_read: is_read != 0 })
    }

    /// Bytes that are too few or too many are not taken, and it says so.
    pub fn write(&mut self, at: u16, bytes: &[u8]) -> bool {
        match self.cell_mut(at) {
            Some([is_read, _, data @ ..]) if data.len() == bytes.len() => {
                data.copy_from_slice(bytes);
                *is_read = 1;
                true
            }
            _ => false,
        }
    }

    pub fn set_security(&mut self, at: u16, byte: u8) {
        if let Some([_, security, ..]) = self.cell_mut(at) {
            *security = byte;
        }
    }

    pub fn lock(&mut self, at: u16) {
        if let Some([_, security, ..]) = self.cell_mut(at) {
            *security |= LOCKED;
        }
    }

    /// The blocks that were not read, also those that there is no room for.
    pub fn missing(&self) -> impl Iterator<Item = u16> + '_ {
        (0..self.blocks).filter(|at| !self.block(*at).is_some_and(|block| block.is_read))
    }

    /// Whether all that the tag gives is there.
    pub fn is_whole(&self) -> bool {
        !self.has_lost_info && !self.has_lost_locks && self.missing().next().is_none()
    }

    /// It has fewer blocks than was thought.
    pub(crate) fn end_at(&mut self, blocks: u16) {
        self.blocks = self.blocks.min(blocks);
    }

    /// One byte of the data of all blocks, one after the other.
    pub(crate) fn byte(&self, at: usize) -> Option<u8> {
        let size = usize::from(self.size).max(1);
        self.block(u16::try_from(at / size).ok()?)?.data.get(at % size).copied()
    }

    /// Sets it, and with the last one of a block says that the block was read.
    pub(crate) fn set_byte(&mut self, at: usize, byte: u8) {
        let size = usize::from(self.size).max(1);
        if let Ok(block) = u16::try_from(at / size)
            && let Some([is_read, _, data @ ..]) = self.cell_mut(block)
        {
            data[at % size] = byte;
            *is_read = u8::from(at % size == size - 1);
        }
    }

    pub(crate) fn forget(&mut self, at: u16) {
        if let Some([is_read, ..]) = self.cell_mut(at) {
            *is_read = 0;
        }
    }

    fn cell(&self, at: u16) -> Option<Range<usize>> {
        let length = usize::from(self.size) + BEFORE;
        let start = usize::from(at) * length;
        (at < self.blocks).then_some(start..start + length)
    }

    fn cell_mut(&mut self, at: u16) -> Option<&mut [u8]> {
        let cell = self.cell(at)?;
        self.memory.get_mut(cell)
    }
}
