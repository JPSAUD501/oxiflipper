// SPDX-License-Identifier: GPL-3.0-only

use core::array;

/// Which word goes in each step, for both sides, from the paper of Dobbertin, Bosselaers and Preneel.
const WORDS: [[u8; 80]; 2] = [
    [
        0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 7, 4, 13, 1, 10, 6, 15, 3, 12, 0, 9, 5, 2, 14, 11, 8, 3,
        10, 14, 4, 9, 15, 8, 1, 2, 7, 0, 6, 13, 11, 5, 12, 1, 9, 11, 10, 0, 8, 12, 4, 13, 3, 7, 15, 14, 5, 6, 2, 4, 0,
        5, 9, 7, 12, 2, 10, 14, 1, 3, 8, 11, 6, 15, 13,
    ],
    [
        5, 14, 7, 0, 9, 2, 11, 4, 13, 6, 15, 8, 1, 10, 3, 12, 6, 11, 3, 7, 0, 13, 5, 10, 14, 15, 8, 12, 4, 9, 1, 2, 15,
        5, 1, 3, 7, 14, 6, 9, 11, 8, 12, 2, 10, 0, 4, 13, 8, 6, 4, 1, 3, 11, 15, 0, 5, 12, 2, 13, 9, 7, 10, 14, 12, 15,
        10, 4, 1, 5, 8, 7, 6, 2, 13, 14, 0, 3, 9, 11,
    ],
];

/// How far it turns there.
const TURNS: [[u8; 80]; 2] = [
    [
        11, 14, 15, 12, 5, 8, 7, 9, 11, 13, 14, 15, 6, 7, 9, 8, 7, 6, 8, 13, 11, 9, 7, 15, 7, 12, 15, 9, 11, 7, 13, 12,
        11, 13, 6, 7, 14, 9, 13, 15, 14, 8, 13, 6, 5, 12, 7, 5, 11, 12, 14, 15, 14, 15, 9, 8, 9, 14, 5, 6, 8, 6, 5, 12,
        9, 15, 5, 11, 6, 8, 13, 12, 5, 12, 13, 14, 11, 8, 5, 6,
    ],
    [
        8, 9, 9, 11, 13, 15, 15, 5, 7, 7, 8, 11, 14, 14, 12, 6, 9, 13, 15, 7, 12, 8, 9, 11, 7, 7, 12, 7, 6, 15, 13, 11,
        9, 7, 15, 11, 8, 6, 6, 14, 12, 13, 5, 14, 13, 13, 7, 5, 15, 5, 8, 11, 14, 14, 6, 14, 6, 9, 12, 9, 12, 5, 15, 8,
        8, 5, 12, 9, 12, 5, 14, 6, 8, 13, 6, 5, 15, 13, 11, 11,
    ],
];

const ADDS: [[u32; 5]; 2] =
    [[0, 0x5A82_7999, 0x6ED9_EBA1, 0x8F1B_BCDC, 0xA953_FD4E], [0x50A2_8BE6, 0x5C4D_D124, 0x6D70_3EF3, 0x7A6D_76E9, 0]];

/// The hash that Bitcoin makes of a public key, after SHA-256.
pub fn ripemd160(bytes: &[u8]) -> [u8; 20] {
    let bits = 8 * bytes.len() as u64;
    // After the bytes come one bit, and how many there were at the end of a block.
    let whole = (bytes.len() + 9).next_multiple_of(64);
    let byte = |at: usize| match bytes.get(at) {
        Some(byte) => *byte,
        None if at == bytes.len() => 0x80,
        None if at + 8 >= whole => bits.to_le_bytes()[at + 8 - whole],
        None => 0,
    };
    let mut state = [0x6745_2301_u32, 0xEFCD_AB89, 0x98BA_DCFE, 0x1032_5476, 0xC3D2_E1F0];
    for block in (0..whole).step_by(64) {
        let words: [u32; 16] =
            array::from_fn(|word| u32::from_le_bytes(array::from_fn(|at| byte(block + 4 * word + at))));
        let sides: [[u32; 5]; 2] = array::from_fn(|side| {
            let [mut a, mut b, mut c, mut d, mut e] = state;
            for (step, (word, turn)) in WORDS[side].iter().zip(TURNS[side]).enumerate() {
                let part = step / 16;
                // The other side has them from the last to the first.
                let mixed = match if side == 0 { part } else { 4 - part } {
                    0 => b ^ c ^ d,
                    1 => (b & c) | (!b & d),
                    2 => (b | !c) ^ d,
                    3 => (b & d) | (c & !d),
                    _ => b ^ (c | !d),
                };
                let sum = a.wrapping_add(mixed).wrapping_add(words[usize::from(*word)]).wrapping_add(ADDS[side][part]);
                let next = sum.rotate_left(turn.into()).wrapping_add(e);
                (a, e, d, c, b) = (e, d, c.rotate_left(10), b, next);
            }
            [a, b, c, d, e]
        });
        state = array::from_fn(|at| {
            state[(at + 1) % 5].wrapping_add(sides[0][(at + 2) % 5]).wrapping_add(sides[1][(at + 3) % 5])
        });
    }
    array::from_fn(|at| state[at / 4].to_le_bytes()[at % 4])
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;
    use ripemd::Digest;

    use super::*;

    proptest! {
        #[test]
        fn the_hash_is_that_of_another_program(bytes in prop::collection::vec(any::<u8>(), 0..200)) {
            prop_assert_eq!(ripemd160(&bytes), <[u8; 20]>::from(ripemd::Ripemd160::digest(&bytes)));
        }
    }
}
