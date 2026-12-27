// SPDX-License-Identifier: GPL-3.0-only

//! Triple DES with a key of 16 bytes, small, and not slow: a card works it out in an interrupt, and everything else waits
//! for it meanwhile.

use core::array::from_fn;

/// Half of a key, as it is used in each of the 16 rounds.
type Schedule = [u64; 16];

/// A key of 16 bytes, ready to use.
#[derive(Debug)]
pub struct Tdes {
    first: Schedule,
    second: Schedule,
}

/// Each row has its 16 numbers as digits.
const BOXES: [[u64; 4]; 8] = [
    [0xE4D1_2FB8_3A6C_5907, 0x0F74_E2D1_A6CB_9538, 0x41E8_D62B_FC97_3A50, 0xFC82_4917_5B3E_A06D],
    [0xF18E_6B34_972D_C05A, 0x3D47_F28E_C01A_69B5, 0x0E7B_A4D1_58C6_932F, 0xD8A1_3F42_B67C_05E9],
    [0xA09E_63F5_1DC7_B428, 0xD709_346A_285E_CBF1, 0xD649_8F30_B12C_5AE7, 0x1AD0_6987_4FE3_B52C],
    [0x7DE3_069A_1285_BC4F, 0xD8B5_6F03_472C_1AE9, 0xA690_CB7D_F13E_5284, 0x3F06_A1D8_945B_C72E],
    [0x2C41_7AB6_853F_D0E9, 0xEB2C_47D1_50FA_3986, 0x421B_AD78_F9C5_630E, 0xB8C7_1E2D_6F09_A453],
    [0xC1AF_9268_0D34_E75B, 0xAF42_7C95_61DE_0B38, 0x9EF5_28C3_704A_1DB6, 0x432C_95FA_BE17_608D],
    [0x4B2E_F08D_3C97_5A61, 0xD0B7_491A_E35C_2F86, 0x14BD_C37E_AF68_0592, 0x6BD8_14A7_950F_E23C],
    [0xD284_6FB1_A93E_50C7, 0x1FD8_A374_C56B_0E92, 0x7B41_9CE2_06AD_F358, 0x21E7_4A8D_FC90_356B],
];

// Which bit of the input each bit of the output is. The first one is the highest.
const MIX: [u8; 32] = [
    16, 7, 20, 21, 29, 12, 28, 17, 1, 15, 23, 26, 5, 18, 31, 10, 2, 8, 24, 14, 32, 27, 3, 9, 19, 13, 30, 6, 22, 11, 4,
    25,
];
const KEY: [u8; 56] = [
    57, 49, 41, 33, 25, 17, 9, 1, 58, 50, 42, 34, 26, 18, 10, 2, 59, 51, 43, 35, 27, 19, 11, 3, 60, 52, 44, 36, 63, 55,
    47, 39, 31, 23, 15, 7, 62, 54, 46, 38, 30, 22, 14, 6, 61, 53, 45, 37, 29, 21, 13, 5, 28, 20, 12, 4,
];
const ROUND_KEY: [u8; 48] = [
    14, 17, 11, 24, 1, 5, 3, 28, 15, 6, 21, 10, 23, 19, 12, 4, 26, 8, 16, 7, 27, 20, 13, 2, 41, 52, 31, 37, 47, 55, 30,
    40, 51, 45, 33, 48, 44, 49, 39, 56, 34, 53, 46, 42, 50, 36, 29, 32,
];

/// What each number of each box becomes when its bits go to their places.
const MIXED: [[u32; 16]; 8] = {
    let mut mixed = [[0; 16]; 8];
    let mut to = 0;
    while to < 32 {
        let from = MIX[to] as usize - 1;
        let mut number = 0;
        while number < 16 {
            mixed[from / 4][number] |= (number as u32 >> (3 - from % 4) & 1) << (31 - to);
            number += 1;
        }
        to += 1;
    }
    mixed
};

fn pick(value: u64, width: u32, places: impl Iterator<Item = u8>) -> u64 {
    places.fold(0, |out, at| out << 1 | value >> (width - u32::from(at)) & 1)
}

/// Where the bits of a block come from before the first round.
fn start(at: u8) -> u8 {
    const COLUMNS: [u8; 8] = [58, 60, 62, 64, 57, 59, 61, 63];
    COLUMNS[usize::from(at / 8)] - 8 * (at % 8)
}

