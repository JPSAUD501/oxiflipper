// SPDX-License-Identifier: GPL-3.0-only

//! How Bitcoin writes bytes: without the letters that look alike, and with four bytes at the end that tell when one of
//! them is wrong.

use oxiflipper_hash::sha256;
use zeroize::Zeroizing;

use crate::secret::Secret;

const LETTERS: &[u8; 58] = b"123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz";
/// As many bytes as a key of BIP32 has, with the four that check it.
const MOST: usize = 82;
/// As many letters as those bytes can take.
pub const LETTERS_AT_MOST: usize = 112;

/// The parts one after the other, which are at most 78 bytes.
pub fn text(parts: &[&[u8]]) -> Secret<LETTERS_AT_MOST> {
    let mut bytes = Zeroizing::new([0; MOST]);
    let mut count = 0;
    let check = Zeroizing::new(sha256(&[&sha256(parts)]));
    for byte in parts.iter().flat_map(|part| part.iter()).chain(&check[..4]).take(MOST) {
        bytes[count] = *byte;
        count += 1;
    }
    // The digits come from the last one on.
    let mut digits = Zeroizing::new([0_u8; LETTERS_AT_MOST]);
    let mut from = LETTERS_AT_MOST;
    let zeros = bytes[..count].iter().take_while(|byte| **byte == 0).count();
    for byte in &bytes[zeros..count] {
        let mut carry = u32::from(*byte);
        for digit in digits[from..].iter_mut().rev() {
            carry += u32::from(*digit) << 8;
            *digit = (carry % 58) as u8;
            carry /= 58;
        }
        while carry > 0 && from > 0 {
            from -= 1;
            digits[from] = (carry % 58) as u8;
            carry /= 58;
        }
    }
    let mut text = Secret::new();
    // A zero in front is a "1", which is the digit for it.
    for digit in core::iter::repeat_n(&0, zeros).chain(&digits[from..]) {
        let letter = LETTERS[usize::from(*digit)];
        text.push(char::from(letter).encode_utf8(&mut [0; 4]));
    }
    text
}
