// SPDX-License-Identifier: GPL-3.0-only

use crate::des::Keys;
use crate::lite::LiteBlock;

/// What a Lite and a reader share after a challenge, when both know the key of the card. Each of them can then prove that
/// data comes from it, with 8 bytes that nobody else can make.
///
/// For the cipher, the bytes of a card are the other way around in groups of eight.
#[derive(Clone, Debug)]
pub struct Proof {
    key: [u8; 16],
    keys: Keys,
    start: [u8; 8],
}

impl Proof {
    /// The key is that of the card, and the challenge is any number that a reader made up for this time.
    pub fn new(key: &[u8; 16], challenge: &[u8; 16]) -> Self {
        let mut turned = *key;
        turned.as_chunks_mut::<8>().0.iter_mut().for_each(|half| half.reverse());
        let keys = Keys::new(&turned);
        let (parts, _) = challenge.as_chunks();
        let first = keys.encrypt(mixed([0; 8], &parts[0]), false);
        let second = keys.encrypt(mixed(first, &parts[1]), false);
        let mut key = [0; 16];
        key[..8].copy_from_slice(&first);
        key[8..].copy_from_slice(&second);
        Self { keys: Keys::new(&key), key, start: mixed([0; 8], &parts[0]) }
    }

    /// The key that is good until the card gets another challenge.
    pub fn session_key(&self) -> &[u8; 16] {
        &self.key
    }

    /// What a card proves its data with. The numbers are of all blocks that were asked for, with [`LiteBlock::MacA`] as the
    /// last one, and the data is that of the others.
    pub fn of_read(&self, numbers: &[u8], data: &[u8]) -> [u8; 8] {
        let mut first = [0xFF; 8];
        first.as_chunks_mut::<2>().0.iter_mut().zip(numbers).for_each(|(place, number)| *place = [*number, 0]);
        self.chain(Some(first), data, false)
    }

    /// What the older chip proves its data with, in [`LiteBlock::Mac`]. It does not say which blocks they were.
    pub fn of_old_read(&self, data: &[u8]) -> [u8; 8] {
        self.chain(None, data, false)
    }

    /// What a reader proves with that it is the one who writes this. The count is that of the writes before.
    pub fn of_write(&self, count: [u8; 3], block: LiteBlock, data: &[u8; 16]) -> [u8; 8] {
        let [a, b, c] = count;
        self.chain(Some([a, b, c, 0, block.number(), 0, LiteBlock::MacA.number(), 0]), data, true)
    }

    fn chain(&self, first: Option<[u8; 8]>, data: &[u8], is_swapped: bool) -> [u8; 8] {
        let parts = first.iter().chain(data.as_chunks().0);
        let mut last = parts.fold(self.start, |last, part| self.keys.encrypt(mixed(last, part), is_swapped));
        last.reverse();
        last
    }
}

/// What the cipher gets: the bytes the other way around, on top of what came out of it before.
fn mixed(last: [u8; 8], part: &[u8; 8]) -> [u8; 8] {
    core::array::from_fn(|at| last[at] ^ part[7 - at])
}
