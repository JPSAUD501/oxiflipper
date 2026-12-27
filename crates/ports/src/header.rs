// SPDX-License-Identifier: GPL-3.0-only

use core::future::poll_fn;
use core::task::{Context, Poll};
use oxiflipper_stays::Stays;

use oxiflipper_design::Text;

use crate::Permit;

/// Who has something, by the name that the person knows it by.
pub type Holder = Text<32>;

/// Something else has the pins, the port or the cable. The name can be empty, when it gave none.
#[derive(Clone, PartialEq, Eq, Debug, Default, Stays)]
pub struct Taken {
    pub by: Holder,
    /// It is a program on the cable, and not something on the pins.
    pub is_cable: bool,
}

/// A pin that can be controlled: the eight of the header that nothing in the device uses, and seven that it uses itself.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Pin {
    A7,
    A6,
    A4,
    B3,
    B2,
    C3,
    C1,
    C0,
    /// The clock of a debugger.
    A14,
    /// The data of a debugger.
    A13,
    /// The serial output.
    B6,
    /// The serial input.
    B7,
    /// The contact of iButton keys.
    B14,
    /// The speaker.
    B8,
    /// The infrared light.
    B9,
}

/// Some pins, by their [`Pin::bit`].
pub type PinSet = u16;

impl Pin {
    /// Those that are free for anybody.
    pub const ALL: [Self; 8] = [Self::A7, Self::A6, Self::A4, Self::B3, Self::B2, Self::C3, Self::C1, Self::C0];

    /// Those that the device uses itself. To drive one can break it, so only debug mode has them, after a warning.
    pub const RESERVED: [Self; 7] = [Self::A14, Self::A13, Self::B6, Self::B7, Self::B14, Self::B8, Self::B9];

    /// The holes on the case, and after them the two places inside of it that a pin leads to.
    pub const PLACES: usize = 20;

    /// As on the case. The speaker is 19 and the infrared light is 20, which have no hole.
    pub const fn number(self) -> u8 {
        match self {
            Self::A7 => 2,
            Self::A6 => 3,
            Self::A4 => 4,
            Self::B3 => 5,
            Self::B2 => 6,
            Self::C3 => 7,
            Self::C1 => 15,
            Self::C0 => 16,
            Self::A14 => 10,
            Self::A13 => 12,
            Self::B6 => 13,
            Self::B7 => 14,
            Self::B14 => 17,
            Self::B8 => 19,
            Self::B9 => 20,
        }
    }

    pub fn numbered(number: u32) -> Option<Self> {
        let mut all = Self::ALL.into_iter().chain(Self::RESERVED);
        all.find(|pin| u32::from(pin.number()) == number)
    }

    /// Whether the device uses it itself.
    pub const fn is_reserved(self) -> bool {
        self as usize >= Self::ALL.len()
    }

    /// Its place in a set of pins.
    pub const fn bit(self) -> PinSet {
        1 << self as u8
    }

    /// In hundredths of a volt. The converter compares a pin with 2.5 V, so a higher voltage reads as that.
    pub const MOST_VOLTS: u16 = 250;

    /// Whether its voltage can be measured.
    pub const fn measures(self) -> bool {
        matches!(self, Self::A7 | Self::A6 | Self::A4 | Self::C3 | Self::C1 | Self::C0)
    }

    /// Whether there is a timer that can make a wave on it.
    pub const fn makes_waves(self) -> bool {
        matches!(self, Self::A7 | Self::A4)
    }
}

/// What a pin is made to do.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Drives {
    High,
    Low,
    Wave {
        /// From 1 to 200,000.
        hertz: u32,
        /// How much of the time it is high, in percent.
        pulse: u8,
    },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Stays)]
pub enum Pull {
    #[default]
    None,
    Up,
    Down,
}

/// What one of the holes does right now, or one of the two places inside.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Stays)]
pub enum Use {
    /// Nobody looked yet.
    #[default]
    Unknown,
    Free,
    High,
    Low,
    Wave,
    /// A module, a tool or a program has it.
    InUse,
    On,
    Off,
    Ground,
}

/// The pins of the header.
pub trait Pins {
    /// From hole 1 to 18, and then the speaker and the infrared light.
    fn uses(&self) -> [Use; Pin::PLACES];

    /// Who has those that are in use. There is none when nobody has any, and the name can be empty.
    fn user(&self) -> Option<Holder>;

    /// What has one of them makes room only when the person said so. While a [reserved](Pin::is_reserved) one is taken, the
    /// part of the device that uses it is still, and it gets its pin back with [`Pins::rest`].
    fn take(&mut self, pins: PinSet, takes_over: bool) -> Result<(), Taken>;

    fn drive(&mut self, pin: Pin, to: Drives);

    /// Only reads it from now on. Its changes are counted from zero.
    fn listen(&mut self, pin: Pin, pull: Pull);

    fn is_high(&self, pin: Pin) -> bool;

    /// Since [`Pins::listen`]. Of a pin with no interrupt, the driver counts those that it sees by looking.
    fn changes(&self, pin: Pin) -> u32;

