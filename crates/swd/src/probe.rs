// SPDX-License-Identifier: GPL-3.0-only

//! The registers of a chip that is asked over SWD, and the words of its memory.

use crate::pulses::{Next, Pulses};
use crate::registers::{Control, access, debug};
use crate::swd::{Answer, FROM_JTAG, Habits, RESET, Request, Transfer};

/// How often a word is sent again to a chip that says that it is busy, and how often it is asked whether it has power.
const TRIES: u8 = 100;

/// What there is to remember about a chip from one [`Work`] to the next.
#[derive(Clone, Debug)]
pub struct Probe {
    pub habits: Habits,
    /// What [`debug::SELECT`] has, when that is known.
    selected: Option<u32>,
}

impl Default for Probe {
    /// With the eight idle pulses that a port needs at most to do the last thing it was asked for.
    fn default() -> Self {
        Self { habits: Habits { idle: 8, ..Habits::default() }, selected: None }
    }
}

/// Something to do with a chip. What it gives is the word of a read, and means nothing after
/// anything else.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Job {
    /// Takes the chip from JTAG to SWD, and from whatever it was doing, and gives its [`DebugId`](crate::DebugId).
    Connect,
    /// Begins anew and clears what went wrong. Every other job does it by itself when it fails.
    Recover,
    /// Asks for power, without which no access port answers, and gives the last [`Control`].
    PowerUp,
    /// The register, from 0 to 12, and the bank for the one at 4. Without one it is the bank that was selected last.
    ReadDebug {
        register: u8,
        bank: Option<u8>,
    },
    WriteDebug {
        register: u8,
        bank: Option<u8>,
        value: u32,
    },
    /// Registers go from 0 to 0xFC.
    ReadPort {
        port: u8,
        register: u8,
    },
    WritePort {
        port: u8,
        register: u8,
        value: u32,
    },
    /// The address is a multiple of 4.
    ReadWord {
        port: u8,
        address: u32,
    },
    /// It is over when the memory has it, so a word that nothing takes is an error.
    WriteWord {
        port: u8,
        address: u32,
        value: u32,
    },
    /// Several in a row, faster than one by one. Each comes as [`Event::Word`].
    ReadWords {
        port: u8,
        address: u32,
        count: u16,
    },
}

/// Why it was not done.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Trouble {
    /// Nothing answers.
    Silent,
    /// It was busy all the time.
    Busy,
    /// It says that this, or what was asked for just before, went wrong: an address with nothing behind it, or a part
    /// that is locked.
    Refused,
    /// What came does not fit its parity.
    Garbled,
    /// The part of the chip that answers a debugger has no power.
    NoPower,
}

/// What a [`Work`] wants or gives.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Event {
    Pulses(Pulses),
    /// The next one of [`Job::ReadWords`]. There is nothing to answer.
    Word(u32),
    Done(Result<u32, Trouble>),
}

/// A [`Job`] while it goes on.
#[derive(Clone, Debug)]
pub struct Work {
    job: Job,
    /// How far it is.
    step: u8,
    /// Of the words of [`Job::ReadWords`], how many came.
    came: u16,
    /// How many times the same thing was tried.
    tries: u8,
    doing: Option<(Move, Transfer)>,
    /// The word that was read last.
    word: u32,
    /// Why it stops, while the chip is brought back in order.
    trouble: Option<Trouble>,
}

/// One thing on the wire.
#[derive(Clone, Copy, Debug)]
enum Move {
    Send(Pulses),
    Word(Request, u32),
    /// Only when the chip has another one selected.
    Select(u32),
    Nothing,
}

/// The steps of [`Job::ReadWords`]: once the first three, and then one of the others again and again.
mod row {
    pub const ADDRESS: u8 = 2;
    pub const FIRST: u8 = 3;
    pub const WORD: u8 = 4;
}

const fn select(port: u8, register: u8, bank: u8) -> Move {
    Move::Select((port as u32) << 24 | (register & 0xF0) as u32 | (bank & 0x0F) as u32)
}

const READ_BUFFER: Move = Move::Word(Request::BUFFER, 0);

impl Work {
    pub const fn new(job: Job) -> Self {
        Self { job, step: 0, came: 0, tries: 0, doing: None, word: 0, trouble: None }
    }

    pub fn next(&mut self, probe: &mut Probe, heard: u64) -> Event {
        let mut heard = heard;
        loop {
            if let Some((step, transfer)) = &mut self.doing {
                match transfer.next(heard) {
                    Next::Pulses(pulses) => return Event::Pulses(pulses),
                    Next::Done(answer) => {
                        let step = *step;
                        self.doing = None;
                        if let Some(word) = self.answered(probe, step, answer) {
                            return Event::Word(word);
                        }
                    }
                }
            }
            heard = 0;
            let Some(next) = self.plan() else {
                return Event::Done(self.trouble.map_or(Ok(self.word), Err));
            };
            let (request, value) = match next {
                Move::Send(pulses) => {
                    probe.selected = None;
                    self.step += 1;
                    return Event::Pulses(pulses);
                }
                Move::Select(value) if probe.selected != Some(value) => (Request::write_debug(debug::SELECT), value),
                Move::Select(_) | Move::Nothing => {
                    self.step += 1;
                    continue;
                }
                Move::Word(request, value) => (request, value),
            };
            self.doing = Some((next, Transfer::new(request, value, probe.habits)));
        }
    }

