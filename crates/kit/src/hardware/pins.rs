// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::{Level, Pulse};

use crate::{Lasts, Refusal};

/// The pins on top of the device, one by one. A pin does one thing at a time, and a new one takes the place of the old.
/// One that nobody uses is let go of: it neither pulls nor drives.
///
/// What only looks at a pin [`Listens`](crate::Nature::Listens). A pin that the device drives begins with
/// [`drive`](Self::drive), which [`Serves`](crate::Nature::Serves). From then on the app does with it what it wants, and
/// no key is needed for each change, nor to drive another one. For a chip with a bus there are [`I2c`](crate::I2c), [`Spi`](crate::Spi),
/// [`Serial`](crate::Serial) and [`OneWire`](crate::OneWire).
pub trait Pins {
    /// Makes it an input. Each time that it changes is a [`News::Pin`](crate::News::Pin), with the moment.
    fn watch(&mut self, pin: Pin, pull: Pull) -> Result<(), Refusal>;

    /// Makes it an input whose pulses come in pieces, each as long as it was, as [`News::PinPulses`](crate::News::PinPulses).
    /// It is for what is too fast for [`watch`](Self::watch): a sensor, the signal of a remote. When nothing changes for
    /// `silence` microseconds it says [`News::PinSilence`](crate::News::PinSilence).
    fn listen(&mut self, pin: Pin, pull: Pull, silence: u32) -> Result<(), Refusal>;

    /// Pulls the pin low for so many microseconds, at most 100,000, lets go of it, and then listens as
    /// [`listen`](Self::listen) does, with a pull up. It is for a sensor that has a wire for itself and answers on it, such
    /// as a DHT22. The device never makes it high, so it [`Listens`](crate::Nature::Listens).
    fn ask(&mut self, pin: Pin, low: u32, silence: u32) -> Result<(), Refusal>;

    /// How it is right now. The app has to watch it, listen to it, or drive it.
    fn level(&mut self, pin: Pin) -> Result<Level, Refusal>;

    /// The voltage on it in millivolts, from 0 to 2500. It is only for a pin that [`Pin::can_measure`].
    fn millivolts(&mut self, pin: Pin) -> Result<u16, Refusal>;

    /// Measures these pins by turns, so many times in a second for all of them together. What it finds comes in pieces, in
    /// millivolts, as [`News::Samples`](crate::News::Samples).
    fn sample(&mut self, pins: &[Pin], rate: u32) -> Result<(), Refusal>;

    /// The device drives it from now on, and it begins like this.
    fn drive(&mut self, pin: Pin, how: Drive, level: Level) -> Result<(), Refusal>;

    /// For this and all that follows the app has to [`drive`](Self::drive) the pin.
    fn set(&mut self, pin: Pin, level: Level) -> Result<(), Refusal>;

    /// From now on `other`, which the app drives too, is always what `pin` is not, also in the middle of
    /// [`pulses`](Self::pulses): it is for a coil or a motor between the two. It ends when either of them is driven anew.
    fn oppose(&mut self, pin: Pin, other: Pin) -> Result<(), Refusal>;

    /// Puts pulses on it, each as long as it says, and at most [`PULSES`] of them. Then it stays as the last one left it,
    /// and [`News::PulsesOver`](crate::News::PulsesOver) says so.
    fn pulses(&mut self, pin: Pin, pulses: &[Pulse], lasts: Lasts) -> Result<(), Refusal>;

    /// The same for bits that are too short for a [`Pulse`], such as those of colored lamps in a row. The highest bit of
    /// a byte goes first.
    fn bits(&mut self, pin: Pin, shape: BitShape, bytes: &[u8]) -> Result<(), Refusal>;

    /// Puts an even wave on it, from 1 Hz to 32 MHz, that is high for this part of the time, in millionths. It goes on by
    /// itself until the pin is set. It is only for a pin that [`Pin::has_wave`]. The answer is the frequency that it got,
    /// which is the nearest one that the timer has.
    ///
    /// [`Tx`](Pin::Tx) has no timer, and gives the clocks of the chip instead, always high for half of the time: 32,768 Hz,
    /// which is as exact as the time of day, and from 100 kHz to 64 MHz, each also divided by 2, 4, 8 or 16.
    fn wave(&mut self, pin: Pin, frequency: u32, duty: u32) -> Result<u32, Refusal>;

