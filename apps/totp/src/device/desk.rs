// SPDX-License-Identifier: GPL-3.0-only

use aes::Aes256;
use aes::cipher::{BlockCipherDecrypt, BlockCipherEncrypt, KeyInit};

use super::{BLOCK, Device, Link, Refusal, Slot, Stroke};

/// A computer in the place of the device, for the pictures and the tests. Its keys are written here and its noise is a
/// row of numbers, so what it locks is open to everybody.
pub struct Here {
    /// How many slots have a key. They fill up in order.
    keys: u8,
    link: Option<Link>,
    /// How often it was asked for a computer since then.
    looks: u8,
    typed: [Option<Stroke>; TYPED],
    count: usize,
    noise: u8,
}

/// A computer takes a moment to see a new keyboard.
const LOOKS: u8 = 10;
/// A code, Enter and Tab.
const TYPED: usize = 16;

impl Default for Here {
    fn default() -> Self {
        Self { keys: Slot::USUAL.number(), link: None, looks: 0, typed: [None; TYPED], count: 0, noise: 0 }
    }
}

impl Here {
    pub const ID: [u8; 8] = [0x80, 0xE1, 0x26, 0x00, 0x12, 0x34, 0x56, 0x78];

    pub fn link(&self) -> Option<Link> {
        self.link
    }

    /// The keys that went down since the last computer was looked for.
    pub fn typed(&self) -> impl Iterator<Item = Stroke> {
        self.typed.iter().take(self.count).flatten().copied()
    }

    /// The first byte is the slot, so what one of them locked does not open with another.
    fn cipher(&self, slot: Slot) -> Result<Aes256, Refusal> {
        if slot.number() > self.keys {
            return Err(Refusal::NoKey);
        }
        let key: [u8; 32] = core::array::from_fn(|at| if at == 0 { slot.number() } else { at as u8 });
        Ok(Aes256::new(&key.into()))
    }
}

fn mix(block: &mut [u8; BLOCK], with: &[u8; BLOCK]) {
    block.iter_mut().zip(with).for_each(|(byte, with)| *byte ^= with);
}

impl Device for Here {
    fn id(&self) -> [u8; 8] {
        Self::ID
    }

    fn random(&mut self, into: &mut [u8]) -> Result<(), Refusal> {
        for byte in into {
            self.noise = self.noise.wrapping_mul(5).wrapping_add(0x33);
            *byte = self.noise;
        }
        Ok(())
    }

    fn has_key(&mut self, slot: Slot) -> Result<bool, Refusal> {
        Ok(slot.number() <= self.keys)
    }

    fn make_key(&mut self, slot: Slot) -> Result<(), Refusal> {
        self.keys = self.keys.max(slot.number());
        Ok(())
    }

    fn encrypt(&mut self, slot: Slot, iv: &[u8; BLOCK], blocks: &mut [[u8; BLOCK]]) -> Result<(), Refusal> {
        let cipher = self.cipher(slot)?;
        let mut last = *iv;
        for block in blocks {
            mix(block, &last);
            let mut closed = (*block).into();
            cipher.encrypt_block(&mut closed);
            *block = closed.into();
            last = *block;
        }
        Ok(())
    }

    fn decrypt(&mut self, slot: Slot, iv: &[u8; BLOCK], blocks: &mut [[u8; BLOCK]]) -> Result<(), Refusal> {
        let cipher = self.cipher(slot)?;
        let mut last = *iv;
        for block in blocks {
            let closed = *block;
            let mut open = closed.into();
            cipher.decrypt_block(&mut open);
            *block = open.into();
            mix(block, &last);
            last = closed;
        }
        Ok(())
    }

    fn connect(&mut self, link: Link) -> Result<(), Refusal> {
        (self.link, self.looks, self.count) = (Some(link), 0, 0);
        Ok(())
    }

    fn is_connected(&mut self) -> bool {
        self.looks = self.looks.saturating_add(1);
        self.link.is_some() && self.looks > LOOKS
    }

    fn press(&mut self, stroke: Option<Stroke>) -> Result<(), Refusal> {
        if let (Some(_), Some(place)) = (stroke, self.typed.get_mut(self.count)) {
            (*place, self.count) = (stroke, self.count + 1);
        }
        Ok(())
    }

    fn disconnect(&mut self) {
        self.link = None;
    }
}
