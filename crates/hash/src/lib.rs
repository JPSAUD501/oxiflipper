// SPDX-License-Identifier: GPL-3.0-only

//! The sums of a whole file: [`Sha256`], [`Sha512`], [`Sha1`], [`Md5`], [`Crc32`] and [`Adler32`]. The bytes come in pieces of any size. Of
//! something short, [`sha256`], [`ripemd160`] and [`keccak256`] take all of it at once. The short sums at the end of a message are in `crates/signal`.
//!
//! SHA-256 is for the security key, for the keys of a tag that is looked for and for the modules of the firmware. The chip
//! has no peripheral for it, and the usual crate takes 7 KB there because it writes out every round. It does not branch on
//! what it is given.

#![no_std]
#![forbid(unsafe_code)]

mod adler32;
mod crc32;
mod keccak256;
mod md5;
mod ripemd160;
mod sha1;
mod sha512;

pub use adler32::Adler32;
pub use crc32::Crc32;
pub use keccak256::keccak256;
pub use md5::Md5;
pub use ripemd160::ripemd160;
pub use sha1::Sha1;
pub use sha512::Sha512;

const START: [u32; 8] =
    [0x6A09E667, 0xBB67AE85, 0x3C6EF372, 0xA54FF53A, 0x510E527F, 0x9B05688C, 0x1F83D9AB, 0x5BE0CD19];

const ROUNDS: [u32; 64] = [
    0x428A2F98, 0x71374491, 0xB5C0FBCF, 0xE9B5DBA5, 0x3956C25B, 0x59F111F1, 0x923F82A4, 0xAB1C5ED5, 0xD807AA98,
    0x12835B01, 0x243185BE, 0x550C7DC3, 0x72BE5D74, 0x80DEB1FE, 0x9BDC06A7, 0xC19BF174, 0xE49B69C1, 0xEFBE4786,
    0x0FC19DC6, 0x240CA1CC, 0x2DE92C6F, 0x4A7484AA, 0x5CB0A9DC, 0x76F988DA, 0x983E5152, 0xA831C66D, 0xB00327C8,
    0xBF597FC7, 0xC6E00BF3, 0xD5A79147, 0x06CA6351, 0x14292967, 0x27B70A85, 0x2E1B2138, 0x4D2C6DFC, 0x53380D13,
    0x650A7354, 0x766A0ABB, 0x81C2C92E, 0x92722C85, 0xA2BFE8A1, 0xA81A664B, 0xC24B8B70, 0xC76C51A3, 0xD192E819,
    0xD6990624, 0xF40E3585, 0x106AA070, 0x19A4C116, 0x1E376C08, 0x2748774C, 0x34B0BCB5, 0x391C0CB3, 0x4ED8AA4A,
    0x5B9CCA4F, 0x682E6FF3, 0x748F82EE, 0x78A5636F, 0x84C87814, 0x8CC70208, 0x90BEFFFA, 0xA4506CEB, 0xBEF9A3F7,
    0xC67178F2,
];

/// A hash of bytes that come in pieces.
#[derive(Clone)]
pub struct Sha256 {
    state: [u32; 8],
    block: [u8; 64],
    length: usize,
}

impl Default for Sha256 {
    fn default() -> Self {
        Self::new()
    }
}

impl Sha256 {
    pub const fn new() -> Self {
        Self { state: START, block: [0; 64], length: 0 }
    }

    pub fn update(&mut self, bytes: &[u8]) {
        let mut bytes = bytes;
        let begun = self.length % 64;
        self.length += bytes.len();
        if begun > 0 {
            let (now, rest) = bytes.split_at(bytes.len().min(64 - begun));
            self.block[begun..begun + now.len()].copy_from_slice(now);
            bytes = rest;
            if begun + now.len() < 64 {
                return;
            }
            compress(&mut self.state, &self.block);
        }
        let (blocks, rest) = bytes.as_chunks();
        blocks.iter().for_each(|block| compress(&mut self.state, block));
        self.block[..rest.len()].copy_from_slice(rest);
    }

    pub fn finish(mut self) -> [u8; 32] {
        let bits = 8 * self.length as u64;
        self.update(&[0x80]);
        while self.length % 64 != 56 {
            self.update(&[0]);
        }
        self.update(&bits.to_be_bytes());
        let mut digest = [0; 32];
        for (bytes, word) in digest.as_chunks_mut::<4>().0.iter_mut().zip(self.state) {
            *bytes = word.to_be_bytes();
        }
        digest
    }
}

fn compress(state: &mut [u32; 8], block: &[u8; 64]) {
    if cfg!(feature = "small") { round_by_round(state, block) } else { sixteen_at_a_time(state, block) }
}

