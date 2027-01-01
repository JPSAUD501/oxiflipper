// SPDX-License-Identifier: GPL-3.0-only

//! The 1-Wire bus from the side that answers.

use oxiflipper_edges::{Hold, Key};

use crate::picking::{Does, Picking, Rose};
use crate::{Dallas, Model};

/// A key of Dallas, as a reader sees it.
///
/// What it does when the wire falls is known before that, so the driver has it at hand: [`answer`](Key::answer). All
/// else follows from how long the wire was low, once it rises again: [`rose`](Key::rose).
#[derive(Debug)]
pub struct Slave<'a> {
    dallas: Dallas,
    memory: &'a mut [u8],
    scratch: [u8; SCRATCH],
    /// Where the scratchpad goes in the memory.
    target: usize,
    /// Up to which place the scratchpad was written, and how that ended.
    status: u8,
    picking: Picking,
    /// What goes on since the reader has picked this key.
    talk: Talk,
    /// How many ones of its answers since the last reset somebody else made a zero of.
    against: u8,
    news: Option<Served>,
}

/// What a reader got out of it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Served {
    /// It knows the whole number of the key.
    Identified,
    /// It wrote to the memory.
    Changed,
    /// Another key pulls the wire as well, so the reader got nothing that it can use.
    Crowded,
}

#[derive(Clone, Copy, Debug)]
enum Talk {
    Idle,
    Take {
        what: Take,
        /// The bits that came so far, from the top.
        value: u8,
        count: u8,
    },
    Say {
        what: Say,
        at: usize,
        bit: u8,
    },
}

/// What the next byte from the reader is.
#[derive(Clone, Copy, Debug)]
enum Take {
    Command,
    /// The low half first.
    Address {
        command: AddressCommand,
        low: Option<u8>,
    },
    /// Goes to this place in the scratchpad.
    Scratch(usize),
    /// This byte of the pattern that has to be right before anything is copied.
    Pattern(usize),
}

#[derive(Clone, Copy, Debug)]
enum AddressCommand {
    ReadMemory,
    WriteScratch,
    ReadScratch,
}

#[derive(Clone, Copy, Debug)]
enum Say {
    Memory,
    /// Where the scratchpad goes and how it ended, and then the scratchpad itself.
    Registers,
    /// Round and round, as only a DS1971 does.
    Scratch,
    Zeros,
}

const SCRATCH: usize = 32;
/// The scratchpad was copied since it was written.
const ACCEPTED: u8 = 0x80;
/// Its last byte did not come whole.
const PARTIAL: u8 = 0x20;

/// So many ones that came out as zeros are another key, and not a reader that pulled for too long once.
const SURE: u8 = 3;

impl<'a> Slave<'a> {
    /// The memory has to be as large as that of the key, and nothing for one that has none.
    pub fn new(dallas: Dallas, memory: &'a mut [u8]) -> Option<Self> {
        let size = dallas.model.memory().map_or(0, |(_, size)| size);
        let does = Does {
            answers_old_read: matches!(dallas.model, Model::Ds1990 | Model::Ds1420),
            knows_overdrive: dallas.model == Model::Ds1996,
        };
        Some(Self {
            dallas,
            memory: memory.get_mut(..size)?,
            scratch: [0; SCRATCH],
            target: 0,
            status: 0,
            picking: Picking::new(dallas.rom, does),
            talk: Talk::Idle,
            against: 0,
            news: None,
        })
    }

    pub const fn key(&self) -> crate::Key {
        crate::Key::Dallas(self.dallas)
    }

    pub const fn memory(&self) -> &[u8] {
        self.memory
    }

    /// What a reader got since the last time that this was asked.
    pub const fn news(&mut self) -> Option<Served> {
        self.news.take()
    }

    fn reset(&mut self) {
        if let Talk::Take { what: Take::Scratch(_), count: 1.., .. } = self.talk {
            self.status |= PARTIAL;
        }
        (self.talk, self.against) = (Talk::Idle, 0);
    }

    fn byte(&self, what: Say, at: usize) -> u8 {
        let byte = match what {
            Say::Memory => self.memory.get(at),
            Say::Registers => return self.register(at),
            Say::Scratch => self.scratch.get(at % SCRATCH),
            Say::Zeros => Some(&0),
        };
        byte.copied().unwrap_or(0xFF)
    }

    fn register(&self, at: usize) -> u8 {
        match at {
            0 => self.target as u8,
            1 => (self.target >> 8) as u8,
            2 => self.status,
            _ => self.scratch.get(self.target % SCRATCH + at - 3).copied().unwrap_or(0xFF),
        }
    }

    fn next(&mut self, bit: bool) -> Talk {
        match self.talk {
            Talk::Idle => Talk::Idle,
            Talk::Take { what, value, count } => {
                let value = value >> 1 | u8::from(bit) << 7;
                if count == 7 { self.took(what, value) } else { Talk::Take { what, value, count: count + 1 } }
            }
            Talk::Say { what, at, bit: 7 } => match what {
                Say::Memory | Say::Registers | Say::Scratch => Talk::Say { what, at: at + 1, bit: 0 },
                Say::Zeros => Talk::say(Say::Zeros),
            },
            Talk::Say { what, at, bit } => Talk::Say { what, at, bit: bit + 1 },
        }
    }

