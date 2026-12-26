// SPDX-License-Identifier: GPL-3.0-only

use crate::{Address, AddressKind};

/// The most bytes in one signal.
pub const LONGEST: usize = 31;

/// The time from one signal to the next, at least and at most, in units of 0.625 ms.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Pace {
    pub least: u16,
    pub most: u16,
}

/// How strong a signal is: one of the 32 steps of the radio.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Power(u8);

/// A signal that goes out again and again, to nobody in particular, on all three channels, and that nobody can connect to.
/// It has an address of its own, and goes on beside the connection of a phone.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Beacon {
    pub address: Address,
    pub kind: AddressKind,
    pub pace: Pace,
    pub power: Power,
    data: [u8; LONGEST],
    length: u8,
}

impl Pace {
    /// The shortest and the longest that the radio can.
    const LIMITS: (u32, u32) = (20, 10_240);

    /// In milliseconds. What the radio cannot do becomes the closest that it can, and the second is never before the
    /// first.
    pub const fn between(least: u32, most: u32) -> Self {
        const fn units(ms: u32) -> u16 {
            let (shortest, longest) = Pace::LIMITS;
            let ms = if ms < shortest {
                shortest
            } else if ms > longest {
                longest
            } else {
                ms
            };
            (ms * 8 / 5) as u16
        }
        let (least, most) = (units(least), units(most));
        Self { least, most: if most < least { least } else { most } }
    }

    /// Whether the radio can do it. One that [`between`](Self::between) made always is.
    pub const fn is_possible(self) -> bool {
        let Self { least: shortest, most: longest } = Self::between(Self::LIMITS.0, Self::LIMITS.1);
        shortest <= self.least && self.least <= self.most && self.most <= longest
    }
}

impl Power {
    /// What each step is, in hundredths of a dBm, as ST's documentation of the command has it.
    const STEPS: [i16; 32] = [
        -4000, -2085, -1975, -1885, -1760, -1650, -1525, -1410, -1315, -1205, -1090, -990, -885, -780, -690, -590,
        -495, -400, -315, -245, -180, -130, -85, -50, -15, 0, 100, 200, 300, 400, 500, 600,
    ];

    /// The step with this number, from 0 to 31. Only so can each of them be asked for, because some are closer to each
    /// other than one dBm.
    pub const fn of_step(step: u8) -> Option<Self> {
        if (step as usize) < Self::STEPS.len() { Some(Self(step)) } else { None }
    }

    /// The strongest that is not over this many dBm, or the weakest that there is.
    pub fn up_to_dbm(dbm: i8) -> Self {
        let step = Self::STEPS.partition_point(|step| *step <= i16::from(dbm) * 100);
        Self(u8::try_from(step.saturating_sub(1)).unwrap_or(0))
    }

    /// The number of the step, from 0 to 31.
    pub const fn step(self) -> u8 {
        self.0
    }
}

impl Beacon {
    /// None when the data is empty or does not fit in a signal.
    pub fn new(address: Address, kind: AddressKind, pace: Pace, power: Power, data: &[u8]) -> Option<Self> {
        let mut bytes = [0; LONGEST];
        bytes.get_mut(..data.len()).filter(|room| !room.is_empty())?.copy_from_slice(data);
        let length = u8::try_from(data.len()).ok()?;
        Some(Self { address, kind, pace, power, data: bytes, length })
    }

    pub fn data(&self) -> &[u8] {
        self.data.get(..usize::from(self.length)).unwrap_or(&[])
    }
}

/// The parts of a signal, each a kind and its bytes.
#[derive(Clone, Copy, Debug)]
pub struct Structures<'a>(&'a [u8]);

/// A part says that it is longer than what is left.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Incomplete;

/// The parts of the data of a signal, each of which has its own length.
pub const fn structures(data: &[u8]) -> Structures<'_> {
    Structures(data)
}

impl<'a> Iterator for Structures<'a> {
    type Item = Result<(u8, &'a [u8]), Incomplete>;

    fn next(&mut self) -> Option<Self::Item> {
        let (length, rest) = self.0.split_first()?;
        self.0 = &[];
        // Zeros at the end are what is left of a signal that is shorter than its room.
        if *length == 0 {
            return rest.iter().any(|byte| *byte != 0).then_some(Err(Incomplete));
        }
        let Some((part, rest)) = rest.split_at_checked(usize::from(*length)) else { return Some(Err(Incomplete)) };
        self.0 = rest;
        part.split_first().map(|(kind, bytes)| Ok((*kind, bytes)))
    }
}
