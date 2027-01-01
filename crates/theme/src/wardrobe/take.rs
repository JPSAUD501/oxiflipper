// SPDX-License-Identifier: GPL-3.0-only

//! What the device does not need until a theme comes from a card.

use oxiflipper_kept::{NotWritten, Writer};
use oxiflipper_ports::Files;

use super::{Shelf, Wardrobe};
use crate::{Prepared, ThemeName, Unused, Worn};

impl<S: Shelf> Wardrobe<S> {
    /// Reads a theme and writes it, for a [`Workshop`]. `writer` is for the pages of the [`Shelf`]. This can be dropped, and
    /// then no theme is there, or a whole one.
    pub async fn take<W: Writer>(
        &self,
        files: &mut Files<'_>,
        theme: &ThemeName,
        writer: impl AsyncFnOnce() -> Result<W, NotWritten>,
    ) -> Result<(), Unused> {
        let mut place = None;
        let prepared = Prepared::open(files, theme, &mut place).await?;
        if self.digest(theme) != Some(prepared.digest()) {
            // Before the one that is there is let go, because nobody may give the flash, and then that one stays.
            let mut writer = writer().await?;
            self.take_off().await;
            prepared.write(files, &mut writer).await?;
            *self.there.borrow_mut() = Worn::find(&self.shelf);
        }
        self.fitting.tell();
        if self.there.borrow().is_some() { Ok(()) } else { Err(Unused::NotWritten) }
    }

    /// After this nobody draws from the flash.
    async fn take_off(&self) {
        *self.there.borrow_mut() = None;
        self.fitting.tell();
        while self.is_lent.get() {
            self.returned.wait().await;
        }
    }
}