    /// Fills in how long the pin stayed at each level, in microseconds, the oldest first, and gives how many. Each ends with
    /// a change, the first one began with [`Pins::listen`], and none comes twice. What was lost for want of room, and what
    /// a pin with no interrupt cannot tell, is only counted in [`Pins::changes`].
    fn stays(&mut self, pin: Pin, into: &mut [u32]) -> usize;

    /// In hundredths of a volt, and no more than [`Pin::MOST_VOLTS`]. Only a pin that [measures](Pin::measures) has any.
    fn poll_volts(&mut self, cx: &mut Context<'_>, pin: Pin) -> Poll<Option<u16>>;

    /// Who took them away since [`Pins::take`]. From then on nothing is driven here and nothing is heard, until they are
    /// taken again. The name can be empty.
    fn lost(&self) -> Option<Taken>;

    /// Lets go of all that were taken: each is free again, with nothing on it.
    fn rest(&mut self);
}

/// Some pins, until this is dropped.
pub struct HeldPins<'p> {
    pins: &'p mut dyn Pins,
}

impl<'p> HeldPins<'p> {
    pub fn take(pins: &'p mut dyn Pins, which: PinSet, takes_over: bool) -> Result<Self, Taken> {
        pins.take(which, takes_over)?;
        Ok(Self { pins })
    }

    pub fn drive(&mut self, pin: Pin, to: Drives, _permit: &dyn Permit) {
        self.pins.drive(pin, to);
    }

    pub fn listen(&mut self, pin: Pin, pull: Pull) {
        self.pins.listen(pin, pull);
    }

    pub fn is_high(&self, pin: Pin) -> bool {
        self.pins.is_high(pin)
    }

    pub fn changes(&self, pin: Pin) -> u32 {
        self.pins.changes(pin)
    }

    /// As [`Pins::stays`].
    pub fn stays(&mut self, pin: Pin, into: &mut [u32]) -> usize {
        self.pins.stays(pin, into)
    }

    pub async fn volts(&mut self, pin: Pin) -> Option<u16> {
        poll_fn(|cx| self.pins.poll_volts(cx, pin)).await
    }

    /// Who has them now, when somebody took them away. A job looks here before it believes what a pin reads.
    pub fn lost(&self) -> Option<Taken> {
        self.pins.lost()
    }
}

impl Drop for HeldPins<'_> {
    fn drop(&mut self) {
        self.pins.rest();
    }
}

/// 5 V on pin 1.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Stays)]
pub enum Supply {
    #[default]
    Off,
    /// Somebody wants it, and it is not there yet. It is so for a moment too when the cable leaves, until the battery gives
    /// it instead.
    Comes,
    On,
    Failed(Fault),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Fault {
    TooMuchCurrent,
    BatteryLow,
    /// The charger cannot give 5 V while the cable charges the battery.
    Charging,
}

/// The power that the header gives: 5 V on pin 1, and 3.3 V on pin 9. Each stays as it is when a job ends.
pub trait Power {
    /// 5 V.
    fn supply(&self) -> Supply;

    /// Turns it on, and says whether it came. It is there, or it is off with a reason.
    fn poll_on(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), Fault>>;

    fn turn_off(&mut self);

    /// What is on pin 1 right now, in hundredths of a volt, where it can be measured.
    fn poll_volts(&mut self, cx: &mut Context<'_>) -> Poll<Option<u16>>;

    /// Whether something that the device knows of lives from the 3.3 V, such as a module, a GPS or a radio outside. It keeps
    /// them on, so a card that hangs is not woken by turning them off and on. Nobody can tell of what only draws from the pin.
    fn needs_low_rail(&self) -> bool;

    /// Turns 3.3 V on or off, and says whether they are so now: they stay on while something [needs](Power::needs_low_rail)
    /// them. The SD card has no other power, so whoever turns it off lets go of the card before.
    #[must_use]
    fn set_low_rail(&mut self, is_on: bool) -> bool;
}

impl dyn Power + '_ {
    pub async fn turn_on(&mut self, _permit: &dyn Permit) -> Result<(), Fault> {
        poll_fn(|cx| self.poll_on(cx)).await
    }

    pub async fn volts(&mut self) -> Option<u16> {
        poll_fn(|cx| self.poll_volts(cx)).await
    }

    #[must_use]
    pub fn turn_low_rail(&mut self, is_on: bool, _permit: &dyn Permit) -> bool {
        self.set_low_rail(is_on)
    }
}

/// What looks for an expansion module on the header.
pub trait Modules {
    /// The one that is there.
    fn connected(&self) -> Option<Connected>;

    /// Why the last one is not there any more.
    fn last_end(&self) -> Option<ModuleEnd>;
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Connected {
    /// In baud, as the module asked for.
    pub speed: u32,
    /// By the clock of the device.
    pub since: u64,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum ModuleEnd {
    /// It said nothing for too long, as when somebody pulls it out.
    Quiet,
    /// What it said made no sense.
    Garbled,
    /// The person or a tool took its pins.
    LetGo,
    /// It asked for the 5 V, and they failed.
    NoPower(Fault),
}
