// SPDX-License-Identifier: GPL-3.0-only

//! JTAG, as far as ARM's debug port goes: which one of a chain is meant, its instructions, and the same words as over
//! SWD.

use crate::pulses::{Next, Pulses};
use crate::swd::{Answer, Request};

/// How long the instruction of ARM's debug port is, in bits. The parts of a chain that have another length are others.
pub const INSTRUCTION: u8 = 4;

/// What a debug port can be told to do with the next word.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Instruction {
    Abort = 0x8,
    Debug = 0xA,
    Access = 0xB,
    Id = 0xE,
}

/// The parts that the data goes through, from the one next to TDO.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Chain {
    lengths: [u8; Self::LONGEST],
    count: u8,
}

impl Chain {
    pub const LONGEST: usize = 8;
    pub const EMPTY: Self = Self { lengths: [0; Self::LONGEST], count: 0 };

    /// How many bits the instruction of each part has. There is none for more than [`Chain::LONGEST`] parts.
    pub fn new(lengths: &[u8]) -> Option<Self> {
        let mut chain = Self::EMPTY;
        chain.lengths.get_mut(..lengths.len())?.copy_from_slice(lengths);
        chain.count = lengths.len() as u8;
        Some(chain)
    }

    /// The debug port at this place, when what is there can be one.
    pub fn port(&self, place: u8) -> Option<Tap> {
        let place_in = usize::from(place);
        let lengths = &self.lengths[..self.count.into()];
        (*lengths.get(place_in)? == INSTRUCTION).then(|| Tap {
            place,
            behind: self.count - place - 1,
            bits_before: lengths[..place_in].iter().map(|&length| u16::from(length)).sum(),
            bits_after: lengths[place_in + 1..].iter().map(|&length| u16::from(length)).sum(),
            told: None,
        })
    }
}

/// One debug port in a chain, and the instruction that it has.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Tap {
    /// How many parts are between it and TDO. Each keeps one bit of data.
    place: u8,
    /// How many are between it and TDI.
    behind: u8,
    bits_before: u16,
    bits_after: u16,
    told: Option<Instruction>,
}

/// One word, from rest to rest.
#[derive(Clone, Debug)]
pub struct Transfer {
    word: Word,
    idle: u8,
    /// The level of TDI, for the pulses in which it does not count.
    tdi: bool,
    stage: Stage,
}

#[derive(Clone, Copy, Debug)]
enum Word {
    /// The identity, which every part has and which has no answer before it.
    Id,
    Register {
        request: Request,
        instruction: Instruction,
        value: u32,
    },
}

#[derive(Clone, Copy, Debug)]
enum Stage {
    Begin,
    IntoInstruction,
    /// Ones for the parts before it: whatever has only ones does nothing.
    Before {
        left: u16,
    },
    Instruction,
    LastOfInstruction,
    /// And ones for those behind it, of which the last pulse is not counted here.
    After {
        left: u16,
    },
    TakeInstruction,
    InstructionTaken,
    ToData,
    IntoData,
    Id,
    Answer,
    Answered,
    /// The word is through, and has to go past the parts behind it.
    Past,
    /// The last pulse past them.
    LastPast(Answer),
    LastBit,
    LastHeard {
        read: u32,
    },
    Take(Answer),
    Idle {
        left: u16,
        answer: Answer,
    },
}

fn level(tms: bool, tdi: bool, count: u8) -> Pulses {
    Pulses::Shift { tms, tdi: if tdi { !0 } else { 0 }, count }
}

impl Transfer {
    /// What a read gives is what the read before it asked for. [`Request::BUFFER`] asks for nothing and gives the last.
    pub const fn new(request: Request, value: u32, idle: u8) -> Self {
        let instruction = if request.is_access() { Instruction::Access } else { Instruction::Debug };
        Self::with(Word::Register { request, instruction, value }, idle)
    }

    /// Stops what the access port does.
    pub const fn abort(value: u32, idle: u8) -> Self {
        Self::with(Word::Register { request: Request::from_bits(0), instruction: Instruction::Abort, value }, idle)
    }

    pub const fn id() -> Self {
        Self::with(Word::Id, 0)
    }

    const fn with(word: Word, idle: u8) -> Self {
        Self { word, idle, tdi: true, stage: Stage::Begin }
    }

    pub fn next(&mut self, tap: &mut Tap, heard: u64) -> Next<Answer> {
        loop {
            if let Some(next) = self.step(tap, heard) {
                return next;
            }
        }
    }

