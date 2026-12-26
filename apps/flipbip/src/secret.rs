// SPDX-License-Identifier: GPL-3.0-only

use zeroize::Zeroize;

/// A text that is wiped from memory when it goes. [`Line`](oxiflipper_design::Line) is not.
#[derive(Clone)]
pub struct Secret<const BYTES: usize> {
    bytes: [u8; BYTES],
    length: usize,
}

impl<const BYTES: usize> Secret<BYTES> {
    pub const fn new() -> Self {
        Self { bytes: [0; BYTES], length: 0 }
    }

    /// Adds all of it, or nothing when there is no room.
    pub fn push(&mut self, text: &str) -> bool {
        let Some(place) = self.bytes[self.length..].get_mut(..text.len()) else { return false };
        place.copy_from_slice(text.as_bytes());
        self.length += text.len();
        true
    }

    pub fn as_str(&self) -> &str {
        str::from_utf8(&self.bytes[..self.length]).unwrap_or_default()
    }

    pub const fn is_empty(&self) -> bool {
        self.length == 0
    }
}

impl<const BYTES: usize> Default for Secret<BYTES> {
    fn default() -> Self {
        Self::new()
    }
}

impl<const BYTES: usize> Drop for Secret<BYTES> {
    fn drop(&mut self) {
        self.bytes.zeroize();
        self.length = 0;
    }
}
