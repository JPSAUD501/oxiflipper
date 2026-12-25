// SPDX-License-Identifier: GPL-3.0-only

use crate::{Bytes, Next, Step, Trouble};

/// How one kind of chip is asked. `Sensor` has one, and sees to what they have in common: a reply always has as many
/// bytes as the step before asked for, and nothing comes after the end.
pub trait Machine {
    /// Begins a measurement, from nothing or with a chip that already works.
    fn measure(&mut self, is_started: bool) -> Next;

    /// The step before is done, and this is what was read.
    fn reply(&mut self, bytes: &[u8]) -> Next;

    /// The step before had no answer.
    fn refused(&mut self) -> Next {
        Next::Trouble(Trouble::NoAnswer)
    }

    /// What puts it to sleep.
    fn stop(&self) -> Option<Step> {
        None
    }
}

pub fn wait(ms: u16) -> Next {
    Next::Do(Step::Wait { ms })
}

pub fn write<const N: usize>(bytes: [u8; N]) -> Next {
    ask(bytes, 0)
}

pub fn read(count: u8) -> Next {
    ask([], count)
}

pub fn ask<const N: usize>(bytes: [u8; N], count: u8) -> Next {
    Next::Do(Step::I2c { write: Bytes::new(bytes), read: count })
}

/// Two bytes, the high one first.
pub fn word(bytes: &[u8], at: usize) -> u16 {
    u16::from_be_bytes([bytes[at], bytes[at + 1]])
}
