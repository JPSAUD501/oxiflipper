// SPDX-License-Identifier: GPL-3.0-only

//! AES with a key of 16 bytes, as FIPS 197 has it. The usual crate hides from whoever measures it how long each byte takes,
//! and is five times as large. This app is to learn, and says that no real secret belongs here.

use zeroize::Zeroizing;

/// What each byte becomes.
const BOX: [u8; 256] = substitutes();

/// Two times this, in the field of AES.
const fn twice(byte: u8) -> u8 {
    (byte << 1) ^ ((byte >> 7) * 0x1B)
}

const fn substitutes() -> [u8; 256] {
    let mut all = [0x63; 256];
    // One is three times as much each time and the other a third, so the second is always what undoes the first.
    let (mut byte, mut inverse) = (1_u8, 1_u8);
    loop {
        byte ^= twice(byte);
        inverse ^= inverse << 1;
        inverse ^= inverse << 2;
        inverse ^= inverse << 4;
        inverse ^= (inverse >> 7) * 0x09;
        let turned = inverse.rotate_left(1) ^ inverse.rotate_left(2) ^ inverse.rotate_left(3) ^ inverse.rotate_left(4);
        all[byte as usize] = inverse ^ turned ^ 0x63;
        if byte == 1 {
            return all;
        }
    }
}

pub fn encrypt(key: &[u8; 16], block: &mut [u8; 16]) {
    const ROUNDS: usize = 10;
    let mut key = Zeroizing::new(*key);
    let add = |key: &[u8; 16], block: &mut [u8; 16]| block.iter_mut().zip(key).for_each(|(to, from)| *to ^= from);
    let substitute = |byte: u8| BOX[usize::from(byte)];
    let mut mark = 1;
    for round in 1..=ROUNDS {
        add(&key, block);
        // Each row goes as many columns to the left as its number is.
        *block = core::array::from_fn(|at| substitute(block[5 * at % 16]));
        if round < ROUNDS {
            for column in block.as_chunks_mut::<4>().0 {
                let all = column.iter().fold(0, |all, byte| all ^ byte);
                let old = *column;
                *column = core::array::from_fn(|at| old[at] ^ all ^ twice(old[at] ^ old[(at + 1) % 4]));
            }
        }
        key[0] ^= mark;
        mark = twice(mark);
        for at in 0..16 {
            let other = if at < 4 { substitute(key[12 + (at + 1) % 4]) } else { key[at - 4] };
            key[at] ^= other;
        }
    }
    add(&key, block);
}

#[cfg(test)]
mod tests {
    use aes::{
        Aes128,
        cipher::{BlockCipherEncrypt as _, KeyInit as _},
    };
    use proptest::prelude::*;

    proptest! {
        #[test]
        fn any_block_is_the_one_of_the_usual_crate(key: [u8; 16], mut block: [u8; 16]) {
            let mut usual = block.into();
            Aes128::new(&key.into()).encrypt_block(&mut usual);
            super::encrypt(&key, &mut block);
            prop_assert_eq!(block, <[u8; 16]>::from(usual));
        }
    }
}
