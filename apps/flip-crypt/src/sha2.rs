// SPDX-License-Identifier: GPL-3.0-only

//! The SHA-2 family, from FIPS 180-4. The usual crate writes out every round and takes 37 KB on the chip. It is as small
//! as this one only with a flag for the compiler, which every way to build an app would have to repeat, and nothing says
//! so when one forgets it. The tables of the shorter two are the upper half of these, so one is enough for all four.

use core::array;

/// The first 64 bits after the point of the cube roots of the first 80 primes.
const ROUNDS: [u64; 80] = [
    0x428A2F98D728AE22,
    0x7137449123EF65CD,
    0xB5C0FBCFEC4D3B2F,
    0xE9B5DBA58189DBBC,
    0x3956C25BF348B538,
    0x59F111F1B605D019,
    0x923F82A4AF194F9B,
    0xAB1C5ED5DA6D8118,
    0xD807AA98A3030242,
    0x12835B0145706FBE,
    0x243185BE4EE4B28C,
    0x550C7DC3D5FFB4E2,
    0x72BE5D74F27B896F,
    0x80DEB1FE3B1696B1,
    0x9BDC06A725C71235,
    0xC19BF174CF692694,
    0xE49B69C19EF14AD2,
    0xEFBE4786384F25E3,
    0x0FC19DC68B8CD5B5,
    0x240CA1CC77AC9C65,
    0x2DE92C6F592B0275,
    0x4A7484AA6EA6E483,
    0x5CB0A9DCBD41FBD4,
    0x76F988DA831153B5,
    0x983E5152EE66DFAB,
    0xA831C66D2DB43210,
    0xB00327C898FB213F,
    0xBF597FC7BEEF0EE4,
    0xC6E00BF33DA88FC2,
    0xD5A79147930AA725,
    0x06CA6351E003826F,
    0x142929670A0E6E70,
    0x27B70A8546D22FFC,
    0x2E1B21385C26C926,
    0x4D2C6DFC5AC42AED,
    0x53380D139D95B3DF,
    0x650A73548BAF63DE,
    0x766A0ABB3C77B2A8,
    0x81C2C92E47EDAEE6,
    0x92722C851482353B,
    0xA2BFE8A14CF10364,
    0xA81A664BBC423001,
    0xC24B8B70D0F89791,
    0xC76C51A30654BE30,
    0xD192E819D6EF5218,
    0xD69906245565A910,
    0xF40E35855771202A,
    0x106AA07032BBD1B8,
    0x19A4C116B8D2D0C8,
    0x1E376C085141AB53,
    0x2748774CDF8EEB99,
    0x34B0BCB5E19B48A8,
    0x391C0CB3C5C95A63,
    0x4ED8AA4AE3418ACB,
    0x5B9CCA4F7763E373,
    0x682E6FF3D6B2B8A3,
    0x748F82EE5DEFB2FC,
    0x78A5636F43172F60,
    0x84C87814A1F0AB72,
    0x8CC702081A6439EC,
    0x90BEFFFA23631E28,
    0xA4506CEBDE82BDE9,
    0xBEF9A3F7B2C67915,
    0xC67178F2E372532B,
    0xCA273ECEEA26619C,
    0xD186B8C721C0C207,
    0xEADA7DD6CDE0EB1E,
    0xF57D4F7FEE6ED178,
    0x06F067AA72176FBA,
    0x0A637DC5A2C898A6,
    0x113F9804BEF90DAE,
    0x1B710B35131C471B,
    0x28DB77F523047D84,
    0x32CAAB7B40C72493,
    0x3C9EBE0A15C9BEBC,
    0x431D67C49C100D4C,
    0x4CC5D4BECB3E42B6,
    0x597F299CFC657E2A,
    0x5FCB6FAB3AD6FAEC,
    0x6C44198C4A475817,
];

/// The same of the square roots of the first 8 primes.
const ROOTS: [u64; 8] = [
    0x6A09E667F3BCC908,
    0xBB67AE8584CAA73B,
    0x3C6EF372FE94F82B,
    0xA54FF53A5F1D36F1,
    0x510E527FADE682D1,
    0x9B05688C2B3E6C1F,
    0x1F83D9ABFB41BD6B,
    0x5BE0CD19137E2179,
];

