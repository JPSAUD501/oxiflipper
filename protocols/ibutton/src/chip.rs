// SPDX-License-Identifier: GPL-3.0-only

//! A chip on 1-Wire that somebody makes up, such as a thermometer that is none.

use oxiflipper_edges::{Hold, Key};

use crate::Rom;
use crate::picking::{Does, Picking, Rose};

/// One command that a [`Chip`] knows, once it was picked.
///
/// A master leaves no time to think between what it asks and what it hears, so all that the chip says is there before.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Command<'a> {
    pub code: u8,
    /// How many bytes the master sends after it. At most [`Chip::TAKES`].
    pub takes: u8,
    /// What the chip says then, from the lowest bit of the first byte. After it there are ones, up to the next reset.
    pub says: &'a [u8],
    /// The first two bytes that it takes, the low one first, are the place in `says` where it begins, as for a memory.
    pub is_addressed: bool,
}

/// What a master told the chip.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Told {
    pub code: u8,
    bytes: [u8; Chip::TAKES],
    count: u8,
}

/// A chip with a number and commands of its own. It answers a reset, says and compares its number, lets itself be found
/// in a search and goes to overdrive by itself, as every chip on 1-Wire does.
#[derive(Clone, Debug)]
pub struct Chip {
    picking: Picking,
    known: [Known; Chip::COMMANDS],
    count: u8,
    says: [u8; Chip::SAYS],
    talk: Talk,
    /// What the master tells it right now, for [`Talk::Take`].
    taking: Told,
    /// From the oldest on.
    told: [Told; WAITING],
    waiting: u8,
    has_lost: bool,
}

/// A command, with where its words are among all that the chip says.
#[derive(Clone, Copy, Debug)]
struct Known {
    code: u8,
    takes: u8,
    is_addressed: bool,
    from: u16,
    length: u16,
    room: u16,
}

/// It changes with each bit, and at overdrive speed there are 2 us for that. So it is small, and has at hand what comes next.
#[derive(Clone, Copy, Debug)]
enum Talk {
    Idle,
    /// The bits that came so far, from the top.
    Command {
        value: u8,
        count: u8,
    },
    Take {
        known: u8,
        value: u8,
        count: u8,
    },
    Say {
        known: u8,
        /// Of the byte that is said now.
        at: u16,
        /// What is left of that byte, the next bit at the bottom.
        left: u8,
        bit: u8,
    },
}

/// How many commands wait for whoever drives the chip. A master needs 2 ms for the shortest one.
const WAITING: usize = 4;

impl Told {
    const fn new(code: u8) -> Self {
        Self { code, bytes: [0; Chip::TAKES], count: 0 }
    }

    /// The bytes after the command. They are fewer than it takes when the master stopped before.
    pub fn bytes(&self) -> &[u8] {
        self.bytes.get(..self.count.into()).unwrap_or_default()
    }

    fn push(&mut self, byte: u8) {
        if let Some(place) = self.bytes.get_mut(usize::from(self.count)) {
            *place = byte;
            self.count += 1;
        }
    }
}

impl Chip {
    pub const COMMANDS: usize = 8;
    pub const TAKES: usize = 16;
    /// How many bytes all of its commands together say.
    pub const SAYS: usize = 256;

