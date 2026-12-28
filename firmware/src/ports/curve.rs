// SPDX-License-Identifier: GPL-3.0-only

//! The curve of the security key for the part of its area, whose code comes from the SD card. That of the curve stays here.

use oxiflipper_firmware_modules::{Begun, Curve as Lends};
use oxiflipper_u2f::ChipFault;

use crate::{
    arena::Arena,
    curve::PrivateKey,
    wait_room::{WaitRoom, larger, size},
};

pub struct Curve<'b>(WaitRoom<'b, LARGEST>);

/// What the larger of the two waits takes.
const LARGEST: usize = larger(size(public_key), size(sign));

impl<'b> Curve<'b> {
    /// None when there is no memory for a wait.
    pub fn new(arena: &'b Arena) -> Option<Self> {
        WaitRoom::new(arena).map(Self)
    }
}

type Bytes = [u8; 32];

impl Lends for Curve<'_> {
    fn public_key<'t>(&'t mut self, private: &'t Bytes) -> Begun<'t, Result<[u8; 64], ChipFault>> {
        self.0.begin(|| public_key(private, ()))
    }

    fn sign<'t>(
        &'t mut self,
        private: &'t Bytes,
        digest: &'t Bytes,
        number: &'t Bytes,
    ) -> Begun<'t, Result<Option<[u8; 64]>, ChipFault>> {
        self.0.begin(|| sign(private, (digest, number)))
    }
}

async fn public_key(private: &Bytes, (): ()) -> Result<[u8; 64], ChipFault> {
    let key = PrivateKey::new(private).ok_or(ChipFault::Failed)?;
    Ok(key.public_key().await)
}

async fn sign(private: &Bytes, (digest, number): (&Bytes, &Bytes)) -> Result<Option<[u8; 64]>, ChipFault> {
    let key = PrivateKey::new(private).ok_or(ChipFault::Failed)?;
    Ok(key.sign(digest, number).await)
}
