// SPDX-License-Identifier: GPL-3.0-only

use core::array;

/// How many bytes go in before all is mixed.
const RATE: usize = 136;

/// The hash of Ethereum: SHA-3 as it was before it became a standard, which ends the bytes with another bit.
pub fn keccak256(bytes: &[u8]) -> [u8; 32] {
    let mut state = [0_u64; 25];
    let whole = (bytes.len() + 1).next_multiple_of(RATE);
    for at in 0..whole {
        let mut byte = bytes.get(at).copied().unwrap_or(0);
        if at == bytes.len() {
            byte ^= 0x01;
        }
        if at + 1 == whole {
            byte ^= 0x80;
        }
        let place = at % RATE;
        state[place / 8] ^= u64::from(byte) << (8 * (place % 8));
        if place + 1 == RATE {
            mix(&mut state);
        }
    }
    array::from_fn(|at| state[at / 8].to_le_bytes()[at % 8])
}

/// The permutation of FIPS 202, with its numbers worked out as it says and not from a table.
fn mix(state: &mut [u64; 25]) {
    let mut register = 1_u8;
    for _ in 0..24 {
        let columns: [u64; 5] = array::from_fn(|x| (0..5).fold(0, |sum, y| sum ^ state[x + 5 * y]));
        for (at, lane) in state.iter_mut().enumerate() {
            *lane ^= columns[(at + 4) % 5] ^ columns[(at + 1) % 5].rotate_left(1);
        }
        let (mut x, mut y, mut held) = (1, 0, state[1]);
        for step in 1..25 {
            (x, y) = (y, (2 * x + 3 * y) % 5);
            let turned = held.rotate_left(step * (step + 1) / 2 % 64);
            held = core::mem::replace(&mut state[x + 5 * y], turned);
        }
        for row in state.as_chunks_mut::<5>().0 {
            *row = array::from_fn(|x| row[x] ^ (!row[(x + 1) % 5] & row[(x + 2) % 5]));
        }
        for bit in 0..7 {
            if register & 1 != 0 {
                state[0] ^= 1 << ((1 << bit) - 1);
            }
            register = register << 1 ^ if register & 0x80 != 0 { 0x71 } else { 0 };
        }
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;
    use sha3::Digest;

    use super::*;

    proptest! {
        #[test]
        fn the_hash_is_that_of_another_program(bytes in prop::collection::vec(any::<u8>(), 0..300)) {
            prop_assert_eq!(keccak256(&bytes), <[u8; 32]>::from(sha3::Keccak256::digest(&bytes)));
        }
    }
}
