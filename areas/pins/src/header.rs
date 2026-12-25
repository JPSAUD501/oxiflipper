// SPDX-License-Identifier: GPL-3.0-only

//! The 18 holes at the top of the device, as they are printed on the case, and what each is wired to (Read in Momentum,
//! `furi_hal_resources.c`).

use oxiflipper_design::Text;
use oxiflipper_ui::Both;

use crate::words;

/// One of the eight pins that nothing in the device uses.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pin {
    A7,
    A6,
    A4,
    B3,
    B2,
    C3,
    C1,
    C0,
}

impl Pin {
    pub const ALL: [Self; 8] = [Self::A7, Self::A6, Self::A4, Self::B3, Self::B2, Self::C3, Self::C1, Self::C0];

    /// As on the case.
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
        }
    }

    pub fn numbered(number: u8) -> Option<Self> {
        Self::ALL.into_iter().find(|pin| pin.number() == number)
    }

    /// Its place in a set of pins.
    pub(crate) const fn bit(self) -> u8 {
        1 << self as u8
    }

    /// Whether its voltage can be measured.
    pub const fn measures(self) -> bool {
        !matches!(self, Self::B3 | Self::B2)
    }

    /// Whether there is a timer that can make a wave on it.
    pub const fn makes_waves(self) -> bool {
        matches!(self, Self::A7 | Self::A4)
    }
}

/// One of the holes, from 1 to 18.
#[derive(Clone, Copy)]
pub(crate) struct Hole {
    /// The letters on the case.
    pub letters: &'static str,
    /// The pin of the chip. Power and ground have none.
    pub chip: &'static str,
    pub what: Both,
}

const FREE: Both = Both("High, low, read a level", "Alto, baixo, ler nível");

const fn hole(letters: &'static str, chip: &'static str, what: Both) -> Hole {
    Hole { letters, chip, what }
}

pub(crate) const HOLES: [Hole; 18] = [
    hole("5V", "", Both("5 V power, on when you ask for it", "Energia de 5 V, liga quando você pede")),
    hole("A7", "PA7", FREE),
    hole("A6", "PA6", FREE),
    hole("A4", "PA4", FREE),
    hole("B3", "PB3", FREE),
    hole("B2", "PB2", FREE),
    hole("C3", "PC3", FREE),
    hole("GND", "", words::GROUND),
    hole(
        "3V3",
        "",
        Both(
            "3.3 V power, always on. The SD card uses it too",
            "Energia de 3,3 V, sempre ligada. O cartão SD também usa",
        ),
    ),
    hole("SWC", "PA14", Both("Clock for a debugger", "Relógio do depurador")),
    hole("GND", "", words::GROUND),
    hole("SIO", "PA13", Both("Data for a debugger", "Dados do depurador")),
    hole("TX", "PB6", Both("Serial output", "Saída serial")),
    hole("RX", "PB7", Both("Serial input", "Entrada serial")),
    hole("C1", "PC1", FREE),
    hole("C0", "PC0", FREE),
    hole("1W", "PB14", Both("Contact for iButton keys", "Contato de chaves iButton")),
    hole("GND", "", words::GROUND),
];

/// "2 · A7".
pub(crate) fn label(number: u8) -> Text<16> {
    Text::from_format(format_args!("{number} · {}", letters(number)))
}

pub(crate) fn letters(number: u8) -> &'static str {
    HOLES.get(usize::from(number).wrapping_sub(1)).map_or("", |hole| hole.letters)
}

/// What a hole does right now.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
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

impl Use {
    pub(crate) const fn words(self) -> Both {
        match self {
            Self::Unknown => Both("", ""),
            Self::Free => Both("Free", "Livre"),
            Self::High => words::HIGH,
            Self::Low => words::LOW,
            Self::Wave => words::WAVE,
            Self::InUse => Both("In use", "Em uso"),
            Self::On => Both("On", "Ligado"),
            Self::Off => Both("Off", "Desligado"),
            Self::Ground => words::GROUND,
        }
    }
}
