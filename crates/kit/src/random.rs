// SPDX-License-Identifier: GPL-3.0-only

/// Random numbers for games. The same start gives the same numbers, so a test and a picture come out the same every
/// time. They are not for a key or a password: for
/// those there is [`Device::random_bytes`](crate::Device::random_bytes).
#[derive(Clone, Debug)]
pub struct Random(u32);

impl Random {
    pub const fn new(start: u32) -> Self {
        // It would never leave zero.
        Self(if start == 0 { 0x9e37_79b9 } else { start })
    }

    /// Xorshift, with the steps of Marsaglia, "Xorshift RNGs", 2003.
    fn next(&mut self) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0
    }

    /// One of the numbers from 0 to `count - 1`, or 0 when there is none.
    pub fn below(&mut self, count: u32) -> u32 {
        ((u64::from(self.next()) * u64::from(count)) >> 32) as u32
    }

    pub fn shuffle<T>(&mut self, items: &mut [T]) {
        for at in (1..items.len()).rev() {
            items.swap(at, self.below(at as u32 + 1) as usize);
        }
    }
}
