// SPDX-License-Identifier: GPL-3.0-only

//! Passwords that a maker works out from the number of the tag. Both are as Momentum has them.

use core::array::from_fn;

/// Of an Amiibo.
pub fn amiibo(uid: &[u8; 7]) -> [u8; 4] {
    from_fn(|at| uid[at + 1] ^ uid[at + 3] ^ if at % 2 == 0 { 0xAA } else { 0x55 })
}

/// Of the filter of a Xiaomi air purifier.
pub fn xiaomi(uid: &[u8; 7]) -> [u8; 4] {
    let hash = sha1(uid);
    let start = usize::from(hash[0]);
    [0, 5, 13, 17].map(|step| hash[(start + step) % hash.len()])
}

/// Of so few bytes that they are one block.
fn sha1(bytes: &[u8; 7]) -> [u8; 20] {
    let mut words = [0; 80];
    let [a, b, c, d, e, f, g] = *bytes;
    words[0] = u32::from_be_bytes([a, b, c, d]);
    words[1] = u32::from_be_bytes([e, f, g, 0x80]);
    words[15] = bytes.len() as u32 * 8;
    for at in 16..80 {
        words[at] = (words[at - 3] ^ words[at - 8] ^ words[at - 14] ^ words[at - 16]).rotate_left(1);
    }

    const START: [u32; 5] = [0x6745_2301, 0xEFCD_AB89, 0x98BA_DCFE, 0x1032_5476, 0xC3D2_E1F0];
    let [mut a, mut b, mut c, mut d, mut e] = START;
    for (at, word) in words.into_iter().enumerate() {
        let (mixed, constant) = match at / 20 {
            0 => (b & c | !b & d, 0x5A82_7999),
            1 => (b ^ c ^ d, 0x6ED9_EBA1),
            2 => (b & c | b & d | c & d, 0x8F1B_BCDC),
            _ => (b ^ c ^ d, 0xCA62_C1D6_u32),
        };
        let next = a.rotate_left(5).wrapping_add(mixed).wrapping_add(e).wrapping_add(constant).wrapping_add(word);
        (a, b, c, d, e) = (next, a, b.rotate_left(30), c, d);
    }
    let sums = [a, b, c, d, e];
    let bytes: [[u8; 4]; 5] = from_fn(|at| START[at].wrapping_add(sums[at]).to_be_bytes());
    from_fn(|at| bytes[at / 4][at % 4])
}

#[cfg(test)]
mod tests {
    use super::*;

    const UID: [u8; 7] = [0x04, 0x11, 0x22, 0x33, 0x44, 0x55, 0x80];

    /// Worked out in Python, with the steps of Momentum.
    #[test]
    fn the_passwords_of_a_known_number() {
        assert_eq!(amiibo(&UID), [0x88, 0x33, 0xCC, 0x91]);
        assert_eq!(xiaomi(&UID), [0x0A, 0x86, 0xBE, 0x60]);
    }
}
