// SPDX-License-Identifier: GPL-3.0-only

//! The ICODE SLIX tags of NXP, which are in library books, on medicine and in the figures of a Toniebox.
//!
//! They are tags of [ISO15693](oxiflipper_iso15693), and what is here stands on that. The blocks stay in its `Card`, and
//! a [`Slix`] has what NXP adds: five passwords, a mode in which the tag is silent, a bit for the gate of a shop, and two
//! parts of the memory with rules of their own.
//!
//! A tag in privacy mode does not answer a search. [`Opening`] finds it all the same, and tries the passwords that it was
//! given. The tag stays open after that, until [`Knowing`] hides it again.
//!
//! What a tag does was read in the datasheets of the SLIX2 (SL2S2602, revision 4.2) and of the SLIX-S (SL2S5302, revision
//! 3.2). Where Momentum does otherwise, the datasheet is right.

#![no_std]
#![forbid(unsafe_code)]

mod chip;
mod command;
mod file;
mod knowing;
mod opening;
mod reading;

use oxiflipper_nfc::Cycles;
use oxiflipper_stays::Stays;

pub use chip::Nxp;
pub use command::Order;
pub use file::{Loading, Saving};
pub use knowing::Knowing;
pub use opening::{Identity, Opened, Opening, TONIEBOX};
pub use reading::Reading;

/// A tag that answers readers out of a card and of what NXP adds to it.
pub type Chip<'a> = oxiflipper_iso15693::Chip<'a, Nxp<'a>>;

/// Finds a tag that may be hidden, and lets a dialog talk to it.
pub type Reader<'a, D> = oxiflipper_nfc::Session<Opening<'a>, D>;

/// The maker of the chip in the number of a tag, and in every command of its own.
pub const NXP: u8 = 0x04;

/// The block that counts, in a SLIX2.
pub const COUNTER: u16 = 79;

/// How long a tag stays quiet without the field after [`Nxp`] was told to. NXP says that it depends on how warm it is.
pub const REMEMBERS: Cycles = Cycles::millis(2000);

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Model {
    Slix,
    SlixS,
    SlixL,
    Slix2,
}

/// A password, by what it is for. A password has its bytes as a person writes them down and as a file has them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Password {
    Read,
    Write,
    Privacy,
    Destroy,
    /// For the bit of the gate, and for the AFI.
    Eas,
}

/// What NXP adds to a tag.
#[derive(Clone, PartialEq, Eq, Debug, Stays)]
pub struct Slix {
    /// In the order of [`Password::ALL`].
    pub passwords: [[u8; 4]; 5],
    /// The emulated tag takes any password. This is Momentum's, and helps with a tag whose password nobody knows.
    pub takes_any_password: bool,
    /// Made by NXP for the number of this tag. Nobody else can make one.
    pub signature: Option<[u8; 32]>,
    pub is_private: bool,
    /// The first block of the upper part of the memory. This and the next one are only of a SLIX2.
    pub pointer: u8,
    pub condition: Condition,
    /// Whether nobody can change those two any more.
    pub is_condition_locked: bool,
    /// Whether the gate of a shop rings.
    pub has_eas: bool,
    pub is_eas_locked: bool,
    /// Something of this was asked of the tag, and its answer got lost. What is here for it is as it was at first.
    pub has_lost: bool,
}

/// Which part of the memory needs which password. The bits are those of the command and of the file.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Stays)]
pub struct Condition(pub u8);

impl Condition {
    /// Whether the part of a block needs the password to be read, and to be written.
    pub const fn of(self, is_upper: bool) -> (bool, bool) {
        let bits = if is_upper { self.0 >> 4 } else { self.0 };
        (bits & 1 != 0, bits & 2 != 0)
    }
}

impl Model {
    /// None is for a tag that is not one of these.
    pub const fn of(uid: [u8; 8]) -> Option<Self> {
        match uid {
            [_, NXP, 0x01, kind, ..] => match kind >> 3 & 0x03 {
                0b10 => Some(Self::Slix),
                0b01 => Some(Self::Slix2),
                _ => None,
            },
            [_, NXP, 0x02, ..] => Some(Self::SlixS),
            [_, NXP, 0x03, ..] => Some(Self::SlixL),
            _ => None,
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::Slix => "SLIX",
            Self::SlixS => "SLIX-S",
            Self::SlixL => "SLIX-L",
            Self::Slix2 => "SLIX2",
        }
    }

    pub const fn has(self, password: Password) -> bool {
        match password {
            Password::Eas => true,
            Password::Privacy | Password::Destroy => !matches!(self, Self::Slix),
            Password::Read | Password::Write => matches!(self, Self::SlixS | Self::Slix2),
        }
    }

    /// Whether NXP signed its number.
    pub const fn has_signature(self) -> bool {
        matches!(self, Self::Slix2)
    }

    /// Whether its memory has two parts, each with a [`Condition`], and a block anywhere where the second one starts. The
    /// memory of a SLIX-S is protected page by page.
    pub const fn has_parts(self) -> bool {
        matches!(self, Self::Slix2)
    }

    /// Whether it can be asked for what is protected and what is locked.
    pub const fn has_info(self) -> bool {
        matches!(self, Self::Slix2)
    }
}

impl Password {
    pub const ALL: [Self; 5] = [Self::Read, Self::Write, Self::Privacy, Self::Destroy, Self::Eas];

    /// What it is when the tag comes from the factory.
    pub const fn first(self) -> [u8; 4] {
        match self {
            Self::Privacy | Self::Destroy => [0x0F; 4],
            Self::Read | Self::Write | Self::Eas => [0; 4],
        }
    }

    /// What a command calls it.
    const fn id(self) -> u8 {
        1 << self as u8
    }

    fn with_id(id: u8) -> Option<Self> {
        Self::ALL.into_iter().find(|password| password.id() == id)
    }
}

impl Slix {
    pub const fn new() -> Self {
        Self {
            passwords: [
                Password::Read.first(),
                Password::Write.first(),
                Password::Privacy.first(),
                Password::Destroy.first(),
                Password::Eas.first(),
            ],
            takes_any_password: false,
            signature: None,
            is_private: false,
            pointer: 0,
            condition: Condition(0),
            is_condition_locked: false,
            has_eas: false,
            is_eas_locked: false,
            has_lost: false,
        }
    }

    pub fn password(&self, password: Password) -> [u8; 4] {
        self.passwords[password as usize]
    }

    pub fn set_password(&mut self, password: Password, bytes: [u8; 4]) {
        self.passwords[password as usize] = bytes;
    }
}

impl Default for Slix {
    fn default() -> Self {
        Self::new()
    }
}
