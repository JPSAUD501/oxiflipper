// SPDX-License-Identifier: GPL-3.0-only

use core::fmt;
use core::ops::Deref;

/// The most bytes that a [`Step`] writes: who is meant on a 1-Wire bus, and a command with three bytes.
pub const MOST_WRITTEN: usize = 13;
/// The most bytes that a [`Step`] reads: the first half of what a BME680 says about itself.
pub const MOST_READ: usize = 25;
/// How many lengths [`Step::Listen`] asks for: the answer of the sensor and 40 bits, each low and then high.
pub const MOST_PULSES: usize = 82;

/// The few bytes that a sensor is sent at once.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Bytes {
    bytes: [u8; MOST_WRITTEN],
    count: u8,
}

impl Bytes {
    pub(crate) fn new<const N: usize>(from: [u8; N]) -> Self {
        const { assert!(N <= MOST_WRITTEN) };
        let mut bytes = [0; MOST_WRITTEN];
        bytes[..N].copy_from_slice(&from);
        Self { bytes, count: N as u8 }
    }
}

impl Deref for Bytes {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        &self.bytes[..usize::from(self.count)]
    }
}

impl fmt::Debug for Bytes {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:02X?}", &**self)
    }
}

/// What a sensor wants done. On which pins and at which address is in the [`Place`](crate::Place) of the sensor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// Nothing for at least this long. On a 1-Wire bus the line stays as the step before left it.
    Wait { ms: u16 },
    /// Write what there is to write, and then read, with a repeated start between the two. With neither, the address is
    /// called and nothing else. The clock is at most 100 kHz, which all of them can do, and an SCD30 stretches it.
    I2c { write: Bytes, read: u8 },
    /// Pull the select pin low, read, and let it go. The highest bit comes first, a bit is taken as the clock goes up
    /// (mode 0), and the clock is at most 4 MHz.
    Spi { read: u8 },
    /// Reset the bus. When somebody is there, write and then read. With `is_power`, hold the line high strongly right
    /// after the last bit and until the next step that is not a wait, because a sensor on two wires lives from it.
    OneWire { write: Bytes, read: u8, is_power: bool },
    /// Hold the line low for this long, let go of it, and measure how long it is low and high by turns, from the first
    /// time that the sensor pulls it low. There are [`MOST_PULSES`] lengths, and the shortest is about 25 us.
    Listen { low_ms: u8 },
}

/// How a [`Step`] went.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reply<'a> {
    /// It is done, and this is what was read. Without anything to read, it is [`Reply::DONE`].
    Bytes(&'a [u8]),
    /// The lengths that [`Step::Listen`] asks for, in microseconds. The first is the low one with which the sensor
    /// answers.
    Pulses(&'a [u16]),
    /// Nobody took the address, or nobody answered a reset or a call.
    NoAnswer,
}

impl Reply<'static> {
    pub const DONE: Self = Self::Bytes(&[]);
}
