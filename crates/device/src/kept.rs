// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_console::{Heard, Wrong};

pub(crate) const CTRL_C: u8 = 0x03;
/// In bytes, with `/ext`.
pub(crate) const LONGEST_NAME: usize = 256;

/// A text that a command needs again after its line is gone.
#[derive(Clone)]
pub struct Text<const ROOM: usize> {
    bytes: [u8; ROOM],
    length: usize,
}

/// The name of a file, or of an app.
pub type Name = Text<LONGEST_NAME>;

impl<const ROOM: usize> Text<ROOM> {
    pub(crate) const EMPTY: Self = Self { bytes: [0; ROOM], length: 0 };

    pub(crate) fn of(text: &str) -> Result<Self, Wrong> {
        let mut kept = Self::EMPTY;
        let place = kept.bytes.get_mut(..text.len()).ok_or(Wrong::Say("The name is too long\r\n"))?;
        place.copy_from_slice(text.as_bytes());
        kept.length = text.len();
        Ok(kept)
    }

    pub(crate) fn text(&self) -> &str {
        str::from_utf8(self.bytes()).unwrap_or_default()
    }

    pub(crate) fn bytes(&self) -> &[u8] {
        &self.bytes[..self.length]
    }

    /// Whether there was room for it.
    pub(crate) fn push(&mut self, byte: u8) -> bool {
        let Some(place) = self.bytes.get_mut(self.length) else { return false };
        *place = byte;
        self.length += 1;
        true
    }

    /// Takes a letter away, with all of its bytes, and says if there was one.
    pub(crate) fn pop(&mut self) -> bool {
        let last = self.bytes().iter().rposition(|byte| byte & 0xc0 != 0x80);
        self.length = last.unwrap_or(0);
        last.is_some()
    }

    pub(crate) fn clear(&mut self) {
        self.length = 0;
    }
}

/// For a command that still says something after Ctrl+C, and so hears it by itself.
pub(crate) fn is_stopped(heard: &mut Heard) -> bool {
    core::iter::from_fn(|| heard.byte()).any(|byte| byte == CTRL_C)
}
