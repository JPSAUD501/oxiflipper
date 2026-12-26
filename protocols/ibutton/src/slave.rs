// SPDX-License-Identifier: GPL-3.0-only

//! The 1-Wire bus from the side that answers.

use crate::{Dallas, Key, Model, Rom};

/// A key of Dallas, as a reader sees it.
///
/// What it does when the wire falls is known before that, so the driver has it at hand: [`answer`](Self::answer). All
/// else follows from how long the wire was low, once it rises again: [`rose`](Self::rose).
#[derive(Debug)]
pub struct Slave<'a> {
    dallas: Dallas,
    memory: &'a mut [u8],
    scratch: [u8; SCRATCH],
    /// Where the scratchpad goes in the memory.
    target: usize,
    /// Up to which place the scratchpad was written, and how that ended.
    status: u8,
    is_fast: bool,
    talk: Talk,
    news: Option<Served>,
}

/// Something to do to the wire by itself: wait, pull it low, and let go.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Hold {
    pub after: u32,
    pub low: u32,
}

/// What a reader got out of it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Served {
    /// It knows the whole number of the key.
    Identified,
    /// It wrote to the memory.
    Changed,
}

#[derive(Clone, Copy, Debug)]
enum Talk {
    /// Quiet until the next reset.
    Idle,
    /// The key says that it is there.
    Presence,
    Take {
        what: Take,
        /// The bits that came so far, from the top.
        value: u8,
        count: u8,
    },
    /// Each bit of the number that the reader wants is compared with that of this key.
    Match {
        at: u8,
    },
    Search {
        at: u8,
        stage: Stage,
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
    RomCommand,
    MemoryCommand,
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
    Rom,
    Memory,
    /// Where the scratchpad goes and how it ended, and then the scratchpad itself.
    Registers,
    /// Round and round, as only a DS1971 does.
    Scratch,
    Zeros,
}

#[derive(Clone, Copy, Debug)]
enum Stage {
    Bit,
    Opposite,
    Choice,
}

const SCRATCH: usize = 32;
/// The scratchpad was copied since it was written.
const ACCEPTED: u8 = 0x80;
/// Its last byte did not come whole.
const PARTIAL: u8 = 0x20;

/// How long a one may be at most. A reader pulls the wire for 1 to 15 us, and for 1 to 2 us at overdrive speed.
const LONGEST_ONE: u32 = 20;
const LONGEST_FAST_ONE: u32 = 2;
/// From these on it is a reset.
const RESET: u32 = 136;
const FAST_RESET: u32 = 48;
/// A reset that is longer than this also ends the overdrive.
const LONGEST_FAST_RESET: u32 = 80;
/// Beyond this the wire was not pulled by a reader. It is one without power, or held by something.
const LONGEST_RESET: u32 = 1200;

impl<'a> Slave<'a> {
    /// The memory has to be as large as that of the key, and nothing for one that has none.
    pub fn new(dallas: Dallas, memory: &'a mut [u8]) -> Option<Self> {
        let size = dallas.model.memory().map_or(0, |(_, size)| size);
        Some(Self {
            dallas,
            memory: memory.get_mut(..size)?,
            scratch: [0; SCRATCH],
            target: 0,
            status: 0,
            is_fast: false,
            talk: Talk::Idle,
            news: None,
        })
    }

    pub const fn key(&self) -> Key {
        Key::Dallas(self.dallas)
    }

    pub const fn memory(&self) -> &[u8] {
        self.memory
    }

    /// What a reader got since the last time that this was asked.
    pub const fn news(&mut self) -> Option<Served> {
        self.news.take()
    }

    /// Whether the reader told it to go on at overdrive speed, so that the driver has no time to lose.
    pub const fn is_fast(&self) -> bool {
        self.is_fast
    }

    /// For how long to pull the wire too when the reader pulls it the next time. None is not at all.
    pub fn answer(&self) -> Option<u32> {
        let bit = match self.talk {
            Talk::Say { what, at, bit } => self.byte(what, at) >> bit & 1 == 1,
            Talk::Search { at, stage: Stage::Bit } => self.dallas.rom.bit(at),
            Talk::Search { at, stage: Stage::Opposite } => !self.dallas.rom.bit(at),
            _ => true,
        };
        (!bit).then_some(if self.is_fast { 3 } else { 30 })
    }