fn round_by_round(state: &mut [u32; 8], block: &[u8; 64]) {
    let mut words = [0; 16];
    for (word, bytes) in words.iter_mut().zip(block.as_chunks().0) {
        *word = u32::from_be_bytes(*bytes);
    }
    let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = *state;
    for (round, constant) in ROUNDS.iter().enumerate() {
        let word = words[round % 16];
        let choice = (e & f) ^ (!e & g);
        let majority = (a & b) ^ (a & c) ^ (b & c);
        let first = h
            .wrapping_add(e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25))
            .wrapping_add(choice)
            .wrapping_add(*constant)
            .wrapping_add(word);
        let second = (a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22)).wrapping_add(majority);
        (h, g, f, e) = (g, f, e, d.wrapping_add(first));
        (d, c, b, a) = (c, b, a, first.wrapping_add(second));

        let (older, newer) = (words[(round + 1) % 16], words[(round + 14) % 16]);
        words[round % 16] = word
            .wrapping_add(older.rotate_right(7) ^ older.rotate_right(18) ^ (older >> 3))
            .wrapping_add(words[(round + 9) % 16])
            .wrapping_add(newer.rotate_right(17) ^ newer.rotate_right(19) ^ (newer >> 10));
    }
    for (word, new) in state.iter_mut().zip([a, b, c, d, e, f, g, h]) {
        *word = word.wrapping_add(new);
    }
}

/// Sixteen rounds are written out, and gone through four times. So every word has a register or a place of its own, and
/// nothing is moved from one round to the next. That takes 1 KB more than a loop over each round and a third of the time,
/// and a person waits for the hash of each part of the firmware that comes from the card.
fn sixteen_at_a_time(state: &mut [u32; 8], block: &[u8; 64]) {
    let mut words = [0; 16];
    for (word, bytes) in words.iter_mut().zip(block.as_chunks().0) {
        *word = u32::from_be_bytes(*bytes);
    }
    let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = *state;
    for (time, constants) in ROUNDS.as_chunks::<16>().0.iter().enumerate() {
        macro_rules! round {
            ($at:literal: $a:ident $b:ident $c:ident $d:ident $e:ident $f:ident $g:ident $h:ident) => {
                if time > 0 {
                    let (older, newer) = (words[($at + 1) % 16], words[($at + 14) % 16]);
                    words[$at] = words[$at]
                        .wrapping_add(older.rotate_right(7) ^ older.rotate_right(18) ^ (older >> 3))
                        .wrapping_add(words[($at + 9) % 16])
                        .wrapping_add(newer.rotate_right(17) ^ newer.rotate_right(19) ^ (newer >> 10));
                }
                // The three turns of each are the same as these, with one instruction less.
                let first = $h
                    .wrapping_add(($e ^ $e.rotate_right(5) ^ $e.rotate_right(19)).rotate_right(6))
                    .wrapping_add($g ^ ($e & ($f ^ $g)))
                    .wrapping_add(constants[$at])
                    .wrapping_add(words[$at]);
                $d = $d.wrapping_add(first);
                $h = first
                    .wrapping_add(($a ^ $a.rotate_right(11) ^ $a.rotate_right(20)).rotate_right(2))
                    .wrapping_add(($a & $b) | ($c & ($a | $b)));
            };
        }
        round!(0: a b c d e f g h);
        round!(1: h a b c d e f g);
        round!(2: g h a b c d e f);
        round!(3: f g h a b c d e);
        round!(4: e f g h a b c d);
        round!(5: d e f g h a b c);
        round!(6: c d e f g h a b);
        round!(7: b c d e f g h a);
        round!(8: a b c d e f g h);
        round!(9: h a b c d e f g);
        round!(10: g h a b c d e f);
        round!(11: f g h a b c d e);
        round!(12: e f g h a b c d);
        round!(13: d e f g h a b c);
        round!(14: c d e f g h a b);
        round!(15: b c d e f g h a);
    }
    for (word, new) in state.iter_mut().zip([a, b, c, d, e, f, g, h]) {
        *word = word.wrapping_add(new);
    }
}

/// The hash of the parts, one after the other.
pub fn sha256(parts: &[&[u8]]) -> [u8; 32] {
    let mut hash = Sha256::new();
    parts.iter().for_each(|part| hash.update(part));
    hash.finish()
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;
    use sha2::Digest;

    use super::*;

    proptest! {
        #[test]
        fn the_small_way_gives_what_the_fast_one_does(state: [u32; 8], block in prop::array::uniform32(any::<[u8; 2]>())) {
            let (mut small, mut fast) = (state, state);
            let block = block.as_flattened().try_into().expect("64 bytes");
            round_by_round(&mut small, block);
            sixteen_at_a_time(&mut fast, block);
            prop_assert_eq!(small, fast);
        }

        #[test]
        fn the_hash_is_that_of_another_program(bytes in prop::collection::vec(any::<u8>(), 0..300), cut in 0usize..300) {
            let (first, second) = bytes.split_at(cut.min(bytes.len()));
            prop_assert_eq!(sha256(&[first, second]), <[u8; 32]>::from(sha2::Sha256::digest(&bytes)));
        }
    }
}
