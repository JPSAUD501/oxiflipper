// SPDX-License-Identifier: GPL-3.0-only

/// The sum that gzip, DFU files and packages use.
#[derive(Clone, Copy, Debug)]
pub struct Crc(u32);

/// For half a byte. One for a whole byte has 1 KB, and both programs of an update count each hundred bytes.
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

impl Default for Crc {
    fn default() -> Self {
        Self::new()
    }
}

impl Crc {
    pub const fn new() -> Self {
        Self(u32::MAX)
    }

    pub fn of(bytes: &[u8]) -> u32 {
        let mut crc = Self::new();
        crc.add(bytes);
        crc.sum()
    }

    pub fn add(&mut self, bytes: &[u8]) {
        for byte in bytes {
            self.0 ^= u32::from(*byte);
            for _ in 0..2 {
                self.0 = TABLE[(self.0 & 15) as usize] ^ self.0 >> 4;
            }
        }
    }

    pub const fn sum(&self) -> u32 {
        !self.0
    }
}
