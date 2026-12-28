// SPDX-License-Identifier: GPL-3.0-only

use crate::{Act, Answer, Job, Op, Rom, Speed, Step};

/// Finds the keys on a wire, one each time that it is done.
///
/// All keys say each bit of their number at once, and then the opposite of it. Where both are zero, there are keys with
/// either, and one half of them is told to be quiet. The next time, the other half has its turn.
///
/// The outcome is None after the last key, and the time after that starts from the first one again.
#[derive(Clone, Copy, Debug)]
pub struct Search {
    command: u8,
    family: Option<u8>,
    rom: [u8; 8],
    /// The last place where there were two ways and that of the zeros was taken, counted from 1. Zero for none.
    fork: u8,
    is_over: bool,
    /// The same as `fork`, in this turn.
    new_fork: u8,
    at: u8,
    stage: Stage,
}

#[derive(Clone, Copy, Debug)]
enum Stage {
    Resetting,
    /// The command or a choice was written.
    Told,
    Bit,
    Opposite(bool),
}

const ALL: u8 = 0xF0;
const ALARMED: u8 = 0xEC;
const BITS: u8 = 64;

impl Search {
    pub const fn new() -> Self {
        Self::with(ALL, None)
    }

    /// Only those that want attention, such as a thermometer beyond its limits.
    pub const fn alarmed() -> Self {
        Self::with(ALARMED, None)
    }

    /// Only those of one family.
    pub const fn family(family: u8) -> Self {
        Self::with(ALL, Some(family))
    }

    /// Goes on from this key. The first one that it finds is the same again, if it is still there, and then come those
    /// after it. For whoever remembers the last key and not the search.
    #[must_use]
    pub const fn after(mut self, rom: Rom) -> Self {
        self.rom = rom.0;
        // Beyond the last place, so that each way is taken as it was.
        self.fork = BITS + 1;
        self
    }

    const fn with(command: u8, family: Option<u8>) -> Self {
        let stage = Stage::Resetting;
        Self { command, family, rom: [0; 8], fork: 0, is_over: false, new_fork: 0, at: 0, stage }.rewound()
    }

    const fn rewound(mut self) -> Self {
        self.rom = [0; 8];
        self.fork = 0;
        self.is_over = false;
        if let Some(family) = self.family {
            // As if the way of this family had been taken before, up to its end.
            self.rom[0] = family;
            self.fork = BITS;
        }
        self
    }

    /// Whether there are more keys than those that were found.
    pub const fn has_more(&self) -> bool {
        !self.is_over
    }

    fn done(&mut self, rom: Option<Rom>) -> Step<Option<Rom>> {
        if rom.is_none() {
            *self = self.rewound();
        }
        Step::Done(rom)
    }

    const fn op(act: Act) -> Step<Option<Rom>> {
        Step::Do(Op { act, speed: Speed::Regular, pause: 0 })
    }

    /// Which way to go where there are keys with a one and keys with a zero.
    fn choose(&mut self) -> bool {
        let place = self.at + 1;
        let was_one = self.rom[usize::from(self.at / 8)] >> (self.at % 8) & 1 == 1;
        let bit = if place < self.fork { was_one } else { place == self.fork };
        if !bit {
            self.new_fork = place;
        }
        bit
    }
}

impl Default for Search {
    fn default() -> Self {
        Self::new()
    }
}

impl Job for Search {
    type Outcome = Option<Rom>;

    fn begin(&mut self) -> Step<Self::Outcome> {
        if self.is_over {
            return self.done(None);
        }
        (self.at, self.new_fork, self.stage) = (0, 0, Stage::Resetting);
        Self::op(Act::Reset)
    }

    fn go_on(&mut self, answer: Answer) -> Step<Self::Outcome> {
        match (self.stage, answer) {
            (Stage::Resetting, Answer::Present(true)) => {
                self.stage = Stage::Told;
                Self::op(Act::Write(self.command))
            }
            (Stage::Told, _) if self.at == BITS => {
                self.fork = self.new_fork;
                self.is_over = self.fork == 0;
                let is_wanted = self.family.is_none_or(|family| family == self.rom[0]);
                self.done(is_wanted.then_some(Rom(self.rom)))
            }
            (Stage::Told, _) => {
                self.stage = Stage::Bit;
                Self::op(Act::ReadBit)
            }
            (Stage::Bit, Answer::Bit(bit)) => {
                self.stage = Stage::Opposite(bit);
                Self::op(Act::ReadBit)
            }
            // After two ones nobody said anything.
            (Stage::Opposite(bit), Answer::Bit(opposite)) if !(bit && opposite) => {
                let bit = if bit == opposite { self.choose() } else { bit };
                let mask = 1 << (self.at % 8);
                let byte = &mut self.rom[usize::from(self.at / 8)];
                *byte = if bit { *byte | mask } else { *byte & !mask };
                self.at += 1;
                self.stage = Stage::Told;
                Self::op(Act::WriteBit(bit))
            }
            _ => self.done(None),
        }
    }
}
