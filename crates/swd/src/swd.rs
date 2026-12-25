// SPDX-License-Identifier: GPL-3.0-only

//! SWD, word by word: a request of 8 bits, an answer of 3, and the word with its parity.

use crate::pulses::{Next, Pulses, is_odd};

/// 56 pulses with the line high, where 50 are asked for, and 8 with it low. After it the chip hears nothing but a read
/// of its [`DebugId`](crate::DebugId).
pub const RESET: Pulses = Pulses::Drive { bits: (1 << 56) - 1, count: 64 };

/// Takes a chip that has both from JTAG to SWD, when 50 pulses with the line high came before it. [`RESET`] is next.
pub const FROM_JTAG: Pulses = Pulses::Drive { bits: 0xE79E, count: 16 };

/// Which word is asked for, and in which direction: the four bits that SWD and JTAG have in common, in the order in
/// which CMSIS-DAP has them too.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Request(u8);

impl Request {
    const ACCESS: u8 = 1;
    const READ: u8 = 2;

    /// What the read of an access port before this one gave.
    pub const BUFFER: Self = Self::read_debug(crate::debug::BUFFER);

    /// Registers are at 0, 4, 8 and 12.
    pub const fn read_debug(register: u8) -> Self {
        Self(register & 0x0C | Self::READ)
    }

    pub const fn write_debug(register: u8) -> Self {
        Self(register & 0x0C)
    }

    /// Of the access port and the bank that the debug port was told to select.
    pub const fn read_access(register: u8) -> Self {
        Self(register & 0x0C | Self::READ | Self::ACCESS)
    }

    pub const fn write_access(register: u8) -> Self {
        Self(register & 0x0C | Self::ACCESS)
    }

    /// The lower four bits: access port, read, and bits 2 and 3 of the register.
    pub const fn from_bits(bits: u8) -> Self {
        Self(bits & 0x0F)
    }

    pub const fn bits(self) -> u8 {
        self.0
    }

    pub const fn is_read(self) -> bool {
        self.0 & Self::READ != 0
    }

    pub const fn is_access(self) -> bool {
        self.0 & Self::ACCESS != 0
    }

    /// As it goes on the wire, with the bits around it that begin and end it.
    pub const fn header(self) -> u8 {
        0x81 | self.0 << 1 | (is_odd(self.0 as u32) as u8) << 5
    }
}

/// How both sides agreed to talk. A chip begins as [`Habits::default`] has it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Habits {
    /// How many pulses there are, 1 to 4, when the line goes from one side to the other.
    pub turnaround: u8,
    /// The word follows also when the chip did not take the request.
    pub always_data: bool,
    /// Pulses with the line low after each word, in which the chip does what it was asked for.
    pub idle: u8,
}

impl Default for Habits {
    fn default() -> Self {
        Self { turnaround: 1, always_data: false, idle: 0 }
    }
}

/// What the chip said.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Answer {
    /// It took it. This is the word of a read, and 0 after a write.
    Ok(u32),
    /// It is still busy with the one before.
    Wait,
    /// Something went wrong before, and it takes nothing until that was cleared.
    Fault,
    /// The word came with the wrong parity.
    Garbled(u32),
    /// None of the answers that there are. A line that nobody holds gives 7.
    None(u8),
}

impl Answer {
    /// As CMSIS-DAP has it.
    pub const fn code(self) -> u8 {
        match self {
            Self::Ok(_) => 1,
            Self::Wait => 2,
            Self::Fault => 4,
            Self::Garbled(_) => 8,
            Self::None(code) => code,
        }
    }
}

/// One word, from the request to the last idle pulse.
#[derive(Clone, Debug)]
pub struct Transfer {
    request: Request,
    value: u32,
    habits: Habits,
    stage: Stage,
}

#[derive(Clone, Copy, Debug)]
enum Stage {
    Request,
    Answer,
    Answered,
    Write,
    /// The word follows all the same.
    Unwanted(Answer),
    Read,
    Idle {
        left: u8,
        answer: Answer,
    },
    Done(Answer),
}

impl Transfer {
    /// `value` is what to write. A read does not look at it.
    pub const fn new(request: Request, value: u32, habits: Habits) -> Self {
        Self { request, value, habits, stage: Stage::Request }
    }

    pub fn next(&mut self, heard: u64) -> Next<Answer> {
        let turn = self.habits.turnaround;
        let (pulses, stage) = match self.stage {
            Stage::Request => (Pulses::Drive { bits: self.request.header().into(), count: 8 }, Stage::Answer),
            Stage::Answer => (Pulses::Listen { count: turn + 3 }, Stage::Answered),
            Stage::Answered => match (heard >> turn & 7) as u8 {
                1 if self.request.is_read() => (Pulses::Listen { count: 33 + turn }, Stage::Read),
                1 => (Pulses::Listen { count: turn }, Stage::Write),
                2 => self.refused(Answer::Wait),
                4 => self.refused(Answer::Fault),
                // Whatever it was, it is over after a whole word.
                code => (Pulses::Listen { count: turn + 33 }, Stage::Done(Answer::None(code))),
            },
            Stage::Write => {
                let bits = u64::from(self.value) | u64::from(is_odd(self.value)) << 32;
                (Pulses::Drive { bits, count: 33 }, Stage::Idle { left: self.habits.idle, answer: Answer::Ok(0) })
            }
            Stage::Unwanted(answer) => (Pulses::Drive { bits: 0, count: 33 }, Stage::Done(answer)),
            Stage::Read => {
                let value = heard as u32;
                let is_right = (heard >> 32 & 1 == 1) == is_odd(value);
                let answer = if is_right { Answer::Ok(value) } else { Answer::Garbled(value) };
                self.stage = Stage::Idle { left: self.habits.idle, answer };
                return self.next(0);
            }
            Stage::Idle { left: 0, answer } | Stage::Done(answer) => return Next::Done(answer),
            Stage::Idle { left, answer } => {
                let count = left.min(64);
                (Pulses::Drive { bits: 0, count }, Stage::Idle { left: left - count, answer })
            }
        };
        self.stage = stage;
        Next::Pulses(pulses)
    }

    fn refused(&self, answer: Answer) -> (Pulses, Stage) {
        let turn = self.habits.turnaround;
        match (self.habits.always_data, self.request.is_read()) {
            (false, _) => (Pulses::Listen { count: turn }, Stage::Done(answer)),
            (true, true) => (Pulses::Listen { count: 33 + turn }, Stage::Done(answer)),
            (true, false) => (Pulses::Listen { count: turn }, Stage::Unwanted(answer)),
        }
    }
}
