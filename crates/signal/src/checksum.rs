// SPDX-License-Identifier: GPL-3.0-only

/// A cyclic redundancy check of 1 to 16 bits, with the numbers that catalogs give for it.
///
/// Upstream writes some of these down reversed. The start of ISO 14443-3 A is `0x6363` there and `0xC6C6` here.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Crc {
    pub width: u32,
    pub polynomial: u16,
    pub start: u16,
    /// Whether each byte goes in with its lowest bit first, and the result comes out turned around too.
    pub is_reflected: bool,
    /// What the result is combined with at the end.
    pub flip: u16,
}

/// The polynomial of nearly every check of 16 bits here.
const CCITT: u16 = 0x1021;

impl Crc {
    // Bit by bit: what is checked this way is short, and a table would cost up to half a kilobyte for each polynomial.
    pub const fn of(&self, bytes: &[u8]) -> u16 {
        let top = 1 << (self.width - 1);
        let mask = top | (top - 1);
        let mut rest = self.start & mask;
        let mut at = 0;
        while at < bytes.len() {
            let mut byte = if self.is_reflected { bytes[at].reverse_bits() } else { bytes[at] };
            at += 1;
            if self.width == 16 && self.polynomial == CCITT {
                // The eight steps at once, as the standards of cards write it down. A card has little time to answer.
                let mut turn = rest >> 8 ^ byte as u16;
                turn ^= turn >> 4;
                rest = rest << 8 ^ turn << 12 ^ turn << 5 ^ turn;
                continue;
            }
            let mut bit = 0;
            while bit < 8 {
                let is_set = (rest & top != 0) != (byte & 0x80 != 0);
                rest = rest << 1 & mask;
                if is_set {
                    rest ^= self.polynomial;
                }
                byte <<= 1;
                bit += 1;
            }
        }
        let rest = if self.is_reflected { rest.reverse_bits() >> (16 - self.width) } else { rest };
        rest ^ self.flip
    }
}
