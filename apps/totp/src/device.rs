// SPDX-License-Identifier: GPL-3.0-only

//! What only the device can give: the keys that nobody can read out of it, and a computer to type on. It is all in one
//! place, so that the platform has one thing to give to the app.

use oxiflipper_hid::{Key, Modifiers};

pub const BLOCK: usize = 16;

/// One of the keys that are kept where no program can read them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Slot(u8);

/// How the device gets to a computer.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Link {
    Usb,
    Bluetooth(Profile),
}

/// Who the device says it is by Bluetooth. Each one is another keyboard, so a person can have one for each computer.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Profile {
    /// It is called `TOTP-` and this in capital hex. Its pairings are in the folder of the app, in `.bt_hid_` and this
    /// in small hex, `.keys`.
    pub number: u8,
    /// What two bytes of the device's own address are changed with.
    pub address: u16,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Stroke {
    pub key: Key,
    pub modifiers: Modifiers,
}

/// Why the device did not do it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Refusal {
    /// This firmware cannot do it yet.
    NotReady,
    /// There is no key in this slot.
    NoKey,
    Failed,
}

pub trait Device: Default {
    /// The number that ST gave to this one chip, as it is in its memory.
    fn id(&self) -> [u8; 8];

    /// Fills this with noise that nobody can guess.
    fn random(&mut self, into: &mut [u8]) -> Result<(), Refusal>;

    fn has_key(&mut self, slot: Slot) -> Result<bool, Refusal>;

    /// Puts a key that nobody knows in this slot, and in each empty one of ours before it, as the chip only takes them
    /// in order. It can never be undone, so the app asks the person first.
    fn make_key(&mut self, slot: Slot) -> Result<(), Refusal>;

    /// AES-256 in CBC with the key of the slot. The bytes are in the order that AES gives them.
    fn encrypt(&mut self, slot: Slot, iv: &[u8; BLOCK], blocks: &mut [[u8; BLOCK]]) -> Result<(), Refusal>;

    fn decrypt(&mut self, slot: Slot, iv: &[u8; BLOCK], blocks: &mut [[u8; BLOCK]]) -> Result<(), Refusal>;

    /// Becomes a keyboard for a computer. It is only called after the person asked to type.
    fn connect(&mut self, link: Link) -> Result<(), Refusal>;

    fn is_connected(&mut self) -> bool;

    /// The key goes down, or with none all of them come up.
    fn press(&mut self, stroke: Option<Stroke>) -> Result<(), Refusal>;

    /// It is the device from before again, with no key down.
    fn disconnect(&mut self);
}

impl Slot {
    /// The first one that Momentum's app uses for itself.
    pub const USUAL: Self = Self(12);

    pub fn new(number: u32) -> Option<Self> {
        u8::try_from(number).ok().filter(|number| (1..=100).contains(number)).map(Self)
    }

    pub const fn number(self) -> u8 {
        self.0
    }

    /// Whether new secrets may be locked with it. The first ten come with the device, and the next is everybody's.
    pub const fn is_ours(self) -> bool {
        self.0 >= Self::USUAL.0
    }
}

/// The device as this firmware has it. An app has no way yet to the secure keys or to a keyboard, so all of it is
/// refused, and the app says so.
#[cfg(target_os = "none")]
#[derive(Default)]
pub struct Here;

#[cfg(target_os = "none")]
impl Device for Here {
    fn id(&self) -> [u8; 8] {
        [0; 8]
    }

    fn random(&mut self, _into: &mut [u8]) -> Result<(), Refusal> {
        Err(Refusal::NotReady)
    }

    fn has_key(&mut self, _slot: Slot) -> Result<bool, Refusal> {
        Err(Refusal::NotReady)
    }

    fn make_key(&mut self, _slot: Slot) -> Result<(), Refusal> {
        Err(Refusal::NotReady)
    }

    fn encrypt(&mut self, _slot: Slot, _iv: &[u8; BLOCK], _blocks: &mut [[u8; BLOCK]]) -> Result<(), Refusal> {
        Err(Refusal::NotReady)
    }

    fn decrypt(&mut self, _slot: Slot, _iv: &[u8; BLOCK], _blocks: &mut [[u8; BLOCK]]) -> Result<(), Refusal> {
        Err(Refusal::NotReady)
    }

    fn connect(&mut self, _link: Link) -> Result<(), Refusal> {
        Err(Refusal::NotReady)
    }

    fn is_connected(&mut self) -> bool {
        false
    }

    fn press(&mut self, _stroke: Option<Stroke>) -> Result<(), Refusal> {
        Err(Refusal::NotReady)
    }

    fn disconnect(&mut self) {}
}

#[cfg(not(target_os = "none"))]
pub use desk::Here;

#[cfg(not(target_os = "none"))]
mod desk;
