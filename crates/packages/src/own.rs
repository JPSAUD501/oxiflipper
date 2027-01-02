// SPDX-License-Identifier: GPL-3.0-only

use core::future::poll_fn;

use oxiflipper_ports::{CHOSEN, Chosen, Missed, PlainFiles, Store, but};
use oxiflipper_storage::Error;
use oxiflipper_update::{OWN, SETTINGS, give_own};

use crate::path;

/// What the person set in this firmware, for a copy of the settings.
///
/// The passcode, the pairings of phones and the secrets of paired programs are values of their own in the store. They are
/// plain there, because the device keeps them, and would be plain in a file that anybody can read, so no copy has them.
#[derive(Clone, Copy)]
pub struct Own<'p> {
    pub store: &'p dyn Store,
    pub chosen: &'p dyn Chosen,
}

impl Own<'_> {
    /// Puts it beside the settings of Momentum, as it is now. It comes before each copy of those, also before the one that
    /// the updater makes.
    pub fn leave(self, files: PlainFiles<'_>) -> Result<(), Missed> {
        self.chosen.keep_now();
        files.here().wait(poll_fn(|cx| self.chosen.poll_kept(cx)))?;
        files.make_folder(path(SETTINGS)?).or_else(but(Error::Exists))?;
        loop {
            let show = |give: &mut dyn FnMut(&[u8])| self.store.show(CHOSEN, give);
            let mut is_right = false;
            files.save(path(OWN)?, &mut |to| {
                is_right = give_own(&show, &mut |bytes| to.write(bytes))?;
                Ok(())
            })?;
            if is_right {
                return Ok(());
            }
        }
    }
}