    /// Gives a word that the app is waiting for.
    fn answered(&mut self, probe: &mut Probe, step: Move, answer: Answer) -> Option<u32> {
        let trouble = match answer {
            Answer::Ok(word) => {
                self.tries = 0;
                match step {
                    Move::Select(value) => probe.selected = Some(value),
                    Move::Word(request, _) if request.is_read() => self.word = word,
                    // Whoever writes it by hand may have chosen anything.
                    Move::Word(request, _) if request == Request::write_debug(debug::SELECT) => probe.selected = None,
                    Move::Word(..) | Move::Send(_) | Move::Nothing => {}
                }
                return self.go_on();
            }
            // It is brought back in order as far as it goes.
            _ if self.trouble.is_some() => {
                self.step += 1;
                return None;
            }
            Answer::Wait if self.tries < TRIES => {
                self.tries += 1;
                return None;
            }
            Answer::Wait => Trouble::Busy,
            Answer::Fault => Trouble::Refused,
            Answer::Garbled(_) => Trouble::Garbled,
            Answer::None(_) => Trouble::Silent,
        };
        self.fail(trouble);
        None
    }

    fn fail(&mut self, trouble: Trouble) {
        self.trouble = Some(trouble);
        self.step = 0;
    }

    /// After a step that went well.
    fn go_on(&mut self) -> Option<u32> {
        match self.job {
            _ if self.trouble.is_some() => self.step += 1,
            Job::ReadWords { address, count, .. } if self.step == row::WORD => {
                self.came += 1;
                let is_new_row = address.wrapping_add(u32::from(self.came) * 4) % access::ROW == 0;
                if self.came == count {
                    self.step += 1;
                } else if is_new_row {
                    self.step = row::ADDRESS;
                }
                return Some(self.word);
            }
            // Asked again until it has it.
            Job::PowerUp if self.step == 3 && !Control(self.word).has_debug_power() => {
                self.came += 1;
                if self.came == TRIES.into() {
                    self.fail(Trouble::NoPower);
                }
            }
            _ => self.step += 1,
        }
        None
    }

    /// The next thing on the wire, or nothing at the end.
    fn plan(&self) -> Option<Move> {
        if self.trouble.is_some() {
            return Self::recover(self.step, matches!(self.trouble, Some(Trouble::Busy)));
        }
        let read = |request| Some(Move::Word(request, 0));
        let write = |request, value| Some(Move::Word(request, value));
        match (self.job, self.step) {
            (Job::Connect, 0) => Some(Move::Send(Pulses::Drive { bits: (1 << 56) - 1, count: 56 })),
            (Job::Connect, 1) => Some(Move::Send(FROM_JTAG)),
            (Job::Connect, 2) => Some(Move::Send(RESET)),
            (Job::Connect, 3) => read(Request::read_debug(debug::ID)),

            (Job::Recover, step) => Self::recover(step, false),

            (Job::PowerUp, 0) => Some(select(0, 0, 0)),
            (Job::PowerUp, 1 | 3) => read(Request::read_debug(debug::CONTROL)),
            (Job::PowerUp, 2) => write(Request::write_debug(debug::CONTROL), self.word | Control::POWER),

            (Job::ReadDebug { bank, .. } | Job::WriteDebug { bank, .. }, 0) => {
                Some(bank.map_or(Move::Nothing, |bank| select(0, 0, bank)))
            }
            (Job::ReadDebug { register, .. }, 1) => read(Request::read_debug(register)),
            (Job::WriteDebug { register, value, .. }, 1) => write(Request::write_debug(register), value),

            (Job::ReadPort { port, register } | Job::WritePort { port, register, .. }, 0) => {
                Some(select(port, register, 0))
            }
            (Job::ReadPort { register, .. }, 1) => read(Request::read_access(register)),
            (Job::WritePort { register, value, .. }, 1) => write(Request::write_access(register), value),
            (Job::ReadPort { .. } | Job::WritePort { .. }, 2) => Some(READ_BUFFER),

            (Job::ReadWord { port, .. } | Job::WriteWord { port, .. } | Job::ReadWords { port, .. }, 0) => {
                Some(select(port, access::CONTROL, 0))
            }
            (Job::ReadWord { .. } | Job::WriteWord { .. }, 1) => {
                write(Request::write_access(access::CONTROL), access::WORDS)
            }
            (Job::ReadWord { address, .. } | Job::WriteWord { address, .. }, 2) => {
                write(Request::write_access(access::ADDRESS), address)
            }
            (Job::ReadWord { .. }, 3) => read(Request::read_access(access::DATA)),
            (Job::WriteWord { value, .. }, 3) => write(Request::write_access(access::DATA), value),
            (Job::ReadWord { .. } | Job::WriteWord { .. }, 4) => Some(READ_BUFFER),

            (Job::ReadWords { count: 0, .. }, _) => None,
            (Job::ReadWords { .. }, 1) => write(Request::write_access(access::CONTROL), access::WORDS_IN_A_ROW),
            (Job::ReadWords { address, .. }, row::ADDRESS) => {
                write(Request::write_access(access::ADDRESS), address.wrapping_add(u32::from(self.came) * 4))
            }
            // Each read gives the word of the one before it, so the first gives nothing, and the last one of a row
            // must not ask for one more.
            (Job::ReadWords { .. }, row::FIRST) => read(Request::read_access(access::DATA)),
            (Job::ReadWords { address, count, .. }, row::WORD) => {
                let after = u32::from(self.came) + 1;
                let is_last = after == count.into() || address.wrapping_add(after * 4) % access::ROW == 0;
                if is_last { Some(READ_BUFFER) } else { read(Request::read_access(access::DATA)) }
            }
            _ => None,
        }
    }

    fn recover(step: u8, stops: bool) -> Option<Move> {
        let clear = debug::CLEAR | if stops { debug::STOP } else { 0 };
        match step {
            0 => Some(Move::Send(RESET)),
            1 => Some(Move::Word(Request::read_debug(debug::ID), 0)),
            2 => Some(Move::Word(Request::write_debug(debug::ABORT), clear)),
            _ => None,
        }
    }
}
