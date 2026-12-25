// SPDX-License-Identifier: GPL-3.0-only

//! The words of 32 bits that all is made of (ITU-R M.584): one bit that says what it is, 20 of content, 10 of a BCH
//! code, and one that makes the number of ones even.

/// Before each batch of 16 words.
pub(crate) const SYNC: u32 = 0x7CD2_15D8;
/// Where there is nothing to say.
pub(crate) const IDLE: u32 = 0x7A89_C197;

/// x^10 + x^9 + x^8 + x^6 + x^5 + x^3 + 1.
const GENERATOR: u32 = 0x769;

/// What [`check`] gives when only this bit is wrong.
const ALONE: [u16; 32] = {
    let mut alone = [0; 32];
    let mut bit = 0;
    while bit < 32 {
        alone[bit] = check(1 << bit);
        bit += 1;
    }
    alone
};

/// Zero when all bits are right. For two wrong bits, it is what each of them gives, one XOR the other.
const fn check(word: u32) -> u16 {
    let mut rest = word >> 1;
    let mut bit = 30;
    while bit >= 10 {
        if rest >> bit & 1 == 1 {
            rest ^= GENERATOR << (bit - 10);
        }
        bit -= 1;
    }
    (rest as u16) << 1 | (word.count_ones() & 1) as u16
}

/// The word as it was sent, when two bits are wrong at most. Any two words differ in six, so with three wrong it is
/// known that something is, and not what.
pub(crate) fn corrected(word: u32) -> Option<u32> {
    let wrong = check(word);
    if wrong == 0 {
        return Some(word);
    }
    if let Some(bit) = ALONE.iter().position(|one| *one == wrong) {
        return Some(word ^ 1 << bit);
    }
    ALONE.iter().enumerate().find_map(|(bit, one)| {
        let other = ALONE[..bit].iter().position(|other| one ^ other == wrong)?;
        Some(word ^ 1 << bit ^ 1 << other)
    })
}

/// Whether it was meant to be the start of a batch.
pub(crate) const fn is_sync(word: u32) -> bool {
    (word ^ SYNC).count_ones() <= 2
}

/// The 20 bits that a word adds to a page, and whether they are as they were sent. A page has many, so it is packed.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub(crate) struct Content([u8; 3]);

impl Content {
    pub(crate) const BITS: usize = 20;
    const DAMAGED: u8 = 0x80;

    pub(crate) const fn new(bits: u32, is_damaged: bool) -> Self {
        let [_, high, middle, low] = bits.to_be_bytes();
        Self([high & 0x0F | if is_damaged { Self::DAMAGED } else { 0 }, middle, low])
    }

    pub(crate) const fn bits(self) -> u32 {
        let [high, middle, low] = self.0;
        u32::from_be_bytes([0, high & 0x0F, middle, low])
    }

    pub(crate) const fn is_damaged(self) -> bool {
        self.0[0] & Self::DAMAGED != 0
    }
}
