// SPDX-License-Identifier: GPL-3.0-only

//! The 18 holes at the top of the device, as they are printed on the case, and what each is wired to (Read in Momentum,
//! `furi_hal_resources.c`).

use oxiflipper_design::Text;
use oxiflipper_ports::Use;
use oxiflipper_ui::Both;

use crate::words;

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
pub(crate) const fn words_of(now: Use) -> Both {
    match now {
        Use::Unknown => Both("", ""),
        Use::Free => Both("Free", "Livre"),
        Use::High => words::HIGH,
        Use::Low => words::LOW,
        Use::Wave => words::WAVE,
        Use::InUse => Both("In use", "Em uso"),
        Use::On => Both("On", "Ligado"),
        Use::Off => Both("Off", "Desligado"),
        Use::Ground => words::GROUND,
    }
}
