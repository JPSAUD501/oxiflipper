// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::Crc;

use crate::Frame;

/// The two bytes at the end of a frame that say whether the others came through.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Checksum {
    /// ISO14443 type A.
    A,
    /// ISO14443 type B, and ISO15693.
    B,
    /// FeliCa, which counts it from the length on, without the two bytes before that.
    F,
    /// PicoPass.
    Picopass,
}

impl Checksum {
    pub fn of(self, bytes: &[u8]) -> [u8; 2] {
        let crc = Crc { width: 16, polynomial: 0x1021, start: 0, is_reflected: true, flip: 0 };
        match self {
            Self::A => Crc { start: 0xC6C6, ..crc }.of(bytes).to_le_bytes(),
            Self::B => Crc { start: 0xFFFF, flip: 0xFFFF, ..crc }.of(bytes).to_le_bytes(),
            // Momentum starts with 0xE012, which is this one backwards.
            Self::Picopass => Crc { start: 0x4807, ..crc }.of(bytes).to_le_bytes(),
            Self::F => Crc { is_reflected: false, ..crc }.of(bytes).to_be_bytes(),
        }
    }
}

impl Frame {
    pub fn push_checksum(&mut self, checksum: Checksum) {
        let end = checksum.of(self.bytes());
        self.extend(&end);
    }

    /// What comes before the checksum, when that is right.
    pub fn checked(&self, checksum: Checksum) -> Option<&[u8]> {
        let (bytes, end) = self.bytes().split_last_chunk::<2>()?;
        (self.is_whole() && !bytes.is_empty() && checksum.of(bytes) == *end).then_some(bytes)
    }
}
