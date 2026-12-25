// SPDX-License-Identifier: GPL-3.0-only

/// Chance that is the same each time, so what is recorded is too.
pub struct Chance(u64);

impl Chance {
    pub fn new(seed: u64) -> Self {
        Self(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }

    pub fn below(&mut self, most: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        ((self.0 >> 11) % most as u64) as usize
    }

    pub fn is_one_in(&mut self, number: usize) -> bool {
        self.below(number) == 0
    }

    pub fn one_of<T: Copy>(&mut self, items: &[T]) -> T {
        items[self.below(items.len())]
    }

    pub fn bytes(&mut self, length: usize) -> Vec<u8> {
        (0..length).map(|_| self.below(256) as u8).collect()
    }
}

/// How many made-up cases to record: `usual`, or `MANY` for a run whose files are not kept.
pub fn how_many(usual: usize) -> u64 {
    match std::env::var("MANY") {
        Ok(number) => number.parse().expect("MANY is a number"),
        Err(_) => usual as u64,
    }
}
