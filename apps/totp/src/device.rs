// SPDX-License-Identifier: GPL-3.0-only

//! A computer to type on. It is all in one place, so that the platform has one thing to give to the app.

use oxiflipper_hid::{Key, Modifiers};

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
    Failed,
}

pub trait Device: Default {
    /// Becomes a keyboard for a computer. It is only called after the person asked to type.
    fn connect(&mut self, link: Link) -> Result<(), Refusal>;

    fn is_connected(&mut self) -> bool;

    /// The key goes down, or with none all of them come up.
    fn press(&mut self, stroke: Option<Stroke>) -> Result<(), Refusal>;

    /// It is the device from before again, with no key down.
    fn disconnect(&mut self);
}

/// The device as this firmware has it. An app that types by itself, under a name of its own, has no way yet to a keyboard, so
/// it is refused, and the app says so.
#[cfg(target_os = "none")]
#[derive(Default)]
pub struct Here;

#[cfg(target_os = "none")]
impl Device for Here {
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
