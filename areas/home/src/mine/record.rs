// SPDX-License-Identifier: GPL-3.0-only

//! What is kept of a problem that made the device start again.

use oxiflipper_design::{Fact as Line, Text};
use oxiflipper_ui::{Language, Stays};

use crate::crashes::Fact;

use super::words::*;

/// Each has to fit whole beside nothing, in portrait too.
const fn words(fact: Fact) -> Word {
    match fact {
        Fact::Doing => DOING,
        Fact::Reason => REASON,
        Fact::Place => CODE,
        Fact::Version => VERSION,
        Fact::OnFor => ON_FOR,
        Fact::StackLeft => STACK_LEFT,
        Fact::MemoryFree => MEMORY_LEFT,
        Fact::BluetoothCore => BLUETOOTH,
        Fact::Registers => REGISTERS,
    }
}

/// What was read of it so far. A line that is missing is not shown.
#[derive(Stays)]
pub struct Record([Text<{ Fact::LONGEST }>; Fact::ALL.len()]);

impl Default for Record {
    fn default() -> Self {
        Self([const { Text::EMPTY }; Fact::ALL.len()])
    }
}

impl Record {
    pub fn put(&mut self, fact: Fact, value: Text<{ Fact::LONGEST }>) {
        self.0[fact as usize] = value;
    }

    /// Those that there are, at the start, and how many.
    pub fn facts(&self, language: Language) -> ([Line<'_>; Fact::ALL.len()], usize) {
        let mut facts = [const { Line::new("", "") }; Fact::ALL.len()];
        let mut count = 0;
        for (fact, value) in Fact::ALL.into_iter().zip(&self.0).filter(|(_, value)| !value.as_str().is_empty()) {
            facts[count] = Line::new(words(fact).of(language), value.as_str());
            count += 1;
        }
        (facts, count)
    }

    pub fn made_up() -> Self {
        let mut record = Self::default();
        for (fact, value) in Fact::ALL.into_iter().zip([
            "infrared.send",
            "the stack ran over",
            "0801a2c4 infrared",
            "0.1.0, build 1a2b3c4d",
            "3 h 12 min",
            "0",
            "41,216",
            "2",
            "20001F40 00000000 0801A2C4 00000001 20003A10 00000000 00000004 00000000 00000000 00000000 00000000 20003A58",
        ]) {
            record.put(fact, Text::of(value));
        }
        record
    }
}
