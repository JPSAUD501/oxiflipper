// SPDX-License-Identifier: GPL-3.0-only

//! What only this one device has: the number of its chip, and the keys that lock the secrets.

use aes::Aes256;
use aes::cipher::{BlockCipherDecrypt, BlockCipherEncrypt, KeyInit};
use oxiflipper_kit::{Block, Crypt, Device, Fact, KeyMark, NoKey};
use zeroize::Zeroizing;

pub const BLOCK: usize = size_of::<Block>();

/// Which key locks the secrets, with the number that the file has for it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Slot(u8);

impl Slot {
    /// The key that the device gives to this app alone. Momentum has no slot 0, so its app says that it cannot use this
    /// one, and leaves the file as it is.
    pub const OWN: Self = Self(0);
    /// The first one that Momentum's app makes for itself. Nothing here makes a key inside the chip, because that can
    /// never be undone.
    pub const USUAL: Self = Self(12);

    pub fn new(number: u32) -> Option<Self> {
        u8::try_from(number).ok().filter(|number| *number <= 100).map(Self)
    }

    pub const fn number(self) -> u8 {
        self.0
    }

    /// Whether it is one of those that came with the device. The first versions of Momentum's app locked with them, and no
    /// app gets to them here.
    pub const fn is_of_factory(self) -> bool {
        self.0 > Self::OWN.0 && self.0 < Self::USUAL.0
    }

    pub fn has_key(self, device: &mut dyn Device) -> Result<bool, NoKey> {
        match self.work(Crypt::Encrypt, &Block::default(), &mut [Block::default()], device) {
            Err(NoKey::Empty) => Ok(false),
            done => done.map(|()| true),
        }
    }

    /// The mark of the key that the app has now, when it is that of the device.
    pub fn mark(self, device: &mut dyn Device) -> Result<Option<KeyMark>, NoKey> {
        if self != Self::OWN {
            return Ok(None);
        }
        let key = Zeroizing::new(device.own_key()?);
        Ok(Some(KeyMark::of(&key)))
    }

    /// AES-256 in CBC. The bytes are in the order that AES gives them.
    pub fn work(self, crypt: Crypt, start: &Block, blocks: &mut [Block], device: &mut dyn Device) -> Result<(), NoKey> {
        if self != Self::OWN {
            return device.use_slot(self.0, crypt, start, blocks);
        }
        let key = Zeroizing::new(device.own_key()?);
        let cipher = Aes256::new((&*key).into());
        let mix = |block: &mut Block, with: &Block| block.iter_mut().zip(with).for_each(|(byte, with)| *byte ^= with);
        let mut last = *start;
        for block in blocks {
            match crypt {
                Crypt::Encrypt => {
                    mix(block, &last);
                    cipher.encrypt_block(block.into());
                    last = *block;
                }
                Crypt::Decrypt => {
                    let locked = *block;
                    cipher.decrypt_block(block.into());
                    mix(block, &last);
                    last = locked;
                }
            }
        }
        Ok(())
    }
}

/// The number that ST gave to this one chip, as it is in its memory. None is that the person did not let the app know it.
pub fn number_of_chip(device: &mut dyn Device) -> Option<[u8; 8]> {
    let digits = device.fact(Fact::Chip)?;
    let mut number = [0; 8];
    for (byte, pair) in number.iter_mut().zip(digits.as_str().as_bytes().as_chunks::<2>().0) {
        *byte = u8::from_str_radix(str::from_utf8(pair).ok()?, 16).ok()?;
    }
    Some(number)
}
