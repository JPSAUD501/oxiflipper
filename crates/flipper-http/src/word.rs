// SPDX-License-Identifier: GPL-3.0-only

use core::fmt::{self, Debug, Display};
use core::str;

/// A name or a password, as long as the board and Momentum's apps take one.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Word {
    bytes: [u8; Self::MOST],
    length: usize,
}

impl Word {
    pub const MOST: usize = 63;

    /// None when it is longer, or has a letter that ends a line or a text: no file could have it.
    pub fn new(text: &str) -> Option<Self> {
        let mut bytes = [0; Self::MOST];
        bytes.get_mut(..text.len())?.copy_from_slice(text.as_bytes());
        (!text.contains(['\0', '\r', '\n'])).then_some(Self { bytes, length: text.len() })
    }

    pub fn as_str(&self) -> &str {
        // It came from a text, whole.
        str::from_utf8(&self.bytes[..self.length]).unwrap_or_default()
    }
}

impl Display for Word {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl Debug for Word {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        Debug::fmt(self.as_str(), f)
    }
}

/// A password, or the token of a bot. It shows itself nowhere by accident: whoever needs it says so.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Secret(Word);

impl Secret {
    pub const fn new(word: Word) -> Self {
        Self(word)
    }

    pub fn expose(&self) -> &str {
        self.0.as_str()
    }
}

impl Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret")
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Network {
    pub name: Word,
    pub password: Secret,
}

/// Who a person is on the server that some of the apps share.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Account {
    pub name: Word,
    pub password: Secret,
}
