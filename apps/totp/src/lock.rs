// SPDX-License-Identifier: GPL-3.0-only

//! How the secrets are locked, the same in both firmwares: a key that never leaves the device, and a start that comes
//! from the number of the chip, the PIN and some noise in the file.

use hmac::{Hmac, KeyInit, Mac};
use oxiflipper_kit::{Crypt, Device, NoKey};
use sha2::Sha512;
use zeroize::Zeroizing;

use crate::keys::{BLOCK, Slot};

pub const LONGEST_PIN: usize = 16;

/// How the start of the cipher is made. Momentum changed it twice, and files with each of them are around.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Scheme {
    First = 1,
    Second = 2,
    Third = 3,
}

/// The arrows that the person chose. With none there is no PIN.
#[derive(Clone, Default)]
pub struct Pin {
    arrows: Zeroizing<[u8; LONGEST_PIN]>,
    count: usize,
}

/// The arrows, with the numbers that Momentum has for them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Arrow {
    Up = 2,
    Left = 5,
    Right = 8,
    Down = 11,
}

/// What opens the secrets of a file, once the PIN was right.
#[derive(Clone)]
pub struct Lock {
    pub scheme: Scheme,
    pub slot: Slot,
    id: [u8; 8],
    iv: Zeroizing<[u8; BLOCK]>,
}

impl Scheme {
    pub fn new(number: u32) -> Option<Self> {
        [Self::First, Self::Second, Self::Third].into_iter().find(|scheme| *scheme as u32 == number)
    }
}

impl Pin {
    pub const fn count(&self) -> usize {
        self.count
    }

    pub const fn is_empty(&self) -> bool {
        self.count == 0
    }

    pub fn push(&mut self, arrow: Arrow) -> bool {
        let Some(place) = self.arrows.get_mut(self.count) else { return false };
        (*place, self.count) = (arrow as u8, self.count + 1);
        true
    }

    /// Whether there was one to take away.
    pub fn pop(&mut self) -> bool {
        let had = !self.is_empty();
        self.count = self.count.saturating_sub(1);
        had
    }

    pub fn is_same(&self, other: &Self) -> bool {
        self.as_slice() == other.as_slice()
    }

    fn as_slice(&self) -> &[u8] {
        &self.arrows[..self.count]
    }
}

impl Lock {
    pub fn new(scheme: Scheme, slot: Slot, id: [u8; 8], pin: &Pin, salt: &[u8; BLOCK]) -> Self {
        let mut iv = Zeroizing::new(*salt);
        if scheme == Scheme::First {
            if pin.is_empty() {
                iv.iter_mut().zip(id).for_each(|(byte, with)| *byte ^= with);
            } else {
                let places = iv.iter_mut().zip(pin.as_slice()).zip(1_u8..);
                places.for_each(|((byte, arrow), place)| *byte ^= arrow.wrapping_mul(place));
            }
            return Self { scheme, slot, id, iv };
        }
        let mut password = Zeroizing::new([0; 8 + LONGEST_PIN]);
        password[..8].copy_from_slice(&id);
        password[8..8 + pin.count].copy_from_slice(pin.as_slice());
        let password = &password[..8 + pin.count];
        let mut hash = Zeroizing::new([0; 64]);
        if scheme == Scheme::Third {
            pbkdf2::pbkdf2_hmac::<Sha512>(password, salt, 200, &mut *hash);
        } else if let Ok(mut mac) = <Hmac<Sha512> as KeyInit>::new_from_slice(password) {
            mac.update(salt);
            hash.copy_from_slice(&mac.finalize().into_bytes());
        }
        // The last place that there is room for is never taken, because of a "- 1" upstream.
        let from = usize::from(hash[63]) % (64 - BLOCK - 1);
        iv.copy_from_slice(&hash[from..from + BLOCK]);
        Self { scheme, slot, id, iv }
    }

    /// This and [`Lock::open`] take whole blocks.
    pub fn close(&self, device: &mut dyn Device, bytes: &mut [u8]) -> Result<(), NoKey> {
        turn(bytes);
        self.slot.work(Crypt::Encrypt, &self.start(), bytes.as_chunks_mut().0, device)?;
        turn(bytes);
        Ok(())
    }

    pub fn open(&self, device: &mut dyn Device, bytes: &mut [u8]) -> Result<(), NoKey> {
        turn(bytes);
        self.slot.work(Crypt::Decrypt, &self.start(), bytes.as_chunks_mut().0, device)?;
        turn(bytes);
        Ok(())
    }

    /// What the file keeps, so that a wrong PIN and another device are found out.
    pub fn mark(&self, device: &mut dyn Device) -> Result<[u8; BLOCK], NoKey> {
        let mut mark = self.known();
        self.close(device, &mut mark)?;
        Ok(mark)
    }

    pub fn fits(&self, device: &mut dyn Device, mark: &[u8; BLOCK]) -> Result<bool, NoKey> {
        let mut mark = *mark;
        self.open(device, &mut mark)?;
        // Upstream does not look at what only fills it up.
        let count = if self.scheme == Scheme::First { BLOCK } else { 8 };
        Ok(mark[..count] == self.known()[..count])
    }

    fn known(&self) -> [u8; BLOCK] {
        if self.scheme == Scheme::First {
            return *b"FFF_Crypto_pass\0";
        }
        let mut known = [0; BLOCK];
        known[..8].copy_from_slice(&self.id);
        known
    }

    fn start(&self) -> Zeroizing<[u8; BLOCK]> {
        let mut start = self.iv.clone();
        turn(&mut *start);
        start
    }
}

/// Upstream gives the bytes to the chip as numbers of 32 bits and leaves the chip set for numbers, so each four are the
/// other way round from what AES has them.
fn turn(bytes: &mut [u8]) {
    bytes.as_chunks_mut::<4>().0.iter_mut().for_each(|word| word.reverse());
}
