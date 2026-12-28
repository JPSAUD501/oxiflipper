// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kept::{NotWritten, PAGE, Pages, Piece, Torn, Writer};

/// The pages of the flash that are for a theme. Its power never goes.
pub struct ThemePages(Vec<u8>);

impl ThemePages {
    pub fn new() -> Self {
        Self(vec![0xff; Self::COUNT * PAGE])
    }

    pub fn bytes(&self) -> &[u8] {
        &self.0
    }
}

impl Default for ThemePages {
    fn default() -> Self {
        Self::new()
    }
}

impl Pages for ThemePages {
    const COUNT: usize = 5;

    fn read(&self, from: usize, into: &mut [u8]) -> Result<(), Torn> {
        into.copy_from_slice(self.0.get(from..from + into.len()).ok_or(Torn)?);
        Ok(())
    }
}

impl Writer for ThemePages {
    type Pages = Self;

    fn pages(&self) -> &Self {
        self
    }

    async fn erase(&mut self, page: usize) -> Result<(), NotWritten> {
        self.0.get_mut(page * PAGE..(page + 1) * PAGE).ok_or(NotWritten)?.fill(0xff);
        Ok(())
    }

    async fn write(&mut self, piece: usize, bytes: &Piece) -> Result<(), NotWritten> {
        let from = piece * bytes.len();
        self.0.get_mut(from..from + bytes.len()).ok_or(NotWritten)?.copy_from_slice(bytes);
        Ok(())
    }
}