    /// None for more than it has room for, for a command that is there twice, and for one with a place that does not take
    /// the two bytes of it.
    pub fn new(rom: Rom, knows_overdrive: bool, commands: &[Command<'_>]) -> Option<Self> {
        let nothing = Known { code: 0, takes: 0, is_addressed: false, from: 0, length: 0, room: 0 };
        let mut chip = Self {
            picking: Picking::new(rom, Does { answers_old_read: false, knows_overdrive }),
            known: [nothing; Self::COMMANDS],
            count: 0,
            says: [0; Self::SAYS],
            talk: Talk::Idle,
            taking: Told::new(0),
            told: [Told::new(0); WAITING],
            waiting: 0,
            has_lost: false,
        };
        let mut from = 0;
        for command in commands {
            let Command { code, takes, says, is_addressed } = *command;
            if usize::from(takes) > Self::TAKES || (is_addressed && takes < 2) || chip.find(code).is_some() {
                return None;
            }
            chip.says.get_mut(from..from + says.len())?.copy_from_slice(says);
            let length = says.len() as u16;
            let known = Known { code, takes, is_addressed, from: from as u16, length, room: length };
            *chip.known.get_mut(usize::from(chip.count))? = known;
            chip.count += 1;
            from += says.len();
        }
        Some(chip)
    }

    /// Changes what a command says from now on. False when the chip does not know it, or when this is longer than what it
    /// said at first.
    pub fn say(&mut self, code: u8, says: &[u8]) -> bool {
        let Some(known) = self.find(code).and_then(|at| self.known.get_mut(usize::from(at))) else { return false };
        if says.len() > usize::from(known.room) {
            return false;
        }
        known.length = says.len() as u16;
        let from = usize::from(known.from);
        if let Some(place) = self.says.get_mut(from..from + says.len()) {
            place.copy_from_slice(says);
        }
        true
    }

    /// What a master told it, the oldest first. A command is told with its last byte, or when a reset cuts it short.
    pub fn told(&mut self) -> Option<Told> {
        let told = *self.told.get(..self.waiting.into())?.first()?;
        self.told.rotate_left(1);
        self.waiting -= 1;
        Some(told)
    }

    /// Whether there is something to ask [`told`](Self::told) or [`has_lost`](Self::has_lost) for.
    pub const fn has_news(&self) -> bool {
        self.waiting > 0 || self.has_lost
    }

    /// Whether a command came that nobody can be told of any more, since the last time that this was asked.
    pub const fn has_lost(&mut self) -> bool {
        core::mem::replace(&mut self.has_lost, false)
    }

    fn find(&self, code: u8) -> Option<u8> {
        let known = self.known.iter().take(self.count.into());
        known.zip(0..).find_map(|(known, at)| (known.code == code).then_some(at))
    }

    fn tell(&mut self) {
        match self.told.get_mut(usize::from(self.waiting)) {
            Some(place) => {
                *place = self.taking;
                self.waiting += 1;
            }
            None => self.has_lost = true,
        }
    }

    fn next(&mut self, bit: bool) -> Talk {
        let with = |value: u8| value >> 1 | u8::from(bit) << 7;
        match self.talk {
            Talk::Idle => Talk::Idle,
            Talk::Command { value, count: 7 } => {
                let code = with(value);
                self.taking = Told::new(code);
                self.find(code).map_or(Talk::Idle, |known| self.go_on(known))
            }
            Talk::Command { value, count } => Talk::Command { value: with(value), count: count + 1 },
            Talk::Take { known, value, count: 7 } => {
                self.taking.push(with(value));
                self.go_on(known)
            }
            Talk::Take { known, value, count } => Talk::Take { known, value: with(value), count: count + 1 },
            Talk::Say { known, at, bit: 7, .. } => self.say_byte(known, at.saturating_add(1)),
            Talk::Say { known, at, left, bit } => Talk::Say { known, at, left: left >> 1, bit: bit + 1 },
        }
    }

    /// Takes the next byte of the command, or says what it says when all of them are there.
    fn go_on(&mut self, at: u8) -> Talk {
        let Some(known) = self.known.get(usize::from(at)) else { return Talk::Idle };
        if self.taking.count < known.takes {
            return Talk::Take { known: at, value: 0, count: 0 };
        }
        let place = match self.taking.bytes {
            [low, high, ..] if known.is_addressed => u16::from_le_bytes([low, high]),
            _ => 0,
        };
        self.tell();
        self.say_byte(at, place)
    }

    fn say_byte(&self, known: u8, at: u16) -> Talk {
        let place = self.known.get(usize::from(known)).filter(|known| at < known.length);
        let byte = place.and_then(|known| self.says.get(usize::from(known.from) + usize::from(at)));
        Talk::Say { known, at, left: byte.copied().unwrap_or(0xFF), bit: 0 }
    }
}

impl Key for Chip {
    fn answer(&self) -> Option<u32> {
        self.picking.answer(|| match self.talk {
            Talk::Say { left, .. } => left & 1 == 1,
            Talk::Idle | Talk::Command { .. } | Talk::Take { .. } => true,
        })
    }

    fn rose(&mut self, low: u32) -> Option<Hold> {
        match self.picking.rose(low) {
            Rose::Dead | Rose::Crowded => self.stop(),
            Rose::Reset(hold) => {
                self.stop();
                return Some(hold);
            }
            Rose::Picking => {}
            Rose::Picked { .. } => self.talk = Talk::Command { value: 0, count: 0 },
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

impl Chip {
    fn stop(&mut self) {
        if let Talk::Take { .. } = self.talk {
            self.tell();
        }
        self.talk = Talk::Idle;
    }
}