    /// The wire is high again after it was low for this long, whoever pulled it.
    pub fn rose(&mut self, low: u32) -> Option<Hold> {
        if low > LONGEST_RESET {
            self.is_fast = false;
            self.talk = Talk::Idle;
            return None;
        }
        if low >= if self.is_fast { FAST_RESET } else { RESET } {
            self.is_fast &= low <= LONGEST_FAST_RESET;
            self.reset();
            // Upstream does not wait at overdrive speed, but takes about as long to get there as the datasheet asks for.
            return Some(if self.is_fast { Hold { after: 2, low: 10 } } else { Hold { after: 20, low: 100 } });
        }
        let bit = low <= if self.is_fast { LONGEST_FAST_ONE } else { LONGEST_ONE };
        self.talk = self.next(bit);
        None
    }

    fn reset(&mut self) {
        if let Talk::Take { what: Take::Scratch(_), count: 1.., .. } = self.talk {
            self.status |= PARTIAL;
        }
        self.talk = Talk::Presence;
    }

    fn byte(&self, what: Say, at: usize) -> u8 {
        let byte = match what {
            Say::Rom => self.dallas.rom.0.get(at),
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
            Talk::Presence => Talk::take(Take::RomCommand),
            Talk::Take { what, value, count } => {
                let value = value >> 1 | u8::from(bit) << 7;
                if count == 7 { self.took(what, value) } else { Talk::Take { what, value, count: count + 1 } }
            }
            Talk::Match { at } if bit == self.dallas.rom.bit(at) => {
                if at == Rom::BITS - 1 {
                    self.identified()
                } else {
                    Talk::Match { at: at + 1 }
                }
            }
            // The other ones of its kind have to go on at regular speed until the next reset.
            Talk::Match { .. } => {
                self.is_fast = false;
                Talk::Idle
            }
            Talk::Search { at, stage: Stage::Bit } => Talk::Search { at, stage: Stage::Opposite },
            Talk::Search { at, stage: Stage::Opposite } => Talk::Search { at, stage: Stage::Choice },
            Talk::Search { at, stage: Stage::Choice } if bit != self.dallas.rom.bit(at) => Talk::Idle,
            Talk::Search { at, .. } if at == Rom::BITS - 1 => self.identified(),
            Talk::Search { at, .. } => Talk::Search { at: at + 1, stage: Stage::Bit },
            Talk::Say { what, at, bit: 7 } => match what {
                Say::Rom if at == 7 => self.identified(),
                Say::Rom | Say::Memory | Say::Registers | Say::Scratch => Talk::Say { what, at: at + 1, bit: 0 },
                Say::Zeros => Talk::say(Say::Zeros),
            },
            Talk::Say { what, at, bit } => Talk::Say { what, at, bit: bit + 1 },
        }
    }

    fn identified(&mut self) -> Talk {
        self.news = self.news.or(Some(Served::Identified));
        self.chosen()
    }

    /// The reader talks to this key from now on.
    const fn chosen(&self) -> Talk {
        if self.memory.is_empty() { Talk::Idle } else { Talk::take(Take::MemoryCommand) }
    }

    fn took(&mut self, what: Take, byte: u8) -> Talk {
        let is_eeprom = self.dallas.model == Model::Ds1971;
        match what {
            Take::RomCommand => self.rom_command(byte),
            Take::MemoryCommand => match byte {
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

    const fn rom_command(&mut self, command: u8) -> Talk {
        match (command, self.dallas.model) {
            (0x33, _) | (0x0F, Model::Ds1990 | Model::Ds1420) => Talk::say(Say::Rom),
            (0x55, _) => Talk::Match { at: 0 },
            (0xF0, _) => Talk::Search { at: 0, stage: Stage::Bit },
            (0xCC, _) => self.chosen(),
            (0x3C, Model::Ds1996) => {
                self.is_fast = true;
                self.chosen()
            }
            (0x69, Model::Ds1996) => {
                self.is_fast = true;
                Talk::Match { at: 0 }
            }
            _ => Talk::Idle,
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