    /// All that the app plays with [`Sound`](crate::Sound) comes out of this pin too, for an amplifier: pulses faster than
    /// anybody hears, each as wide as its sample. It is only for [`A7`](Pin::A7) and [`A4`](Pin::A4).
    fn sound(&mut self, pin: Pin) -> Result<(), Refusal>;

    /// Puts bits on pins and reads others, in step with a clock that the app drives, up to so many times in a second. It is
    /// for a chip with wires of its own that never minds how long the clock rests between two calls, such as those for
    /// debugging. `read` gets a word for each step that reads.
    fn shift(&mut self, clock: Pin, speed: u32, steps: &[Shift], read: &mut [u32]) -> Result<(), Refusal>;

    /// Lets go of one pin. [`Hardware::stop`](crate::Hardware::stop) does it with all of them.
    fn release(&mut self, pin: Pin);
}

/// A pin that an app can have, by the name that is printed beside it. Pin 1 is [`Part::Power`](crate::Part::Power), and
/// the others are 3.3 V and ground.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Pin {
    A7,
    A6,
    A4,
    B3,
    B2,
    C3,
    /// Here and on [`Sio`](Self::Sio) the device itself is debugged. That rests while an app has one of them.
    Swc,
    Sio,
    Tx,
    Rx,
    C1,
    C0,
    /// The one of 1-Wire, which is also the contact for keys on the back.
    W1,
}

/// The most that go out in one call.
pub const PULSES: usize = 2048;

/// Some beats of the clock in [`Pins::shift`]. In each one the clock is low, the bits go on their pins, the other pin is
/// read, and then the clock is high.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Shift {
    /// From 1 to 32.
    pub beats: u8,
    /// What goes out on up to two pins that the app drives, the lowest bit first.
    pub write: [Option<(Pin, u32)>; 2],
    /// What comes in, the lowest bit first. When the app drives this pin, the device lets go of it from here until a step
    /// writes to it again.
    pub read: Option<Pin>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pull {
    None,
    Up,
    Down,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Drive {
    /// High and low.
    Both,
    /// Only low. High lets go of it, and something else pulls it up.
    OpenDrain(Pull),
}

/// How long the pin is high and then low for a bit, in nanoseconds. A whole bit takes at least 1,000.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct BitShape {
    pub zero: [u16; 2],
    pub one: [u16; 2],
}

impl BitShape {
    /// The lamps that are sold as WS2812, and the many that are like them.
    pub const LAMPS: Self = Self { zero: [350, 900], one: [900, 350] };
}

impl Pin {
    pub const ALL: [Self; 13] = [
        Self::A7,
        Self::A6,
        Self::A4,
        Self::B3,
        Self::B2,
        Self::C3,
        Self::Swc,
        Self::Sio,
        Self::Tx,
        Self::Rx,
        Self::C1,
        Self::C0,
        Self::W1,
    ];

    /// As it is counted on the device.
    pub const fn number(self) -> u8 {
        match self {
            Self::A7 => 2,
            Self::A6 => 3,
            Self::A4 => 4,
            Self::B3 => 5,
            Self::B2 => 6,
            Self::C3 => 7,
            Self::Swc => 10,
            Self::Sio => 12,
            Self::Tx => 13,
            Self::Rx => 14,
            Self::C1 => 15,
            Self::C0 => 16,
            Self::W1 => 17,
        }
    }

    /// As it is printed on the device.
    pub const fn name(self) -> &'static str {
        match self {
            Self::A7 => "A7",
            Self::A6 => "A6",
            Self::A4 => "A4",
            Self::B3 => "B3",
            Self::B2 => "B2",
            Self::C3 => "C3",
            Self::Swc => "SWC",
            Self::Sio => "SIO",
            Self::Tx => "TX",
            Self::Rx => "RX",
            Self::C1 => "C1",
            Self::C0 => "C0",
            Self::W1 => "1W",
        }
    }

    pub const fn can_measure(self) -> bool {
        matches!(self, Self::A7 | Self::A6 | Self::A4 | Self::C3 | Self::C1 | Self::C0)
    }

    pub const fn has_wave(self) -> bool {
        matches!(self, Self::A7 | Self::A4 | Self::Tx)
    }
}