    fn took(&mut self, what: Take, byte: u8) -> Talk {
        let is_eeprom = self.dallas.model == Model::Ds1971;
        match what {
            Take::Command => match byte {
                0xF0 => {
                    if is_eeprom {
                        // It is read through the scratchpad.
                        self.scratch.copy_from_slice(self.memory);
                    }
                    Talk::address(AddressCommand::ReadMemory)
                }
                0x0F => Talk::address(AddressCommand::WriteScratch),
                0xAA if is_eeprom => Talk::address(AddressCommand::ReadScratch),
                0xAA => Talk::say(Say::Registers),
                0x55 => Talk::take(Take::Pattern(0)),
                _ => Talk::Idle,
            },
            Take::Address { command, low: None } if !is_eeprom => {
                Talk::take(Take::Address { command, low: Some(byte) })
            }
            Take::Address { command, low } => {
                let place = low.map_or(usize::from(byte), |low| u16::from_le_bytes([low, byte]).into());
                self.addressed(command, place)
            }
            Take::Scratch(at) => {
                if let Some(place) = self.scratch.get_mut(at) {
                    *place = byte;
                    self.status = at as u8;
                }
                Talk::take(Take::Scratch(if is_eeprom { (at + 1) % SCRATCH } else { at + 1 }))
            }
            Take::Pattern(at) => {
                let (expected, last) = if is_eeprom { (0xA5, 0) } else { (self.register(at), 2) };
                if byte != expected {
                    Talk::Idle
                } else if at < last {
                    Talk::take(Take::Pattern(at + 1))
                } else {
                    self.copy()
                }
            }
        }
    }

    fn addressed(&mut self, command: AddressCommand, place: usize) -> Talk {
        match (command, self.dallas.model) {
            (AddressCommand::WriteScratch, Model::Ds1971) => Talk::take(Take::Scratch(place % SCRATCH)),
            (_, Model::Ds1971) => Talk::Say { what: Say::Scratch, at: place, bit: 0 },
            (AddressCommand::WriteScratch, _) => {
                self.target = place;
                self.status = (place % SCRATCH) as u8;
                Talk::take(Take::Scratch(place % SCRATCH))
            }
            (AddressCommand::ReadMemory | AddressCommand::ReadScratch, _) => {
                self.target = place;
                Talk::Say { what: Say::Memory, at: place, bit: 0 }
            }
        }
    }

    /// Takes the scratchpad into the memory.
    fn copy(&mut self) -> Talk {
        if self.dallas.model == Model::Ds1971 {
            self.memory.copy_from_slice(&self.scratch);
            self.news = Some(Served::Changed);
            return Talk::Idle;
        }
        let from = self.target % SCRATCH;
        let end = usize::from(self.status) % SCRATCH;
        let page = self.target - from;
        if let (Some(memory), Some(scratch)) =
            (self.memory.get_mut(self.target..=page + end), self.scratch.get(from..=end))
        {
            memory.copy_from_slice(scratch);
            self.status |= ACCEPTED;
            self.news = Some(Served::Changed);
        }
        Talk::say(Say::Zeros)
    }
}

impl Key for Slave<'_> {
    fn answer(&self) -> Option<u32> {
        self.picking.answer(|| match self.talk {
            Talk::Say { what, at, bit } => self.byte(what, at) >> bit & 1 == 1,
            Talk::Idle | Talk::Take { .. } => true,
        })
    }

    fn rose(&mut self, low: u32) -> Option<Hold> {
        // The time first, because at overdrive speed there is none to look at the rest.
        if self.picking.is_surely_zero(low)
            && (self.picking.says_number() || matches!(self.talk, Talk::Say { .. }))
            && self.answer().is_none()
        {
            self.against = self.against.saturating_add(1);
            if self.against == SURE {
                self.news = Some(Served::Crowded);
            }
        }
        match self.picking.rose(low) {
            Rose::Dead => self.talk = Talk::Idle,
            Rose::Crowded => {
                self.talk = Talk::Idle;
                self.news = Some(Served::Crowded);
            }
            Rose::Reset(hold) => {
                self.reset();
                return Some(hold);
            }
            Rose::Picking => {}
            Rose::Picked { is_identified } => {
                if is_identified && self.against < SURE {
                    self.news = self.news.or(Some(Served::Identified));
                }
                self.talk = if self.memory.is_empty() { Talk::Idle } else { Talk::take(Take::Command) };
            }
            Rose::Bit(bit) => self.talk = self.next(bit),
        }
        None
    }

    fn missed(&mut self) {
        self.picking.missed();
    }

    fn is_fast(&self) -> bool {
        self.picking.is_fast()
    }
}

impl Talk {
    const fn take(what: Take) -> Self {
        Self::Take { what, value: 0, count: 0 }
    }

    const fn address(command: AddressCommand) -> Self {
        Self::take(Take::Address { command, low: None })
    }

    const fn say(what: Say) -> Self {
        Self::Say { what, at: 0, bit: 0 }
    }
}
