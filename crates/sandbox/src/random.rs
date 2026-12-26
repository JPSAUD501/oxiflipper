// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_hash::sha256;

/// The random bytes of one app, as many as it asks for. They come from a seed that the chip gave when the app opened, so an
/// app cannot use up what the keys of the device are made of, and does not wait for the chip.
pub struct Numbers([u8; 32]);

impl Numbers {
    /// `seed` is new for each app that opens, and nobody can guess it.
    pub const fn new(seed: [u8; 32]) -> Self {
        Self(seed)
    }

    pub fn fill(&mut self, into: &mut [u8]) {
        for (block, number) in into.chunks_mut(32).zip(1_u32..) {
            block.copy_from_slice(&sha256(&[&self.0, &number.to_le_bytes()])[..block.len()]);
        }
        // Whoever finds this one does not know what it gave before.
        self.0 = sha256(&[&self.0, &[0; 4]]);
    }
}
