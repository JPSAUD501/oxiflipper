// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_nfc::a::Uid;

use crate::{Card, Counters, Model};

/// The key of an Ultralight C that nobody gave another one, as people write it.
const FACTORY_KEY: [u8; 16] = *b"IEMKAERB!NACUOYF";
/// An empty message for phones: a start of length 0, and the end.
const NO_MESSAGE: [u8; 4] = [0x03, 0x00, 0xFE, 0x00];
/// How an NTAG I2C is set when it is new.
const REGISTERS: [[u8; 4]; 2] = [[0x01, 0x00, 0xF8, 0x48], [0x08, 0x01, 0x00, 0x00]];

impl Card {
    /// Makes it a new tag, as it leaves the maker, with a number of its own.
    ///
    /// `is_large` is the kind of an Ultralight EV1 with an H in its name, for small antennas.
    pub fn renew(&mut self, model: Model, is_large: bool, random: [u8; 6]) {
        self.clear();
        self.become_a(model);
        (0..model.pages()).for_each(|at| self.set(at, [0; 4]));

        let [a, b, c, d, e, f] = random;
        // The number of NXP comes first. The fourth byte may not be 88, and the last starts with 8 in all that were seen.
        self.set_uid(Uid::Seven([0x04, a, b, c | 1, d, e, f & 0x0F | 0x80]));

        self.version = match model {
            Model::Ultralight11 => [0, 4, 3, 1 + u8::from(is_large), 1, 0, 0x0B, 3],
            Model::Ultralight21 => [0, 4, 3, 1 + u8::from(is_large), 1, 0, 0x0E, 3],
            Model::Ntag213 => [0, 4, 4, 2, 1, 0, 0x0F, 3],
            Model::Ntag215 => [0, 4, 4, 2, 1, 0, 0x11, 3],
            Model::Ntag216 => [0, 4, 4, 2, 1, 0, 0x13, 3],
            Model::NtagI2c1k => [0, 4, 4, 5, 2, 1, 0x13, 3],
            Model::NtagI2c2k => [0, 4, 4, 5, 2, 1, 0x15, 3],
            Model::NtagI2cPlus1k => [0, 4, 4, 5, 2, 2, 0x13, 3],
            Model::NtagI2cPlus2k => [0, 4, 4, 5, 2, 2, 0x15, 3],
            Model::Ultralight | Model::UltralightC | Model::Ntag203 => [0; 8],
        };
        match model.counters() {
            Counters::None => {}
            Counters::Readings => self.counters[2] = Some(0),
            Counters::Three => (self.counters, self.tearing) = ([Some(0); 3], [Some(0xBD); 3]),
        }

        if let Some(first) = model.settings() {
            let has_strong_modulation = !model.is_plus() && (model.counters() == Counters::Readings || is_large);
            self.set(first, [u8::from(has_strong_modulation) << 2, 0, 0, 0xFF]);
            if !model.is_plus() {
                self.set(first + 1, [0, 5, 0, 0]);
                if let Some(locks) = model.late_locks() {
                    self.set(locks, [0, 0, 0, 0xBD]);
                }
            }
            self.set(first + 2, [0xFF; 4]);
        }
        self.fill(model);
    }

    /// What phones look for, the settings of an Ultralight C and the registers of an NTAG I2C.
    fn fill(&mut self, model: Model) {
        // In steps of 8 bytes. An NTAG I2C Plus comes without it, and Momentum's too.
        let size = match model {
            Model::Ntag203 | Model::Ntag213 => 0x12,
            Model::Ntag215 => 0x3E,
            Model::Ntag216 | Model::NtagI2c1k => 0x6D,
            Model::NtagI2c2k => 0xEA,
            _ => 0,
        };
        if size != 0 {
            self.set(3, [0xE1, 0x10, size, 0]);
        }
        match model {
            Model::Ultralight => self.set(4, [0xFF; 4]),
            Model::UltralightC => {
                self.set(42, [0x30, 0, 0, 0]);
                (44..).zip(FACTORY_KEY.as_chunks().0).for_each(|(at, page)| self.set(at, *page));
            }
            Model::Ntag213 => {
                // It says that the bytes of the locks are not for messages.
                self.set(4, [0x01, 0x03, 0xA0, 0x0C]);
                self.set(5, [0x34, 0x03, 0x00, 0xFE]);
            }
            Model::Ntag215 | Model::Ntag216 | Model::NtagI2c1k | Model::NtagI2c2k => self.set(4, NO_MESSAGE),
            _ => {}
        }
        if !model.has_sectors() {
            if size != 0 {
                let [check, _, low, high] = self.pages[2];
                self.set(2, [check, 0x48, low, high]);
            }
            return;
        }
        let registers = match model {
            Model::NtagI2c1k => [227, 229],
            Model::NtagI2c2k => [481, 483],
            _ => [232, 234],
        };
        for first in registers {
            (first..).zip(REGISTERS).for_each(|(at, page)| self.set(at, page));
        }
    }
}