/// And of the next 8.
const NEXT_ROOTS: [u64; 8] = [
    0xCBBB9D5DC1059ED8,
    0x629A292A367CD507,
    0x9159015A3070DD17,
    0x152FECD8F70E5939,
    0x67332667FFC00B31,
    0x8EB44A8768581511,
    0xDB0C2E0D64F98FA7,
    0x47B5481DBEFA4FA4,
];

const fn upper(number: u64) -> u32 {
    (number >> 32) as u32
}

/// Both halves of the family do the same, with words of another size that turn by other numbers. The shorter one of each
/// half only leaves out the end, so there is one function for two.
macro_rules! family {
    ($name:ident, $word:ty, $rounds:literal, $cut:expr, $sums:expr, $mixes:expr) => {
        fn $name(start: [$word; 8], text: &[u8]) -> [u8; 8 * size_of::<$word>()] {
            const SIZE: usize = size_of::<$word>();
            const BLOCK: usize = 16 * SIZE;
            let bits = 8 * text.len() as u64;
            // After the text come one bit, and its length at the end of a block. That has room for two words.
            let whole = (text.len() + 1 + 2 * SIZE).next_multiple_of(BLOCK);
            let byte = |at: usize| match text.get(at) {
                Some(byte) => *byte,
                None if at == text.len() => 0x80,
                None if at + 8 >= whole => (bits >> (8 * (whole - 1 - at))) as u8,
                None => 0,
            };
            let turn = |word: $word, by: [u32; 3]| {
                word.rotate_right(by[0]) ^ word.rotate_right(by[1]) ^ word.rotate_right(by[2])
            };
            let mix = |word: $word, by: [u32; 3]| word.rotate_right(by[0]) ^ word.rotate_right(by[1]) ^ (word >> by[2]);
            let ([second_turn, first_turn], [older_mix, newer_mix]) = ($sums, $mixes);

            let mut state = start;
            for block in (0..whole).step_by(BLOCK) {
                let mut words: [$word; 16] = array::from_fn(|word| {
                    let from = block + word * SIZE;
                    (from..from + SIZE).fold(0, |word, at| word << 8 | <$word>::from(byte(at)))
                });
                let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = state;
                for (round, constant) in ROUNDS.into_iter().take($rounds).enumerate() {
                    let word = words[round % 16];
                    let first = h
                        .wrapping_add(turn(e, first_turn))
                        .wrapping_add((e & f) ^ (!e & g))
                        .wrapping_add($cut(constant))
                        .wrapping_add(word);
                    let second = turn(a, second_turn).wrapping_add((a & b) ^ (a & c) ^ (b & c));
                    (h, g, f, e) = (g, f, e, d.wrapping_add(first));
                    (d, c, b, a) = (c, b, a, first.wrapping_add(second));
                    words[round % 16] = word
                        .wrapping_add(mix(words[(round + 1) % 16], older_mix))
                        .wrapping_add(words[(round + 9) % 16])
                        .wrapping_add(mix(words[(round + 14) % 16], newer_mix));
                }
                for (word, new) in state.iter_mut().zip([a, b, c, d, e, f, g, h]) {
                    *word = word.wrapping_add(new);
                }
            }
            array::from_fn(|at| state[at / SIZE].to_be_bytes()[at % SIZE])
        }
    };
}

family!(short, u32, 64, upper, [[2, 13, 22], [6, 11, 25]], [[7, 18, 3], [17, 19, 10]]);
family!(long, u64, 80, core::convert::identity, [[28, 34, 39], [14, 18, 41]], [[1, 8, 7], [19, 61, 6]]);

pub fn sha224(text: &[u8]) -> [u8; 28] {
    let whole = short(NEXT_ROOTS.map(|root| root as u32), text);
    array::from_fn(|at| whole[at])
}

pub fn sha256(text: &[u8]) -> [u8; 32] {
    short(ROOTS.map(upper), text)
}

pub fn sha384(text: &[u8]) -> [u8; 48] {
    let whole = long(NEXT_ROOTS, text);
    array::from_fn(|at| whole[at])
}

pub fn sha512(text: &[u8]) -> [u8; 64] {
    long(ROOTS, text)
}

/// Where BLAKE2s starts, too.
pub fn roots() -> [u32; 8] {
    ROOTS.map(upper)
}
