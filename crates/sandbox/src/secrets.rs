// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_hash::sha256;
use oxiflipper_kit::{Block, Crypt, NoKey};

/// The keys inside the chip, for [`Device::use_slot`](oxiflipper_kit::Device::use_slot). The second core puts one where it is
/// used, so whoever asks waits for it.
#[allow(async_fn_in_trait, reason = "the device has one core and one executor, so no future is ever sent")]
pub trait Slots {
    /// The slot is one of [`SLOTS`](oxiflipper_kit::SLOTS). After an error nobody looks at the blocks.
    async fn work(&mut self, _slot: u8, _crypt: Crypt, _start: &Block, _blocks: &mut [Block]) -> Result<(), NoKey> {
        Err(NoKey::Silent)
    }
}

/// What [`Device::own_key`](oxiflipper_kit::Device::own_key) gives to the app with this folder. `secret` is made by chance the
/// first time that anybody needs it, and never leaves the memory inside the device. No app gets from its own key to the
/// secret or to the key of another one.
pub fn own_key(secret: &[u8; 32], folder: &str) -> [u8; 32] {
    sha256(&[b"app", secret, folder.as_bytes()])
}
