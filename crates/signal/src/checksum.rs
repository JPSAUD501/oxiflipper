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
        if self.width == 16 && self.polynomial == CCITT {
            return self.ccitt(bytes) ^ self.flip;
        }
        let top = 1 << (self.width - 1);
        let mask = top | (top - 1);
        let mut rest = self.start & mask;
        let mut at = 0;
        while at < bytes.len() {
            let mut byte = if self.is_reflected { bytes[at].reverse_bits() } else { bytes[at] };
            at += 1;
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

    /// The eight steps of a byte at once, as the standards of cards write it down. A card has little time to answer.
    const fn ccitt(&self, bytes: &[u8]) -> u16 {
        let mut at = 0;
        if self.is_reflected {
            let mut rest = self.start.reverse_bits();
            while at < bytes.len() {
                let turn = rest as u8 ^ bytes[at];
                let turn = (turn ^ turn << 4) as u16;
                rest = rest >> 8 ^ turn << 8 ^ turn << 3 ^ turn >> 4;
                at += 1;
            }
            return rest;
        }
        let mut rest = self.start;
        while at < bytes.len() {
            let turn = (rest >> 8) as u8 ^ bytes[at];
            let turn = (turn ^ turn >> 4) as u16;
            rest = rest << 8 ^ turn << 12 ^ turn << 5 ^ turn;
            at += 1;
        }
        rest
    }
}

/// A sum where each bit has a key, and the keys of the bits that are 1 are combined. Weather sensors use it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Digest {
    /// 8 or 16, or anything between them.
    pub width: u32,
    /// What goes into the key when a 1 falls out of it, on the way from one bit to the next.
    pub generator: u16,
    /// That of the first bit.
    pub key: u16,
    /// Whether it goes from the last bit to the first one, with a key that moves left and not right.
    pub is_reflected: bool,
}

impl Digest {
    pub const fn of(&self, bytes: &[u8]) -> u16 {
        let top = 1 << (self.width - 1);
        let mask = top | (top - 1);
        let (mut sum, mut key) = (0, self.key & mask);
        let mut at = 0;
        while at < bytes.len() {
            let mut byte = if self.is_reflected { bytes[bytes.len() - 1 - at].reverse_bits() } else { bytes[at] };
            let mut bit = 0;
            while bit < 8 {
                if byte & 0x80 != 0 {
                    sum ^= key;
                }
                let is_out = key & if self.is_reflected { top } else { 1 } != 0;
                key = if self.is_reflected { key << 1 & mask } else { key >> 1 };
                if is_out {
                    key ^= self.generator & mask;
                }
                byte <<= 1;
                bit += 1;
            }
            at += 1;
        }
        sum
    }
}
