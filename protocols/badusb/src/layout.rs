// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_hid::{Key, Modifiers};
use oxiflipper_stays::Stays;

/// Which keys make each letter on the computer, as a `.kl` file has it: for each character of ASCII the key, and above
/// it the modifiers.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Layout([u16; 128]);

/// The file ends before the last letter, so it is not a layout.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct TooShort;

impl Layout {
    /// How long a `.kl` file is.
    pub const FILE_SIZE: usize = 256;

    /// The American layout, which needs no file.
    pub const US: Self = Self::american();

    pub fn read(file: &[u8]) -> Result<Self, TooShort> {
        file.first_chunk().map(Self::of).ok_or(TooShort)
    }

    pub fn of(file: &[u8; Self::FILE_SIZE]) -> Self {
        let (pairs, _) = file.as_chunks();
        let mut keys = [0; 128];
        for (key, pair) in keys.iter_mut().zip(pairs) {
            *key = u16::from_le_bytes(*pair);
        }
        Self(keys)
    }

    /// The key of a letter, and what is held with it. None when the layout has no key for it. No layout has one for what
    /// is not ASCII.
    pub fn stroke(&self, letter: char) -> Option<(Modifiers, Key)> {
        let [key, modifiers] = self.0.get(usize::try_from(u32::from(letter)).ok()?)?.to_le_bytes();
        Some((Modifiers::new(modifiers), Key::new(key)?))
    }

    const fn american() -> Self {
        // The keys 0x1E to 0x38 in their order, alone and with Shift. A zero is a key that is not on this keyboard, or
        // that has no other letter with Shift.
        const ALONE: &[u8; 27] = b"1234567890\n\0\x08\t -=[]\\\0;'`,./";
        const SHIFTED: &[u8; 27] = b"!@#$%^&*()\0\0\0\0\0_+{}|\0:\"~<>?";
        const SHIFT: u16 = (Modifiers::LEFT_SHIFT.bits() as u16) << 8;

        let mut keys = [0; 128];
        let mut i = 0;
        while i < 26 {
            let key = Key::A.usage() as u16 + i as u16;
            keys[b'a' as usize + i] = key;
            keys[b'A' as usize + i] = key | SHIFT;
            i += 1;
        }
        i = 0;
        while i < ALONE.len() {
            let key = 0x1E + i as u16;
            keys[ALONE[i] as usize] = key;
            keys[SHIFTED[i] as usize] = key | SHIFT;
            i += 1;
        }
        keys[0] = 0;
        Self(keys)
    }
}
