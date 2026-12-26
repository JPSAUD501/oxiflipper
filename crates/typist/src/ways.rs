// SPDX-License-Identifier: GPL-3.0-only

use core::task::{Context, Poll};

use oxiflipper_bluetooth::Profile;
use oxiflipper_hid::UsbIdentity;
use oxiflipper_ports::{NotReady, computer::Way};

/// The cable and the radio, which have owners of their own. One of them at a time is taken for the keyboard.
pub trait Ways {
    /// Whether a computer is on the cable that no program talks to, and nothing else uses.
    fn has_free_computer(&self) -> bool;

    /// Whether something else has the radio, and does not give it up by itself.
    fn is_radio_taken(&self) -> bool;

    /// Asks the owner for it. What there was is given back already.
    fn take(&mut self, owner: Owner, what: &What, takes_over: bool) -> Result<(), NotReady>;

    /// How it is with what was taken.
    fn standing(&self) -> Standing;

    /// Ready when that is not `known` any more. One waits here, and nothing is ready while nothing is taken.
    fn poll_changed(&self, cx: &mut Context<'_>, known: Standing) -> Poll<()>;

    /// Whether what was taken only stays for whoever comes next, so that others may have it.
    fn rests(&mut self, is_resting: bool);

    fn give_back(&mut self);
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Owner {
    Script,
    Remote,
}

impl Owner {
    /// As the person knows it, for others who want the same way.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Script => "BadUSB",
            Self::Remote => "Remote",
        }
    }
}

/// What the device is to the computer.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum What {
    Cable(UsbIdentity),
    Bluetooth(Profile),
}

impl What {
    pub const fn way(&self) -> Way {
        match self {
            Self::Cable(_) => Way::Cable,
            Self::Bluetooth(_) => Way::Bluetooth,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Standing {
    /// Nobody came yet. At the cable only the [`Wire`](crate::Wire) knows more.
    Waits,
    /// There is no cable.
    NoCable,
    /// By Bluetooth there is a session with somebody that the person trusts.
    Here,
    /// Somebody else took it.
    Lost,
    /// There is no radio stack that we can use.
    Broken,
}
