// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::Crc;
use oxiflipper_stays::Stays;

/// The number that a key of Dallas has from the factory, in the order in which it is sent, shown and kept: its family,
/// a serial number of six bytes, and a check.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Rom(pub [u8; 8]);

const CRC: Crc = Crc { width: 8, polynomial: 0x31, start: 0, is_reflected: true, flip: 0 };

impl Rom {
    pub(crate) const BITS: u8 = 64;

    /// One of its bits, in the order in which they go over the wire.
    pub(crate) const fn bit(self, at: u8) -> bool {
        u64::from_le_bytes(self.0) >> at & 1 == 1
    }

    pub const fn family(self) -> u8 {
        self.0[0]
    }

    pub const fn serial(self) -> [u8; 6] {
        let [_, serial @ .., _] = self.0;
        serial
    }

    pub const fn check(self) -> u8 {
        self.0[7]
    }

    /// The check that belongs to the rest of it.
    pub fn right_check(self) -> u8 {
        let [data @ .., _] = self.0;
        CRC.of(&data) as u8
    }

    pub fn is_right(self) -> bool {
        self.check() == self.right_check()
    }

    /// The same with the right check.
    pub fn corrected(mut self) -> Self {
        self.0[7] = self.right_check();
        self
    }
}
