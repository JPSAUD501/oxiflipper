// SPDX-License-Identifier: GPL-3.0-only

use core::ops::RangeInclusive;

use oxiflipper_design::{Icon, Message, Picture};
use oxiflipper_hash::sha256;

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

/// What an app keeps beside something that it locked with [`Device::own_key`](crate::Device::own_key), and looks at before
/// it tries to open it. Without it a key that is another one looks like a wrong password or a file that is broken. It says
/// nothing about the key.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct KeyMark(pub [u8; 8]);

/// The app gets another key now than when it locked this, and nothing opens it any more: the person deleted everything on
/// the device since, or it was locked on another device or by another app.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct OtherKey;

impl KeyMark {
    pub fn of(key: &[u8; 32]) -> Self {
        let sum = sha256(&[b"mark", key]);
        Self(core::array::from_fn(|at| sum[at]))
    }

    pub fn check(self, key: &[u8; 32]) -> Result<(), OtherKey> {
        if self == Self::of(key) { Ok(()) } else { Err(OtherKey) }
    }
}

impl OtherKey {
    /// What to tell the person, so that it is said in the same way in every app.
    pub fn message(self, language: Language) -> Message<'static> {
        message(
            language,
            Both {
                english: ("The key is another one", "This was locked elsewhere, or before you erased the device"),
                portuguese: ("A chave agora é outra", "Foi trancado em outro lugar, ou antes de você apagar tudo"),
            },
        )
    }
}

fn message(language: Language, words: Both<(&'static str, &'static str)>) -> Message<'static> {
    let (heading, body) = *words.of(language);
    Message { picture: Picture::Icon(Icon::Lock), heading, body, progress: None }
}

impl NoKey {
    /// What to tell the person, so that it is said in the same way in every app.
    pub fn message(self, language: Language) -> Message<'static> {
        message(
            language,
            match self {
                Self::Empty => Both {
                    english: ("This device has no key", "It was locked on another one"),
                    portuguese: ("Falta a chave no aparelho", "Foi trancado em outro"),
                },
                Self::Silent => Both {
                    english: ("The key did not come", "Try again in a moment"),
                    portuguese: ("A chave não veio", "Tente de novo daqui a pouco"),
                },
            },
        )
    }
}
