// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_device::secrets::{NewKey, NotStored, Secrets as Door};
use oxiflipper_ports::{Block, Direction, How, KeySlot, NoCipher};

use super::cipher::work;
use crate::{second_core::SecondCore, secrets::Secrets};

/// The keys that nobody can read, for whoever types `crypto`. They only work here, and none ever goes out.
///
/// It writes none either. A slot is written once in the life of a device, so that waits until a person decided how it is
/// asked, and until it was tried on a device that somebody can lose.
pub struct Vault {
    secrets: &'static Secrets,
    core: &'static SecondCore,
}

impl Vault {
    pub const fn new(secrets: &'static Secrets, core: &'static SecondCore) -> Self {
        Self { secrets, core }
    }

    async fn work(&self, slot: u8, direction: Direction, start: &Block, blocks: &mut [u8]) -> Result<(), NoCipher> {
        let slot = KeySlot::new(slot).ok_or(NoCipher::NoKey)?;
        let how = How { slot, direction, start: *start };
        // Whoever calls has whole blocks.
        work(how, blocks.as_chunks_mut().0, self.secrets, self.core).await
    }
}

impl Door for Vault {
    async fn has_key(&mut self, slot: u8) -> bool {
        // No slot can be read, so it is tried.
        self.work(slot, Direction::Encrypt, &[0; 16], &mut []).await.is_ok()
    }

    async fn encrypt(&mut self, slot: u8, iv: &Block, blocks: &mut [u8]) -> bool {
        self.work(slot, Direction::Encrypt, iv, blocks).await.is_ok()
    }

    async fn decrypt(&mut self, slot: u8, iv: &Block, blocks: &mut [u8]) -> bool {
        self.work(slot, Direction::Decrypt, iv, blocks).await.is_ok()
    }

    fn can_store(&self) -> bool {
        false
    }

    fn ask_to_store(&mut self, _: &NewKey) {}

    async fn stored(&mut self) -> Option<Result<u8, NotStored>> {
        Some(Err(NotStored::Refused))
    }

    fn forget_question(&mut self) {}
}
