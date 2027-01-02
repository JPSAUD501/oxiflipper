// SPDX-License-Identifier: GPL-3.0-only

//! What a hash makes of a text, written as Momentum's app writes it.

use core::{array, fmt::Write as _};

use md2::{Digest as _, Md2};
use oxiflipper_hash::{Md5, Sha1};

use crate::{bytes::Bytes, method::Method, sha2};

/// None for a method that is no hash. `key` is for SipHash, the only one that has a key.
#[inline(never)] // Its tables of words are on the stack.
pub fn hash(method: Method, key: &[u8; 16], text: &[u8], out: &mut Bytes) -> Option<()> {
    match method {
        Method::Blake2s => out.hex(&blake2s(text)),
        Method::Fnv1a => write!(out, "0x{:08x}", fnv_1a(text)).ok()?,
        Method::Md2 => out.hex(&Md2::digest(text)),
        Method::Md5 => {
            let mut hash = Md5::new();
            hash.add(text);
            out.hex(&hash.sum());
        }
        Method::Murmur3 => write!(out, "{}", murmur_3(text)).ok()?,
        Method::Sha1 => {
            let mut hash = Sha1::new();
            hash.update(text);
            out.hex(&hash.finish());
        }
        Method::Sha224 => out.hex(&sha2::sha224(text)),
        Method::Sha256 => out.hex(&sha2::sha256(text)),
        Method::Sha384 => out.hex(&sha2::sha384(text)),
        Method::Sha512 => out.hex(&sha2::sha512(text)),
        Method::SipHash => out.hex(&sip_hash(key, text).to_le_bytes()),
        Method::XxHash64 => write!(out, "{:016X}", xx_hash_64(text)).ok()?,
        _ => return None,
    }
    Some(())
}

/// The first bytes of a piece. What is missing is 0.
fn first<const SIZE: usize>(piece: &[u8]) -> [u8; SIZE] {
    array::from_fn(|at| piece.get(at).copied().unwrap_or(0))
}

/// Which word goes where in each round of BLAKE2.
const ORDERS: [[u8; 16]; 10] = [
    [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15],
    [14, 10, 4, 8, 9, 15, 13, 6, 1, 12, 0, 2, 11, 7, 5, 3],
    [11, 8, 12, 0, 5, 2, 15, 13, 10, 14, 3, 6, 7, 1, 9, 4],
    [7, 9, 3, 1, 13, 12, 11, 14, 2, 6, 5, 10, 4, 0, 15, 8],
    [9, 0, 5, 7, 2, 4, 10, 15, 14, 1, 11, 12, 6, 8, 3, 13],
    [2, 12, 6, 10, 0, 11, 8, 3, 4, 13, 7, 5, 15, 14, 1, 9],
    [12, 5, 1, 15, 14, 13, 4, 10, 0, 7, 6, 3, 9, 2, 8, 11],
    [13, 11, 7, 14, 12, 1, 3, 9, 5, 0, 15, 4, 8, 6, 2, 10],
    [6, 15, 14, 9, 11, 3, 0, 8, 12, 2, 13, 7, 1, 4, 10, 5],
    [10, 2, 8, 4, 7, 6, 1, 5, 15, 11, 9, 14, 3, 12, 13, 0],
];

/// The columns, and then the diagonals.
const QUARTERS: [[usize; 4]; 8] = [
    [0, 4, 8, 12],
    [1, 5, 9, 13],
    [2, 6, 10, 14],
    [3, 7, 11, 15],
    [0, 5, 10, 15],
    [1, 6, 11, 12],
    [2, 7, 8, 13],
    [3, 4, 9, 14],
];

/// BLAKE2s with 32 bytes and no key, from RFC 7693.
fn blake2s(text: &[u8]) -> [u8; 32] {
    let start = sha2::roots();
    let mut state = start;
    // How long the result is, no key, and one of one: it is not part of a tree.
    state[0] ^= 0x0101_0020;
    let last = text.len().saturating_sub(1) / 64;
    for block in 0..=last {
        let piece = &text[block * 64..];
        let words: [u32; 16] = array::from_fn(|at| u32::from_le_bytes(first(piece.get(4 * at..).unwrap_or(&[]))));
        let mut work: [u32; 16] = array::from_fn(|at| if at < 8 { state[at] } else { start[at - 8] });
        work[12] ^= if block == last { text.len() } else { 64 * (block + 1) } as u32;
        if block == last {
            work[14] = !work[14];
        }
        for order in ORDERS {
            for ([a, b, c, d], [first, second]) in QUARTERS.into_iter().zip(order.as_chunks::<2>().0) {
                for (word, by) in [(first, [16, 12]), (second, [8, 7])] {
                    work[a] = work[a].wrapping_add(work[b]).wrapping_add(words[usize::from(*word)]);
                    work[d] = (work[d] ^ work[a]).rotate_right(by[0]);
                    work[c] = work[c].wrapping_add(work[d]);
                    work[b] = (work[b] ^ work[c]).rotate_right(by[1]);
                }
            }
        }
        for (at, word) in state.iter_mut().enumerate() {
            *word ^= work[at] ^ work[at + 8];
        }
    }
    array::from_fn(|at| state[at / 4].to_le_bytes()[at % 4])
}

