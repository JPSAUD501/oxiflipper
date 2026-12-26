// SPDX-License-Identifier: GPL-3.0-only

use core::fmt::{self, Display, Write};
use core::str;

/// Bytes that somebody else wrote: a server, or whoever named a network nearby. Nothing says that they are text, that
/// they are true, or that they mean well.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Outside<'a> {
    pub bytes: &'a [u8],
    /// There was more, and no room for it.
    pub is_cut: bool,
}

impl<'a> Outside<'a> {
    pub(crate) const fn whole(bytes: &'a [u8]) -> Self {
        Self { bytes, is_cut: false }
    }

    /// None when it is no text. Of a text that was cut inside a letter, that letter is left out.
    pub fn text(&self) -> Option<&'a str> {
        match str::from_utf8(self.bytes) {
            Ok(text) => Some(text),
            Err(error) if self.is_cut && error.error_len().is_none() => {
                str::from_utf8(&self.bytes[..error.valid_up_to()]).ok()
            }
            Err(_) => None,
        }
    }
}

/// All of it, with `U+FFFD` for what is no text. The name of a network can be any bytes.
impl Display for Outside<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.bytes.utf8_chunks().try_for_each(|chunk| {
            f.write_str(chunk.valid())?;
            if chunk.invalid().is_empty() { Ok(()) } else { f.write_char(char::REPLACEMENT_CHARACTER) }
        })
    }
}
