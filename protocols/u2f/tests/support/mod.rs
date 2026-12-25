// SPDX-License-Identifier: GPL-3.0-only

//! A card and a chip that are only memory. AES and P-256 are those of RustCrypto.

// Each test takes from here what it needs.
#![allow(dead_code)]

use std::collections::BTreeMap;
use std::pin::pin;
use std::task::{Context, Poll, Waker};

use aes::Aes256;
use aes::cipher::{BlockCipherDecrypt, BlockCipherEncrypt, KeyInit};
use ecdsa::hazmat::sign_prehashed;
use oxiflipper_u2f::{Card, Chip, ChipFault, File, Slot};
use p256::NonZeroScalar;
use p256::ecdsa::SigningKey;

/// Nothing here ever waits.
pub fn run<T>(work: impl Future<Output = T>) -> T {
    match pin!(work).poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(value) => value,
        Poll::Pending => panic!("nothing here waits"),
    }
}

/// A packet as hex, without the zeros that fill it up.
pub fn short(packet: &[u8]) -> String {
    let end = packet.iter().rposition(|byte| *byte != 0).map_or(0, |last| last + 1);
    packet[..end].iter().map(|byte| format!("{byte:02X}")).collect()
}

/// The packet that was written so.
pub fn long(text: &str) -> [u8; 64] {
    let mut packet = [0; 64];
    for (byte, digits) in packet.iter_mut().zip(text.as_bytes().chunks(2)) {
        let digits = str::from_utf8(digits).expect("it is hex");
        *byte = u8::from_str_radix(digits, 16).expect("it is hex");
    }
    packet
}

#[derive(Clone, Default, Debug)]
pub struct Files {
    pub files: BTreeMap<&'static str, Vec<u8>>,
    /// How many times it can still be written. After that, the power is gone.
    pub writes_left: Option<usize>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Gone;

impl Files {
    pub fn with(mut self, file: File, text: &[u8]) -> Self {
        self.files.insert(file.path(), text.to_vec());
        self
    }

    pub fn text(&self, file: File) -> &str {
        str::from_utf8(&self.files[file.path()]).expect("it is text")
    }

    fn has_power(&self) -> Result<(), Gone> {
        if self.writes_left == Some(0) { Err(Gone) } else { Ok(()) }
    }

    fn write(&mut self) -> Result<(), Gone> {
        self.has_power()?;
        self.writes_left = self.writes_left.map(|left| left - 1);
        Ok(())
    }
}

impl Card for Files {
    type Fault = Gone;

    async fn read(&mut self, file: File, into: &mut [u8]) -> Result<Option<usize>, Gone> {
        self.has_power()?;
        let Some(bytes) = self.files.get(file.path()) else { return Ok(None) };
        let fits = bytes.len().min(into.len());
        into[..fits].copy_from_slice(&bytes[..fits]);
        Ok(Some(bytes.len()))
    }

    /// The last write before the power goes is on the card, and nobody hears that it is.
    async fn save(&mut self, file: File, text: &[u8]) -> Result<(), Gone> {
        self.write()?;
        self.files.insert(file.path(), text.to_vec());
        self.has_power()
    }

    async fn set_aside(&mut self, file: File) -> Result<(), Gone> {
        self.write()?;
        self.files.remove(file.path());
        self.has_power()
    }
}

/// A chip with these keys. Its random numbers are those of the oracle: 1, 2, 3 and so on.
#[derive(Clone, Debug)]
pub struct Software {
    pub factory: Option<[u8; 32]>,
    pub own: Option<[u8; 32]>,
    pub random: u8,
}

impl Default for Software {
    fn default() -> Self {
        Self { factory: Some([0x22; 32]), own: Some([0x11; 32]), random: 0 }
    }
}

impl Software {
    fn cipher(&self, slot: Slot) -> Result<Aes256, ChipFault> {
        let key = match slot {
            Slot::Factory => self.factory,
            Slot::Own => self.own,
        };
        Ok(Aes256::new(&key.ok_or(ChipFault::NoKey(slot))?.into()))
    }
}

impl Chip for Software {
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
