// SPDX-License-Identifier: GPL-3.0-only

//! What a device keeps of a theme once the person chose it: the pages of its flash, which are in memory here.

use oxiflipper_design::theme::Theme;
use oxiflipper_kept::{NotWritten, PAGE, Pages, Piece, Torn, Writer};
use oxiflipper_ports::Files;
use oxiflipper_theme::{Prepared, ThemeName, Unused};

/// Erased, as they are before anything is written.
pub struct Worn(Vec<u8>);

impl Worn {
    /// Does what the device does with the prepared file.
    pub async fn take(files: &mut Files<'_>, theme: &ThemeName) -> Result<Self, Unused> {
        let (mut place, mut pages) = (None, Self(vec![0xff; Self::COUNT * PAGE]));
        Prepared::open(files, theme, &mut place).await?.write(files, &mut pages).await?;
        Ok(pages)
    }

    /// As the screens are drawn with it.
    pub fn theme(&self) -> Option<Theme<'_>> {
        oxiflipper_theme::Worn::find(self).map(|worn| worn.theme(&self.0))
    }
}

impl Pages for Worn {
    /// As many as the device has for it.
    const COUNT: usize = 5;

    fn read(&self, from: usize, into: &mut [u8]) -> Result<(), Torn> {
        into.copy_from_slice(self.0.get(from..from + into.len()).ok_or(Torn)?);
        Ok(())
    }
}

impl Writer for Worn {
    type Pages = Self;

    fn pages(&self) -> &Self {
        self
    }

    async fn erase(&mut self, page: usize) -> Result<(), NotWritten> {
        self.0.get_mut(page * PAGE..(page + 1) * PAGE).ok_or(NotWritten)?.fill(0xff);
        Ok(())
    }

    async fn write(&mut self, piece: usize, bytes: &Piece) -> Result<(), NotWritten> {
        let at = piece * bytes.len();
        self.0.get_mut(at..at + bytes.len()).ok_or(NotWritten)?.copy_from_slice(bytes);
        Ok(())
    }
}
