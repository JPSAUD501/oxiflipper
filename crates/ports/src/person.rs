// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::Signal;

/// Light, vibration and sound. Whoever has them knows what the person turned off.
pub trait Person {
    /// Says that something happened, or that something goes on, until [`Person::quiet`].
    fn signal(&self, signal: Signal);

    /// What went on is over.
    fn quiet(&self);
}

/// Numbers that nobody can guess.
pub trait Random {
    fn fill(&self, bytes: &mut [u8]);
}

pub trait Battery {
    fn charge(&self) -> Charge;
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Charge {
    /// None while the gauge does not know this battery.
    pub percent: Option<u8>,
    pub is_charging: bool,
}
