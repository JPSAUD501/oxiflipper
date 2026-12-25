// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_avr::{Chip, Level, Memory, Step};

/// How long the chip writes, in milliseconds. While it does it takes nothing else, and its flash reads as FF.
const WRITING: u16 = 5;

/// A chip as the one in `tools/codes/memories/avr.c`, and the pins that it hangs on.
pub struct Pretend {
    pub chip: &'static Chip,
    /// The fastest clock that it follows. Up to the other one it answers wrong.
    pub clock: u32,
    pub nearly: u32,
    pub flash: Vec<u8>,
    pub eeprom: Vec<u8>,
    pub fuses: [u8; 4],
    /// Bits that always read as one.
    pub missing_fuse_bits: u8,
    pub is_held: bool,
    /// Every step, as the recorder writes it.
    pub told: Vec<String>,
    page: [u8; 256],
    segment: u32,
    now: u32,
    busy: u16,
    turns: u8,
}

/// As the C fills its chip.
pub fn content(at: u32) -> u8 {
    (at * 31 + (at >> 8) * 7 + 5) as u8
}

pub fn hex_of(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02X}")).collect()
}

pub fn unhex(text: &str) -> Vec<u8> {
    (0..text.len()).step_by(2).map(|at| u8::from_str_radix(&text[at..at + 2], 16).unwrap()).collect()
}

impl Pretend {
    pub fn new(chip: &'static Chip) -> Self {
        Self {
            chip,
            clock: 1_000_000,
            nearly: 1_000_000,
            flash: (0..chip.flash).map(content).collect(),
            eeprom: (0..chip.size(Memory::Eeprom)).map(|at| content(at + 77)).collect(),
            fuses: [0; 4],
            missing_fuse_bits: 0,
            is_held: false,
            told: Vec::new(),
            page: [0xFF; 256],
            segment: 0,
            now: 1_000_000,
            busy: 0,
            turns: 0,
        }
    }

    /// Does a step, and gives what was read.
    pub fn obey<T>(&mut self, step: Step<'_, T>) -> Vec<u8> {
        let name = |level| if level == Level::High { "high" } else { "low" };
        match step {
            Step::Take { reset, clock } => {
                self.now = clock;
                self.is_held = true;
                self.told.push(format!("take {clock} {}", name(reset)));
            }
            Step::Reset(level) => self.told.push(format!("reset {}", name(level))),
            Step::Wait(milliseconds) => {
                self.busy = self.busy.saturating_sub(milliseconds);
                self.told.push(format!("wait {milliseconds}"));
            }
            Step::Release => {
                self.is_held = false;
                self.told.push("release".to_owned());
            }
            Step::Exchange(bytes) => return bytes.chunks(4).flat_map(|sent| self.hear(sent)).collect(),
            Step::Content { .. } | Step::Done(_) => panic!("it is not for the chip"),
        }
        Vec::new()
    }

    fn hear(&mut self, sent: &[u8]) -> [u8; 4] {
        let [a, b, c, d] = sent.try_into().unwrap();
        let mut heard = [0, a, b, self.answer([a, b, c, d])];
        if self.now > self.nearly {
            heard = [0xFF; 4];
        } else if self.now > self.clock {
            self.turns += 1;
            heard[3] = heard[3].wrapping_add(self.turns);
        }
        self.told.push(format!("{} > {}", hex_of(sent), hex_of(&heard)));
        heard
    }

    fn answer(&mut self, sent: [u8; 4]) -> u8 {
        let [a, b, c, d] = sent;
        let word = usize::from(u16::from_be_bytes([b, c]));
        let at = (self.segment as usize) << 17 | word << 1 | usize::from(a >> 3 & 1);
        if self.busy > 0 {
            assert!(matches!(a, 0x20 | 0x28 | 0xA0 | 0x50 | 0x58), "{} while it writes", hex_of(&sent));
            return 0xFF;
        }
        match (a, b) {
            (0xAC, 0x53) => {}
            (0xAC, 0x80) => {
                self.flash.fill(0xFF);
                self.eeprom.fill(0xFF);
                self.fuses[3] = 0xFF;
            }
            (0xAC, _) => {
                let which = match b {
                    0xA0 => 0,
                    0xA8 => 1,
                    0xA4 => 2,
                    0xE0 => 3,
                    _ => panic!("{} is no order", hex_of(&sent)),
                };
                self.fuses[which] = d | self.missing_fuse_bits;
                self.busy = WRITING;
            }
            (0x30, _) => return self.chip.signature.0[usize::from(c)],
            (0x20 | 0x28, _) => return self.flash[at],
            (0x40 | 0x48, _) => match self.chip.page {
                Some(page) => self.page[at % usize::from(page)] = d,
                None => {
                    self.flash[at] &= d;
                    self.busy = WRITING;
                }
            },
            (0x4C, _) => {
                let page = usize::from(self.chip.page.unwrap());
                for (byte, new) in self.flash[at / page * page..].iter_mut().zip(&self.page[..page]) {
                    *byte &= new;
                }
                self.page.fill(0xFF);
                self.busy = WRITING;
            }
            (0x4D, _) => self.segment = c.into(),
            (0xA0, _) => return self.eeprom[word],
            (0xC0, _) => {
                self.eeprom[word] = d;
                self.busy = WRITING;
            }
            (0x50, _) => return self.fuses[if b == 0 { 0 } else { 2 }],
            (0x58, _) => return self.fuses[if b == 0 { 3 } else { 1 }],
            _ => panic!("{} is no instruction", hex_of(&sent)),
        }
        c
    }
}
