// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_stays::Stays;

/// A GPS module on the pins, which speaks by itself for as long as it has power. What it says is for `oxiflipper-gps` to
/// read.
pub trait Gps {
    /// Turns its power on and hears it from now on. While it is heard already, only the speed or the pins change.
    fn listen(&mut self, on: SerialPins, speed: u32);

    /// Gives what came since the last time, and never waits. Without room for all of it the oldest is lost, and whoever
    /// reads it finds that in the checksum of a sentence.
    fn read(&mut self, into: &mut [u8]) -> usize;

    /// Stops hearing it, and gives the pins back.
    fn rest(&mut self);
}

/// The two pairs of pins that a serial line can be on, the one that sends first.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum SerialPins {
    Pins13And14,
    Pins15And16,
}

/// Hears the module until it is dropped.
pub struct Receiving<'p> {
    gps: &'p mut dyn Gps,
    on: SerialPins,
}

impl<'p> Receiving<'p> {
    pub fn new(gps: &'p mut dyn Gps, on: SerialPins, speed: u32) -> Self {
        gps.listen(on, speed);
        Self { gps, on }
    }

    pub fn set_speed(&mut self, speed: u32) {
        self.gps.listen(self.on, speed);
    }

    pub fn read(&mut self, into: &mut [u8]) -> usize {
        self.gps.read(into)
    }
}

impl Drop for Receiving<'_> {
    fn drop(&mut self) {
        self.gps.rest();
    }
}
