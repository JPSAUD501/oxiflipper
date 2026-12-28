// SPDX-License-Identifier: GPL-3.0-only

#![cfg(any(not(feature = "code"), feature = "login"))]

use oxiflipper_area_login::job::KeyChip;
use oxiflipper_ports::{Clock, KeySlot, Keys, NoCipher, Permit, Random};
use oxiflipper_u2f::{Chip, ChipFault, Slot};

use crate::Begun;

/// The curve P-256, whose code and table stay in the flash. It gives way to the other tasks again and again, so the firmware
/// begins it in memory of its own, and a part only asks whether it is over.
///
/// What each gives is what [`Chip`] says of the one with its name.
pub trait Curve {
    fn public_key<'t>(&'t mut self, private: &'t [u8; 32]) -> Begun<'t, Result<[u8; 64], ChipFault>>;

    fn sign<'t>(
        &'t mut self,
        private: &'t [u8; 32],
        digest: &'t [u8; 32],
        number: &'t [u8; 32],
    ) -> Begun<'t, Result<Option<[u8; 64]>, ChipFault>>;
}

/// What was drawn ahead is full again after some milliseconds, unless the second core has the part that draws. Both are in
/// milliseconds.
const NUMBERS_WITHIN: u64 = 1_000;
const LOOK_EVERY: u64 = 5;

/// What the security key needs of the chip, over the ports: random numbers, the keys that nobody can read, and signatures.
///
/// It never fills a slot. That is done once in the life of a device, and only when the person said yes.
pub struct LoginChip<'p> {
    pub keys: Keys<'p>,
    pub random: &'p dyn Random,
    pub clock: &'p dyn Clock,
    pub curve: &'p mut dyn Curve,
}

impl Chip for LoginChip<'_> {
    async fn random(&mut self, into: &mut [u8]) -> Result<(), ChipFault> {
        let drawing = async || {
            while self.random.fill(into).is_err() {
                self.clock.sleep(LOOK_EVERY).await;
            }
        };
        self.clock.within(NUMBERS_WITHIN, drawing).await.ok_or(ChipFault::Failed)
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
        self.curve.public_key(private).await
    }

    async fn sign(
        &mut self,
        private: &[u8; 32],
        digest: &[u8; 32],
        number: &[u8; 32],
    ) -> Result<Option<[u8; 64]>, ChipFault> {
        self.curve.sign(private, digest, number).await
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
