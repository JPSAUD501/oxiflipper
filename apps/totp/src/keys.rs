// SPDX-License-Identifier: GPL-3.0-only

//! The keys that lock the secrets, which are never in the file. Momentum's app makes one inside the chip, and what is
//! locked with that opens there and here. This firmware makes none there, because it could never be undone. So without one
//! the secrets get the key that the firmware keeps for this app, and only open here.

use aes::Aes256;
use aes::cipher::{BlockCipherDecrypt, BlockCipherEncrypt, KeyInit};
use oxiflipper_kit::{Block, Crypt, Device, Fact, KeyMark, NoKey, SLOTS};
use zeroize::Zeroizing;

/// Where the key is, with the number that it has in the file.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Slot(u8);

/// The number of the chip is a part of every lock with a key inside of it, and the person did not let the app read it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct NoNumber;

impl Slot {
    /// The key that the firmware keeps for this app. Momentum's app has no such place. It says that it cannot use it, and
    /// leaves the file as it is.
    pub const OWN: Self = Self(0);
    /// The first one that Momentum's app uses for itself.
    pub const USUAL: Self = Self(12);

    pub fn new(number: u32) -> Option<Self> {
        u8::try_from(number).ok().filter(|number| *number <= *SLOTS.end()).map(Self)
    }

    pub const fn number(self) -> u8 {
        self.0
    }

    /// Whether it is inside the chip, and for apps.
    pub fn is_in_chip(self) -> bool {
        SLOTS.contains(&self.0)
    }

    pub fn has_key(self, device: &mut dyn Device) -> Result<bool, NoKey> {
        match self.work(device, Crypt::Encrypt, &Block::default(), &mut [Block::default()]) {
            Ok(()) => Ok(true),
            Err(NoKey::Empty) => Ok(false),
            Err(NoKey::Silent) => Err(NoKey::Silent),
        }
    }

    /// The mark of the key that the app has now, when it is that of the firmware.
    pub fn mark(self, device: &mut dyn Device) -> Result<Option<KeyMark>, NoKey> {
        if self != Self::OWN {
            return Ok(None);
        }
        let key = Zeroizing::new(device.own_key()?);
        Ok(Some(KeyMark::of(&key)))
    }

    /// What tells this chip from all others, as it is in its memory. The key of the firmware is another one on each device
    /// anyway.
    pub fn id(self, device: &mut dyn Device) -> Result<[u8; 8], NoNumber> {
        let mut id = [0; 8];
        if self == Self::OWN {
            return Ok(id);
        }
        let text = device.fact(Fact::Chip).ok_or(NoNumber)?;
        let number = u64::from_str_radix(text.as_str(), 16).map_err(|_| NoNumber)?;
        id = number.to_be_bytes();
        Ok(id)
    }

    /// AES-256 in CBC, in the order of bytes of the standard.
    pub fn work(self, device: &mut dyn Device, crypt: Crypt, start: &Block, blocks: &mut [Block]) -> Result<(), NoKey> {
        if self != Self::OWN {
            return device.use_slot(self.0, crypt, start, blocks);
        }
        let key = Zeroizing::new(device.own_key()?);
        chain(&key, crypt, start, blocks);
        Ok(())
    }
}

/// What the chip does with a key in one of its slots.
pub fn chain(key: &[u8; 32], crypt: Crypt, start: &Block, blocks: &mut [Block]) {
    let (cipher, mut last) = (Aes256::new(key.into()), *start);
    let mix = |block: &mut Block, with: Block| block.iter_mut().zip(with).for_each(|(byte, with)| *byte ^= with);
    for block in blocks {
        let before = *block;
        match crypt {
            Crypt::Encrypt => {
                mix(block, last);
                cipher.encrypt_block(block.into());
                last = *block;
            }
            Crypt::Decrypt => {
                cipher.decrypt_block(block.into());
                mix(block, last);
                last = before;
            }
        }
    }
}