fn fnv_1a(text: &[u8]) -> u32 {
    text.iter().fold(0x811C_9DC5, |hash, byte| (hash ^ u32::from(*byte)).wrapping_mul(0x0100_0193))
}

/// The one of 32 bits, which starts at 0.
fn murmur_3(text: &[u8]) -> u32 {
    let mix = |word: u32| word.wrapping_mul(0xCC9E_2D51).rotate_left(15).wrapping_mul(0x1B87_3593);
    let mut hash = 0_u32;
    for piece in text.chunks(4) {
        hash ^= mix(u32::from_le_bytes(first(piece)));
        if piece.len() == 4 {
            hash = hash.rotate_left(13).wrapping_mul(5).wrapping_add(0xE654_6B64);
        }
    }
    hash ^= text.len() as u32;
    hash = (hash ^ (hash >> 16)).wrapping_mul(0x85EB_CA6B);
    hash = (hash ^ (hash >> 13)).wrapping_mul(0xC2B2_AE35);
    hash ^ (hash >> 16)
}

fn sip_rounds([a, b, c, d]: &mut [u64; 4], count: usize) {
    for _ in 0..count {
        (*a, *c) = (a.wrapping_add(*b), c.wrapping_add(*d));
        (*b, *d) = (b.rotate_left(13) ^ *a, d.rotate_left(16) ^ *c);
        *a = a.rotate_left(32);
        (*c, *a) = (c.wrapping_add(*b), a.wrapping_add(*d));
        (*b, *d) = (b.rotate_left(17) ^ *c, d.rotate_left(21) ^ *a);
        *c = c.rotate_left(32);
    }
}

/// SipHash-2-4 with 64 bits.
fn sip_hash(key: &[u8; 16], text: &[u8]) -> u64 {
    let (one, two) = (u64::from_le_bytes(first(key)), u64::from_le_bytes(first(&key[8..])));
    let mut state = [
        one ^ 0x736F_6D65_7073_6575,
        two ^ 0x646F_7261_6E64_6F6D,
        one ^ 0x6C79_6765_6E65_7261,
        two ^ 0x7465_6462_7974_6573,
    ];
    let (words, rest) = text.as_chunks::<8>();
    // The last word has what is left, and in its top byte how long all of it was.
    let last = u64::from_le_bytes(first(rest)) | (text.len() as u64) << 56;
    for word in words.iter().map(|word| u64::from_le_bytes(*word)).chain([last]) {
        state[3] ^= word;
        sip_rounds(&mut state, 2);
        state[0] ^= word;
    }
    state[2] ^= 0xFF;
    sip_rounds(&mut state, 4);
    state.into_iter().fold(0, |all, word| all ^ word)
}

const PRIMES: [u64; 5] =
    [0x9E37_79B1_85EB_CA87, 0xC2B2_AE3D_27D4_EB4F, 0x1656_67B1_9E37_79F9, 0x85EB_CA77_C2B2_AE63, 0x27D4_EB2F_1656_67C5];

/// The one of 64 bits, which starts at 0.
fn xx_hash_64(text: &[u8]) -> u64 {
    let [one, two, three, four, five] = PRIMES;
    let round = |lane: u64, word: u64| lane.wrapping_add(word.wrapping_mul(two)).rotate_left(31).wrapping_mul(one);
    let (stripes, mut rest) = text.as_chunks::<32>();
    let mut hash = five;
    if !stripes.is_empty() {
        let mut lanes = [one.wrapping_add(two), two, 0, one.wrapping_neg()];
        for stripe in stripes {
            for (lane, word) in lanes.iter_mut().zip(stripe.as_chunks().0) {
                *lane = round(*lane, u64::from_le_bytes(*word));
            }
        }
        let turned = lanes.into_iter().zip([1, 7, 12, 18]).map(|(lane, by)| lane.rotate_left(by));
        hash = turned.fold(0, u64::wrapping_add);
        for lane in lanes {
            hash = (hash ^ round(0, lane)).wrapping_mul(one).wrapping_add(four);
        }
    }
    hash = hash.wrapping_add(text.len() as u64);
    while let Some((word, after)) = rest.split_first_chunk::<8>() {
        hash = (hash ^ round(0, u64::from_le_bytes(*word))).rotate_left(27).wrapping_mul(one).wrapping_add(four);
        rest = after;
    }
    if let Some((word, after)) = rest.split_first_chunk::<4>() {
        let word = u64::from(u32::from_le_bytes(*word));
        hash = (hash ^ word.wrapping_mul(one)).rotate_left(23).wrapping_mul(two).wrapping_add(three);
        rest = after;
    }
    for byte in rest {
        hash = (hash ^ u64::from(*byte).wrapping_mul(five)).rotate_left(11).wrapping_mul(one);
    }
    hash = (hash ^ (hash >> 33)).wrapping_mul(two);
    hash = (hash ^ (hash >> 29)).wrapping_mul(three);
    hash ^ (hash >> 32)
}
