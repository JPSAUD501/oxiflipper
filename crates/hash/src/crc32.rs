// SPDX-License-Identifier: GPL-3.0-only

/// The sum that gzip, PNG and DFU files and our packages use. It only tells an accident, and nobody's intention.
#[derive(Clone, Copy, Debug)]
pub struct Crc32(u32);

/// For four bits at a time. A table for eight would be 1 KB, and the updater has no room for that.
const TABLE: [u32; 16] = {
    let mut table = [0; 16];
    let mut at = 0;
    while at < 16 {
        let mut value = at as u32;
        let mut bit = 0;
        while bit < 4 {
            value = if value & 1 == 1 { value >> 1 ^ 0xedb8_8320 } else { value >> 1 };
            bit += 1;
        }
        table[at] = value;
        at += 1;
    }
    table
};

impl Default for Crc32 {
    fn default() -> Self {
        Self::new()
    }
}

impl Crc32 {
    pub const fn new() -> Self {
        Self(u32::MAX)
    }

    pub fn of(bytes: &[u8]) -> u32 {
        let mut crc = Self::new();
        crc.add(bytes);
        crc.sum()
    }

    pub fn add(&mut self, bytes: &[u8]) {
        let half = |sum: u32| sum >> 4 ^ TABLE[sum as usize & 15];
        for byte in bytes {
            self.0 = half(half(self.0 ^ u32::from(*byte)));
        }
    }

    pub const fn sum(&self) -> u32 {
        !self.0
    }
}