fn schedule(key: [u8; 8]) -> Schedule {
    const HALF: u64 = 0xFFF_FFFF;
    let whole = pick(u64::from_be_bytes(key), 64, KEY.into_iter());
    let mut halves = [whole >> 28, whole & HALF];
    from_fn(|round| {
        let by = if matches!(round, 0 | 1 | 8 | 15) { 1 } else { 2 };
        halves = halves.map(|half| (half << by | half >> (28 - by)) & HALF);
        pick(halves[0] << 28 | halves[1], 56, ROUND_KEY.into_iter())
    })
}

fn round(half: u32, key: u64) -> u32 {
    BOXES.iter().zip(&MIXED).zip(0..).fold(0, |out, ((rows, mixed), at)| {
        // Six bits: four of its own, and one of each neighbor.
        let bits = half.rotate_left(4 * at).rotate_right(1) >> 26 ^ (key >> (42 - 6 * at)) as u32 & 0x3F;
        let row = rows[(bits >> 4 & 2 | bits & 1) as usize];
        out | mixed[(row >> (60 - 4 * (bits >> 1 & 0xF)) & 0xF) as usize]
    })
}

/// The 16 rounds, without what comes before the first and after the last. That would cancel out between two of these.
fn rounds(halves: (u32, u32), keys: impl Iterator<Item = u64>) -> (u32, u32) {
    let (left, right) = keys.fold(halves, |(left, right), key| (right, left ^ round(right, key)));
    (right, left)
}

fn split(block: u64) -> (u32, u32) {
    let whole = pick(block, 64, (0..64).map(start));
    ((whole >> 32) as u32, whole as u32)
}

/// Each bit goes back to where it came from.
fn join((left, right): (u32, u32)) -> u64 {
    let whole = u64::from(left) << 32 | u64::from(right);
    (0..64).fold(0, |out, at| out | (whole >> (63 - at) & 1) << (64 - start(at)))
}

impl Tdes {
    /// The bits of the key that check it do not count.
    pub fn new(key: &[u8; 16]) -> Self {
        let half = |at: usize| schedule(from_fn(|byte| key[at + byte]));
        Self { first: half(0), second: half(8) }
    }

    fn encrypt_block(&self, block: u64) -> u64 {
        let halves = rounds(split(block), self.first.into_iter());
        let halves = rounds(halves, self.second.into_iter().rev());
        join(rounds(halves, self.first.into_iter()))
    }

    fn decrypt_block(&self, block: u64) -> u64 {
        let halves = rounds(split(block), self.first.into_iter().rev());
        let halves = rounds(halves, self.second.into_iter());
        join(rounds(halves, self.first.into_iter().rev()))
    }

    /// Blocks that hang together, each with the one before it. `before` is the one before the first, and then the last.
    pub fn encrypt(&self, before: &mut [u8; 8], blocks: &mut [[u8; 8]]) {
        for block in blocks {
            *block = self.encrypt_block(u64::from_be_bytes(*block) ^ u64::from_be_bytes(*before)).to_be_bytes();
            *before = *block;
        }
    }

    pub fn decrypt(&self, before: &mut [u8; 8], blocks: &mut [[u8; 8]]) {
        for block in blocks {
            let encrypted = *block;
            *block = (self.decrypt_block(u64::from_be_bytes(encrypted)) ^ u64::from_be_bytes(*before)).to_be_bytes();
            *before = encrypted;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// With the key that an Ultralight C has when it is new. OpenSSL says the same.
    #[test]
    fn it_is_the_one_of_everybody_else() {
        let tdes = Tdes::new(b"IEMKAERB!NACUOYF");
        let start = [0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88];
        let mut blocks = [*b"01234567", *b"89abcdef"];
        let mut before = start;
        tdes.encrypt(&mut before, &mut blocks);
        assert_eq!(blocks.map(u64::from_be_bytes), [0xDF46_0604_8E92_2E21, 0xD0C9_6D00_DAB5_9DCA]);
        assert_eq!(before, blocks[1]);
        before = start;
        tdes.decrypt(&mut before, &mut blocks);
        assert_eq!(blocks, [*b"01234567", *b"89abcdef"]);
    }
}
