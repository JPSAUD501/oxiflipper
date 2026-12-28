// SPDX-License-Identifier: GPL-3.0-only

//! What the security key needs of the chip: random numbers, the keys that nobody can read, and signatures.

use embassy_time::{Duration, Instant, Timer};
use oxiflipper_area_login::job::KeyChip;
use oxiflipper_ports::{KeySlot, Keys, NoCipher, Permit, Random};
use oxiflipper_u2f::{Chip, ChipFault, Slot};

use crate::curve::PrivateKey;

/// What was drawn ahead is full again after some milliseconds, unless the second core has the part that draws.
const NUMBERS_WITHIN: Duration = Duration::from_secs(1);
const LOOK_EVERY: Duration = Duration::from_millis(5);

/// It never fills a slot. That is done once in the life of a device, and only when the person said yes.
pub struct LoginChip<'p> {
    keys: Keys<'p>,
    random: &'p dyn Random,
}

impl<'p> LoginChip<'p> {
    pub const fn new(keys: Keys<'p>, random: &'p dyn Random) -> Self {
        Self { keys, random }
    }
}

impl Chip for LoginChip<'_> {
    async fn random(&mut self, into: &mut [u8]) -> Result<(), ChipFault> {
        let end = Instant::now() + NUMBERS_WITHIN;
        while self.random.fill(into).is_err() {
            if Instant::now() >= end {
                return Err(ChipFault::Failed);
            }
            Timer::after(LOOK_EVERY).await;
        }
        Ok(())
    }

    async fn encrypt(&mut self, slot: Slot, iv: &[u8; 16], data: &mut [u8]) -> Result<(), ChipFault> {
        let (blocks, []) = data.as_chunks_mut() else { return Err(ChipFault::Failed) };
        self.keys.encrypt(place(slot)?, iv, blocks).await.map_err(|fault| fault_of(fault, slot))
    }

    async fn decrypt(&mut self, slot: Slot, iv: &[u8; 16], data: &mut [u8]) -> Result<(), ChipFault> {
        let (blocks, []) = data.as_chunks_mut() else { return Err(ChipFault::Failed) };
        self.keys.decrypt(place(slot)?, iv, blocks).await.map_err(|fault| fault_of(fault, slot))
    }

    async fn public_key(&mut self, private: &[u8; 32]) -> Result<[u8; 64], ChipFault> {
        let key = PrivateKey::new(private).ok_or(ChipFault::Failed)?;
        Ok(key.public_key().await)
    }

    async fn sign(
        &mut self,
        private: &[u8; 32],
        digest: &[u8; 32],
        number: &[u8; 32],
    ) -> Result<Option<[u8; 64]>, ChipFault> {
        let key = PrivateKey::new(private).ok_or(ChipFault::Failed)?;
        Ok(key.sign(digest, number).await)
    }
}

impl KeyChip for LoginChip<'_> {
    /// It only looks whether a key is there, and an empty place stays empty: what fills it does so for good, and that is
    /// not made yet.
    async fn fill_own(&mut self, _: &impl Permit) -> Result<(), ChipFault> {
        self.encrypt(Slot::Own, &[0; 16], &mut [0; 16]).await
    }
}

fn place(slot: Slot) -> Result<KeySlot, ChipFault> {
    KeySlot::new(slot.number()).ok_or(ChipFault::Failed)
}

const fn fault_of(fault: NoCipher, slot: Slot) -> ChipFault {
    match fault {
        NoCipher::NoKey => ChipFault::NoKey(slot),
        NoCipher::Silent => ChipFault::Failed,
    }
}
