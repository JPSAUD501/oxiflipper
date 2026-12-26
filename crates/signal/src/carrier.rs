// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_stays::Stays;

/// The wave that the pulses switch on and off.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Carrier {
    /// In hertz.
    pub frequency: u32,
    /// The part of each wave that is on, in millionths: 330 000 is a third.
    pub duty: u32,
}
