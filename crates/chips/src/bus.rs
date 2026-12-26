// SPDX-License-Identifier: GPL-3.0-only

use core::fmt;
use core::ops::Deref;

/// The most that a driver reads at once.
pub const LONGEST_READ: usize = 128;

/// What a driver wants next.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Step {
    Write(Bytes),
    Read(usize),
    /// Writes, and then reads without giving the bus back in between: a repeated start on I2C, and the same select on
    /// SPI.
    Ask(Bytes, usize),
    /// Nothing on the bus for this many microseconds. A longer wait is as good.
    Wait(u32),
}

/// The bytes of one write.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Bytes {
    bytes: [u8; 5],
    length: u8,
}

/// Nobody answered at the address, or the answer was cut.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Failed;

pub trait Chip {
    /// What the driver has to say to whoever uses it.
    type Fact;

    /// The 7 bits of its address on I2C. It can change from one step to the next while a driver looks for its chip.
    /// None is a chip on SPI, which a pin selects.
    fn address(&self) -> Option<u8>;

    /// The same step again until it is answered.
    fn step(&self) -> Step;

    /// The bytes that were read, or no bytes after a write and a wait.
    fn answer(&mut self, answer: Result<&[u8], Failed>) -> Option<Self::Fact>;

    /// What to do once before nobody asks the chip any more, if it can sleep.
    fn off(&self) -> Option<Step> {
        None
    }
}

impl Bytes {
    pub(crate) const fn new<const COUNT: usize>(from: [u8; COUNT]) -> Self {
        const { assert!(COUNT <= 5, "no chip is written more at once") };
        let mut bytes = [0; 5];
        let mut at = 0;
        while at < COUNT {
            bytes[at] = from[at];
            at += 1;
        }
        Self { bytes, length: COUNT as u8 }
    }
}

impl Deref for Bytes {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        &self.bytes[..usize::from(self.length)]
    }
}

impl fmt::Debug for Bytes {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:02X?}", &**self)
    }
}

impl Step {
    pub(crate) const fn write<const COUNT: usize>(bytes: [u8; COUNT]) -> Self {
        Self::Write(Bytes::new(bytes))
    }

    /// Reads registers from this one on.
    pub(crate) const fn ask(register: u8, count: usize) -> Self {
        Self::Ask(Bytes::new([register]), count)
    }
}

/// The answer, when it has as many bytes as were asked for.
pub(crate) fn whole<const COUNT: usize>(answer: Result<&[u8], Failed>) -> Option<[u8; COUNT]> {
    answer.ok()?.try_into().ok()
}
