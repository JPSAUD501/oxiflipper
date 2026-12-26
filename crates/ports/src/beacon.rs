// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_stays::Stays;
use oxiflipper_bluetooth::Beacon;

use crate::Permit;

/// The signal of Bluetooth that goes out again and again to nobody in particular, beside the connection of a phone.
/// There is one. An app that wants it has it first, and what was given here goes on after it.
pub trait Beacons {
    /// Sends this one from now on, in the place of the one before, until [`Beacons::rest`].
    fn send(&self, beacon: &Beacon, yes: &LastingYes);

    /// Sends nothing more.
    fn rest(&self);

    /// Why nothing goes out now, or would. None when nothing is in the way.
    fn silent(&self) -> Option<Silent>;
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Silent {
    /// The second core has no Bluetooth that the device knows.
    NoStack,
    /// The one that is there has no such signal.
    CannotDoIt,
    /// An app has it now.
    InUse,
}

/// A yes to something that goes on after its screen, until somebody takes it back. A [`Permit`] is for one work and gone
/// with it, so whoever keeps such a thing on makes this from it.
#[derive(Debug)]
pub struct LastingYes(());

impl LastingYes {
    pub const fn from_permit(_: &dyn Permit) -> Self {
        Self(())
    }

    /// The person gave it before the device started again, and it was kept with what it is for. Nothing else has any
    /// business to call this.
    pub const fn that_was_kept() -> Self {
        Self(())
    }
}
