// SPDX-License-Identifier: GPL-3.0-only

use core::ops::RangeInclusive;
use oxiflipper_stays::Stays;

use crate::{Address, Name, Pace, Uuid};

/// How a new device proves that it is the one that the person holds.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Pairing {
    /// It does not have to.
    Open,
    /// This device shows a code, and the person types it on the other.
    ShowCode,
    /// Both show a code, and the person says here whether it is the same.
    CompareCodes,
}

/// Who the device is to others while it does one thing.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Profile {
    /// A public one.
    pub address: Address,
    pub name: Name<19>,
    /// The number of the service in the signal, by which another device finds this one before it connects.
    pub service: Uuid,
    /// What it looks like, for the picture that a phone shows.
    pub appearance: u16,
    pub pairing: Pairing,
    /// Whether a device that paired once is known from then on.
    pub keeps_devices: bool,
}

/// How often the two talk once they are connected, in units of 1.25 ms. The device asks for the shortest first, and takes
/// all of it when the other refuses.
pub const INTERVAL: RangeInclusive<u16> = 6..=36;

/// How often it can be seen in the first [`FAST_SECONDS`], when somebody may be looking for it.
pub const FAST: Pace = Pace::between(80, 100);
/// And after that, to save the battery.
pub const SLOW: Pace = Pace::between(1000, 2500);
pub const FAST_SECONDS: u32 = 60;
