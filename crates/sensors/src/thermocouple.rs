// SPDX-License-Identifier: GPL-3.0-only

//! The two chips of Maxim that read a thermocouple of type K. They measure all the time, and only talk.

use crate::machine::{Machine, word};
use crate::{Next, Reading, Step, ThermocoupleFault, Trouble};

#[derive(Clone, Copy, Debug)]
pub enum Thermocouple {
    /// 14 bits with a sign, in quarters of a degree. Then what is wrong, and how warm the chip is.
    Max31855,
    /// 12 bits without a sign, in quarters of a degree.
    Max6675,
}

impl Machine for Thermocouple {
    fn measure(&mut self, _: bool) -> Next {
        let read = match self {
            Self::Max31855 => 4,
            Self::Max6675 => 2,
        };
        Next::Do(Step::Spi { read })
    }

    fn reply(&mut self, bytes: &[u8]) -> Next {
        // Without a chip the line stays where it is. Unitemp takes 0xFFFF from a MAX6675 for a broken thermocouple.
        if bytes.iter().all(|&byte| byte == 0) || bytes.iter().all(|&byte| byte == 0xFF) {
            return Next::Trouble(Trouble::NoAnswer);
        }
        let (fault, quarters) = match self {
            Self::Max31855 => {
                let fault = match bytes[3] & 0b111 {
                    0 => None,
                    faults if faults & 0b001 != 0 => Some(ThermocoupleFault::Open),
                    faults if faults & 0b010 != 0 => Some(ThermocoupleFault::ShortToGround),
                    _ => Some(ThermocoupleFault::ShortToSupply),
                };
                (fault, word(bytes, 0).cast_signed() >> 2)
            }
            Self::Max6675 => {
                let fault = (bytes[1] & 0b100 != 0).then_some(ThermocoupleFault::Open);
                (fault, (word(bytes, 0) >> 3 & 0xFFF).cast_signed())
            }
        };
        match fault {
            Some(fault) => Next::Trouble(Trouble::Thermocouple(fault)),
            None => Next::Reading(Reading::temperature(f32::from(quarters) / 4.0)),
        }
    }
}
