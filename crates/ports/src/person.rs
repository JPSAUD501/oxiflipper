// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::Signal;

/// Light, vibration and sound. Whoever has them knows what the person turned off.
pub trait Person {
    /// Says that something happened, or that something goes on, until [`Person::quiet`].
    fn signal(&self, signal: Signal);

    /// Says something for which there is no [`Signal`], in a way that a script or an app of the person chose. It takes the
    /// place of the one before, and never waits.
    fn own(&self, sign: Sign);

    /// What went on is over.
    fn quiet(&self);
}

/// One light, push or tone.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sign {
    /// Red, green and blue, each from 0 to 255 of the brightness that the person chose.
    Light {
        color: [u8; 3],
        milliseconds: u16,
    },
    Vibration {
        milliseconds: u16,
    },
    Tone {
        hertz: u16,
        milliseconds: u16,
    },
    /// The light of the display is on, or off, until [`Person::quiet`]. A key lights it as ever.
    Display {
        is_lit: bool,
    },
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
