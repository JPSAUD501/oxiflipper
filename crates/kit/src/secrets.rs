// SPDX-License-Identifier: GPL-3.0-only

use core::ops::RangeInclusive;

use oxiflipper_design::{Icon, Message, Picture};

use crate::{Both, Language};

/// What AES works on at once.
pub type Block = [u8; 16];

/// The places in the chip whose key [`Device::use_slot`](crate::Device::use_slot) may use. Those before them came with the
/// device or belong to the security key of the firmware, so no app gets to them.
pub const SLOTS: RangeInclusive<u8> = 12..=100;

/// What to do with some blocks.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Crypt {
    Encrypt,
    Decrypt,
}

/// Why the device gave no key, or did nothing with one.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NoKey {
    /// There is none in this slot. So what was locked with it is from another device, or from before this one was repaired.
    Empty,
    /// The part of the device that has the keys does not answer.
    Silent,
}

impl NoKey {
    /// What to tell the person, so that it is said in the same way in every app.
    pub fn message(self, language: Language) -> Message<'static> {
        let words = match self {
            Self::Empty => Both {
                english: ("This device has no key", "It was locked on another one"),
                portuguese: ("Falta a chave no aparelho", "Foi trancado em outro"),
            },
            Self::Silent => Both {
                english: ("The key did not come", "Try again in a moment"),
                portuguese: ("A chave não veio", "Tente de novo daqui a pouco"),
            },
        };
        let (heading, body) = *words.of(language);
        Message { picture: Picture::Icon(Icon::Lock), heading, body, progress: None }
    }
}
