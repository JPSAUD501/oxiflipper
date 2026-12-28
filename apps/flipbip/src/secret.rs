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
        push(&mut self.bytes, &mut self.length, text)
    }

    pub fn as_str(&self) -> &str {
        start(&self.bytes, self.length)
    }

    pub const fn is_empty(&self) -> bool {
        self.length == 0
    }
}

/// These two are there once, and not for each length that a secret has.
fn push(bytes: &mut [u8], length: &mut usize, text: &str) -> bool {
    let Some(place) = bytes.get_mut(*length..).and_then(|rest| rest.get_mut(..text.len())) else { return false };
    place.copy_from_slice(text.as_bytes());
    *length += text.len();
    true
}

fn start(bytes: &[u8], length: usize) -> &str {
    bytes.get(..length).and_then(|bytes| str::from_utf8(bytes).ok()).unwrap_or_default()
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
