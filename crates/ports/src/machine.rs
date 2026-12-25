// SPDX-License-Identifier: GPL-3.0-only

use crate::Permit;

/// The chip under the firmware: what a package is compared with, and how the device starts again. None of it writes the
/// option bytes, the radio stack or the keys.
pub trait Machine {
    fn identity(&self) -> Identity;

    /// Which radio stack the second core says that it has: major, minor, sub, branch, release, and which of the stacks it
    /// is. None while it did not say.
    fn radio(&self) -> Option<[u8; 6]>;

    /// Starts the device again, now. It gives nothing back on a device: when it does come back, nothing was started.
    fn restart(&self, into: Restart, permit: &dyn Permit);
}

/// What the device says about itself, as `check` of `oxiflipper-update` asks for it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Identity {
    /// The model that is in its one-time memory, or 0 for a device without one.
    pub target: u32,
    /// The number after the last page of the flash that is ours.
    pub end: u8,
    /// The option bytes, only to compare them.
    pub options: [u8; 128],
}

/// What the device does when it starts again.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Restart {
    /// The updater, with the package that the file `.fupdate` on the card names.
    Updater,
    /// ST's bootloader, for a computer.
    Bootloader,
}
