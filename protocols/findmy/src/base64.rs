// SPDX-License-Identifier: GPL-3.0-only

use core::fmt::{self, Display, Write};

const DIGITS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Shows bytes as Base64.
pub struct Base64<'a>(pub &'a [u8]);

impl Display for Base64<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for bytes in self.0.chunks(3) {
            let group = bytes.iter().zip([16, 8, 0]).fold(0, |group, (byte, shift)| group | u32::from(*byte) << shift);
            for (at, shift) in [18, 12, 6, 0].into_iter().enumerate() {
                let digit = DIGITS[(group >> shift & 63) as usize];
                f.write_char(if at <= bytes.len() { char::from(digit) } else { '=' })?;
            }
        }
        Ok(())
    }
}

/// How many bytes the text is, and the ones that there is room for. None when it is not Base64. It may leave out the `=`
/// at the end.
pub fn decode<const ROOM: usize>(text: &str) -> Option<([u8; ROOM], usize)> {
    let digits = text.trim_end_matches('=');
    if digits.len() % 4 == 1 || text.len() - digits.len() > 2 {
        return None;
    }
    let mut bytes = [0; ROOM];
    let mut length = 0;
    let (mut group, mut bits) = (0, 0);
    for digit in digits.bytes() {
        let value = DIGITS.iter().position(|known| *known == digit)?;
        group = group << 6 | value;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            if let Some(byte) = bytes.get_mut(length) {
                *byte = (group >> bits & 0xFF) as u8;
            }
            length += 1;
        }
    }
    Some((bytes, length))
}
