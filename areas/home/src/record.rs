// SPDX-License-Identifier: GPL-3.0-only

//! What is kept of a problem that made the device start again.

use oxiflipper_design::{Fact as Line, Text};
use oxiflipper_ui::{Both, Language, Stays};

/// Each is a line of the file, by its key.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Fact {
    Doing,
    Reason,
    /// Where in the firmware it was. It means nothing to the person, who gives it to whoever helps them.
    Place,
    Version,
    OnFor,
    StackLeft,
    MemoryFree,
    BluetoothCore,
    Registers,
}

impl Fact {
    pub const ALL: [Self; 9] = [
        Self::Doing,
        Self::Reason,
        Self::Place,
        Self::Version,
        Self::OnFor,
        Self::StackLeft,
        Self::MemoryFree,
        Self::BluetoothCore,
        Self::Registers,
    ];
    /// Room for twelve registers of eight digits, with a space between them.
    pub const LONGEST: usize = 112;

    /// For whoever writes the file, `/ext/oxiflipper/crashes/<date>.txt`, as for whoever reads it.
    pub const fn key(self) -> &'static str {
        match self {
            Self::Doing => "Doing",
            Self::Reason => "Reason",
            Self::Place => "Where",
            Self::Version => "Version of the firmware",
            Self::OnFor => "On for",
            Self::StackLeft => "Stack left",
            Self::MemoryFree => "Memory free",
            Self::BluetoothCore => "Bluetooth core",
            Self::Registers => "Registers",
        }
    }

    pub fn of(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|fact| fact.key() == key)
    }

    /// Each has to fit whole beside nothing, in portrait too.
    const fn words(self) -> Both {
        match self {
            Self::Doing => Both("Doing", "Fazia"),
            Self::Reason => Both("Reason", "Motivo"),
            Self::Place => Both("Code", "Código"),
            Self::Version => Both("Version", "Versão"),
            Self::OnFor => Both("On for", "Ligado há"),
            Self::StackLeft => Both("Stack left", "Pilha livre"),
            Self::MemoryFree => Both("Memory left", "Memória"),
            Self::BluetoothCore => Both("Bluetooth", "Bluetooth"),
            Self::Registers => Both("Registers", "Registros"),
        }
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
    pub fn clear(&mut self) {
        self.0.iter_mut().for_each(|value| *value = Text::default());
    }

    pub fn put(&mut self, fact: Fact, value: Text<{ Fact::LONGEST }>) {
        self.0[fact as usize] = value;
    }

    /// Those that there are, at the start, and how many.
    pub fn facts(&self, language: Language) -> ([Line<'_>; Fact::ALL.len()], usize) {
        let mut facts = [const { Line::new("", "") }; Fact::ALL.len()];
        let mut count = 0;
        for (fact, value) in Fact::ALL.into_iter().zip(&self.0).filter(|(_, value)| !value.as_str().is_empty()) {
            facts[count] = Line::new(fact.words().of(language), value.as_str());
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
