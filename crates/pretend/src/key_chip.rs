// SPDX-License-Identifier: GPL-3.0-only

use aes::Aes256;
use aes::cipher::{BlockCipherDecrypt, BlockCipherEncrypt, KeyInit};
use ecdsa::hazmat::sign_prehashed;
use oxiflipper_area_login::job;
use oxiflipper_ports::Permit;
use oxiflipper_u2f::{Chip, ChipFault, Slot};
use p256::NonZeroScalar;
use p256::ecdsa::SigningKey;

/// The part of the chip that keeps the secrets of a login key, with these keys. AES and P-256 are those of RustCrypto, and
/// the random numbers are 1, 2, 3 and so on. Unlike the other parts, a clone of it is another one.
#[derive(Clone, Debug)]
pub struct KeyChip {
    pub factory: Option<[u8; 32]>,
    pub own: Option<[u8; 32]>,
    pub random: u8,
}

impl Default for KeyChip {
    fn default() -> Self {
        Self { factory: Some([0x22; 32]), own: Some([0x11; 32]), random: 0 }
    }
}

impl KeyChip {
    fn cipher(&self, slot: Slot) -> Result<Aes256, ChipFault> {
        let key = match slot {
            Slot::Factory => self.factory,
            Slot::Own => self.own,
        };
        Ok(Aes256::new(&key.ok_or(ChipFault::NoKey(slot))?.into()))
    }
}

impl Chip for KeyChip {
    async fn random(&mut self, into: &mut [u8]) -> Result<(), ChipFault> {
        for byte in into {
            self.random = self.random.wrapping_add(1);
            *byte = self.random;
        }
        Ok(())
    }

    async fn encrypt(&mut self, slot: Slot, iv: &[u8; 16], data: &mut [u8]) -> Result<(), ChipFault> {
        let cipher = self.cipher(slot)?;
        let mut before = *iv;
        for block in data.as_chunks_mut::<16>().0 {
            block.iter_mut().zip(before).for_each(|(byte, before)| *byte ^= before);
            cipher.encrypt_block(block.into());
            before = *block;
        }
        Ok(())
    }

    async fn decrypt(&mut self, slot: Slot, iv: &[u8; 16], data: &mut [u8]) -> Result<(), ChipFault> {
        let cipher = self.cipher(slot)?;
        let mut before = *iv;
        for block in data.as_chunks_mut::<16>().0 {
            let closed = *block;
            cipher.decrypt_block(block.into());
            block.iter_mut().zip(before).for_each(|(byte, before)| *byte ^= before);
            before = closed;
        }
        Ok(())
    }

    async fn public_key(&mut self, private: &[u8; 32]) -> Result<[u8; 64], ChipFault> {
        let key = SigningKey::from_slice(private).map_err(|_| ChipFault::Failed)?;
        let point = key.verifying_key().to_sec1_point(false);
        Ok(point.as_bytes()[1..].try_into().expect("it is not compressed"))
    }

    async fn sign(
        &mut self,
        private: &[u8; 32],
        digest: &[u8; 32],
        number: &[u8; 32],
    ) -> Result<Option<[u8; 64]>, ChipFault> {
        let scalar = |number: &[u8; 32]| NonZeroScalar::try_from(&number[..]).map_err(|_| ChipFault::Failed);
        let signed = sign_prehashed(&scalar(private)?, &scalar(number)?, digest);
        Ok(signed.ok().map(|(signature, _)| signature.to_bytes().into()))
    }
}

impl job::KeyChip for KeyChip {
    async fn fill_own(&mut self, _: &impl Permit) -> Result<(), ChipFault> {
        self.own.get_or_insert([0x11; 32]);
        Ok(())
    }
}
