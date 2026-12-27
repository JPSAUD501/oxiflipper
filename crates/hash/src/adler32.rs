// SPDX-License-Identifier: GPL-3.0-only

/// The sum at the end of a stream of zlib (RFC 1950), as a PNG has one.
#[derive(Clone, Copy, Debug)]
pub struct Adler32 {
    bytes: u32,
    sums: u32,
}

/// The largest prime under 2^16.
const PRIME: u32 = 65_521;

impl Default for Adler32 {
    fn default() -> Self {
        Self::new()
    }
}

impl Adler32 {
    pub const fn new() -> Self {
        Self { bytes: 1, sums: 0 }
    }

    pub fn add(&mut self, bytes: &[u8]) {
        for byte in bytes {
            self.bytes = (self.bytes + u32::from(*byte)) % PRIME;
            self.sums = (self.sums + self.bytes) % PRIME;
        }
    }

    pub const fn sum(&self) -> u32 {
        self.sums << 16 | self.bytes
    }
}
