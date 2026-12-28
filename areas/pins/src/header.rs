// SPDX-License-Identifier: GPL-3.0-only

//! The 18 holes at the top of the device, as they are printed on the case, and what each is wired to (Read in Momentum,
//! `furi_hal_resources.c`). After them come the two places inside that a pin leads to.

use oxiflipper_design::Text;
use oxiflipper_ports::{Pin, Use};
use oxiflipper_ui::{Both, Sight};

use crate::{options::Options, words};

/// One of the holes, from 1 to 18, or a place inside.
#[derive(Clone, Copy)]
pub(crate) struct Hole {
    /// The letters on the case. A place inside has none.
    pub letters: &'static str,
    /// The pin of the chip. Power and ground have none.
    pub chip: &'static str,
    pub what: Both,
}

pub(crate) const FREE: Both = Both("High, low, read a level", "Alto, baixo, ler nível");

const fn hole(letters: &'static str, chip: &'static str, what: Both) -> Hole {
    Hole { letters, chip, what }
}

/// Those that all go high and low together.
pub(crate) const CONTROLLED: &[u8] = &[2, 3, 4, 5, 6, 7, 15, 16];

/// How many there are on the case.
pub(crate) const ON_THE_CASE: usize = 18;

const SPEAKER: Both = Both("Speaker", "Alto-falante");
const LIGHT: Both = Both("IR light", "Luz IV");

pub(crate) const HOLES: [Hole; Pin::PLACES] = [
    hole("5V", "", Both("5 V power, on when you ask for it", "Energia de 5 V, liga quando você pede")),
    hole("A7", "PA7", FREE),
    hole("A6", "PA6", FREE),
    hole("A4", "PA4", FREE),
    hole("B3", "PB3", FREE),
    hole("B2", "PB2", FREE),
    hole("C3", "PC3", FREE),
    hole("GND", "", words::GROUND),
    hole("3V3", "", Both("3.3 V power. The SD card uses it too", "Energia de 3,3 V. O cartão SD também usa")),
    hole("SWC", "PA14", Both("Clock for a debugger", "Relógio do depurador")),
    hole("GND", "", words::GROUND),
    hole("SIO", "PA13", Both("Data for a debugger", "Dados do depurador")),
    hole("TX", "PB6", Both("Serial output", "Saída serial")),
    hole("RX", "PB7", Both("Serial input", "Entrada serial")),
    hole("C1", "PC1", FREE),
    hole("C0", "PC0", FREE),
    hole("1W", "PB14", Both("Contact for iButton keys", "Contato de chaves iButton")),
    hole("GND", "", words::GROUND),
    hole("", "PB8", Both("The speaker, inside", "O alto-falante, por dentro")),
    hole("", "PB9", Both("The infrared light, inside", "A luz IV, por dentro")),
];

/// "2 · A7".
pub(crate) fn label(number: u8, sight: &Sight<'_, Options>) -> Text<16> {
    match number {
        19 => Text::of(sight.say(SPEAKER)),
        20 => Text::of(sight.say(LIGHT)),
        _ => Text::from_format(format_args!("{number} · {}", letters(number))),
    }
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
