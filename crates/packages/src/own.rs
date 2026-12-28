// SPDX-License-Identifier: GPL-3.0-only

use core::future::poll_fn;

use oxiflipper_ports::{CHOSEN, Chosen, Store};
use oxiflipper_storage::Error;
use oxiflipper_update::write_own;

use crate::OnCard;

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
    pub async fn write(&self, card: &mut OnCard<'_, '_>) -> Result<(), Error> {
        self.chosen.keep_now();
        poll_fn(|cx| self.chosen.poll_kept(cx)).await;
        write_own(card, &|give| self.store.show(CHOSEN, give), &mut [0; 128]).await
    }
}