    /// Nothing means that this stage had nothing to do.
    fn step(&mut self, tap: &mut Tap, heard: u64) -> Option<Next<Answer>> {
        let instruction = match self.word {
            Word::Id => Instruction::Id,
            Word::Register { instruction, .. } => instruction,
        };
        let (pulses, stage) = match self.stage {
            Stage::Begin if tap.told == Some(instruction) => return self.skip(Stage::ToData),
            Stage::Begin => (level(true, true, 2), Stage::IntoInstruction),
            Stage::IntoInstruction => (level(false, true, 2), Stage::Before { left: tap.bits_before }),
            Stage::Before { left: 0 } => return self.skip(Stage::Instruction),
            Stage::Before { left } => {
                let count = left.min(64);
                (level(false, true, count as u8), Stage::Before { left: left - count })
            }
            Stage::Instruction if tap.bits_after > 0 => {
                let pulses = Pulses::Shift { tms: false, tdi: instruction as u64, count: INSTRUCTION };
                (pulses, Stage::After { left: tap.bits_after - 1 })
            }
            // The pulse with which it leaves takes the last bit of the chain along.
            Stage::Instruction => {
                let pulses = Pulses::Shift { tms: false, tdi: instruction as u64 & 7, count: INSTRUCTION - 1 };
                (pulses, Stage::LastOfInstruction)
            }
            Stage::LastOfInstruction => {
                self.tdi = instruction as u8 >> 3 == 1;
                (level(true, self.tdi, 1), Stage::TakeInstruction)
            }
            Stage::After { left: 0 } => (level(true, true, 1), Stage::TakeInstruction),
            Stage::After { left } => {
                let count = left.min(64);
                (level(false, true, count as u8), Stage::After { left: left - count })
            }
            Stage::TakeInstruction => {
                tap.told = Some(instruction);
                (level(true, self.tdi, 1), Stage::InstructionTaken)
            }
            Stage::InstructionTaken => {
                self.tdi = true;
                (level(false, true, 1), Stage::ToData)
            }
            Stage::ToData => (level(true, self.tdi, 1), Stage::IntoData),
            Stage::IntoData => {
                let stage = if matches!(self.word, Word::Id) { Stage::Id } else { Stage::Answer };
                (level(false, self.tdi, 2 + tap.place), stage)
            }
            Stage::Id => (level(false, self.tdi, 31), Stage::LastBit),
            Stage::Answer => {
                let bits = match self.word {
                    Word::Id => 0,
                    Word::Register { request, .. } => request.bits() >> 1,
                };
                self.tdi = bits & 4 != 0;
                (Pulses::Shift { tms: false, tdi: bits.into(), count: 3 }, Stage::Answered)
            }
            Stage::Answered if heard & 7 == 2 => {
                let (count, stage) = if tap.behind > 0 { (32, Stage::Past) } else { (31, Stage::LastBit) };
                match self.word {
                    Word::Register { request, value, .. } if !request.is_read() => {
                        self.tdi = value >> 31 == 1;
                        (Pulses::Shift { tms: false, tdi: value.into(), count }, stage)
                    }
                    _ => (level(false, self.tdi, count), stage),
                }
            }
            Stage::Answered => {
                let answer = if heard & 7 == 1 { Answer::Wait } else { Answer::None(0) };
                (level(true, self.tdi, 1), Stage::Take(answer))
            }
            Stage::Past if tap.behind == 1 => (level(true, self.tdi, 1), Stage::Take(self.took(heard as u32))),
            Stage::Past => (level(false, self.tdi, tap.behind - 1), Stage::LastPast(self.took(heard as u32))),
            Stage::LastPast(answer) => (level(true, self.tdi, 1), Stage::Take(answer)),
            Stage::LastBit => (level(true, self.tdi, 1), Stage::LastHeard { read: heard as u32 }),
            Stage::LastHeard { read } => return self.skip(Stage::Take(self.took(read | (heard as u32) << 31))),
            Stage::Take(answer) => (level(true, self.tdi, 1), Stage::Idle { left: 1 + u16::from(self.idle), answer }),
            Stage::Idle { left: 0, answer } => return Some(Next::Done(answer)),
            Stage::Idle { left, answer } => {
                let count = left.min(64);
                (level(false, true, count as u8), Stage::Idle { left: left - count, answer })
            }
        };
        self.stage = stage;
        Some(Next::Pulses(pulses))
    }

    fn skip(&mut self, stage: Stage) -> Option<Next<Answer>> {
        self.stage = stage;
        None
    }

    fn took(&self, word: u32) -> Answer {
        match self.word {
            Word::Register { request, .. } if !request.is_read() => Answer::Ok(0),
            _ => Answer::Ok(word),
        }
    }
}
