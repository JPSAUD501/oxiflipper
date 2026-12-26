// SPDX-License-Identifier: GPL-3.0-only

//! The M6E Nano and the M7E Hecto, through the Raspberry Pi Zero that runs their library. It speaks in lines of text.
//!
//! All of this is only from the side of the Flipper: the program for the Raspberry Pi is not part of Momentum. Its lines are
//! the ones that Momentum's app sends and waits for.

use core::fmt;

use crate::tag::{Bank, Words};

/// In baud. A person can choose another when the Raspberry Pi has it too.
pub const SPEED: u32 = 9600;

/// What the Raspberry Pi can be told. Its text is what goes over the line, at once and as it is: what follows the first
/// line has no end of its own.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Order<'a> {
    /// Wakes the module.
    Connect,
    Disconnect,
    /// In hundredths of a dBm, up to [`STRONGEST`](crate::m100::STRONGEST).
    Power(u16),
    /// What the module gives to the tags from now on.
    Password(u32),
    /// Whether the module has an antenna of its own at the plug, or uses the small one on it.
    Antenna {
        is_outside: bool,
    },
    /// The region changes, but the line does not say to which one. Upstream has no more.
    Region,
    /// Looks for tags once, and then says what each one has.
    Read,
    Write {
        /// The code of the tag that changes.
        epc: &'a Words<31>,
        bank: Bank,
        words: &'a Words<64>,
    },
    KillPassword(u32),
    /// Kills a tag with the last [`Order::KillPassword`].
    Kill,
}

impl fmt::Display for Order<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Connect => f.write_str("C\n"),
            Self::Disconnect => f.write_str("D\n"),
            Self::Power(power) => write!(f, "POWER\n{power}"),
            Self::Password(password) => write!(f, "SETPWD\n{password:08X}"),
            Self::Antenna { is_outside: true } => f.write_str("External\n"),
            Self::Antenna { is_outside: false } => f.write_str("Internal\n"),
            Self::Region => f.write_str("Region\n"),
            Self::Read => f.write_str("READ\n"),
            Self::Write { epc, bank, words } => {
                let order = match bank {
                    Bank::Epc => "WRITE",
                    Bank::Reserved => "WRITERES",
                    Bank::User => "WRITEUSR",
                    Bank::Tid => "WRITETID",
                };
                write!(f, "{order}\n{epc}{words}")
            }
            Self::KillPassword(password) => write!(f, "SETKILLPWD\n{password:08X}"),
            Self::Kill => f.write_str("KILLTAG\n"),
        }
    }
}

/// How many letters a line can have. The longest is a bank of 64 words, in hexadecimal digits.
const LINE: usize = 256;

/// Follows what the Raspberry Pi says. After [`Order::Read`] it goes through the banks of all tags, one after the other: the
/// numbers of the chips, the codes, the passwords and the memories. Each bank is asked for by itself.
#[derive(Clone, Debug)]
pub struct Bridge {
    line: [u8; LINE],
    length: usize,
    state: State,
}

/// What a line brought.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Said<'a> {
    /// So many tags have this bank, and what they have follows.
    Count(Bank, usize),
    /// What the tag with this number has there, from 0. It is in hexadecimal digits.
    Value(Bank, usize, &'a str),
    /// Send this, and it goes on.
    Answer(&'static str),
    /// All banks of all tags were here.
    Finished,
    /// Whether the write went well.
    Written(Bank, bool),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum State {
    Idle,
    Count(Bank),
    Values(Bank, usize),
    /// The Raspberry Pi heard that it was enough. Any line from it says that it is ready.
    Ended(Bank),
}

impl Default for Bridge {
    fn default() -> Self {
        Self::new()
    }
}

impl Bridge {
    pub const fn new() -> Self {
        Self { line: [0; LINE], length: 0, state: State::Idle }
    }

    /// Takes the next byte of the line. A line that is too long loses its end.
    pub fn feed(&mut self, byte: u8) -> Option<Said<'_>> {
        if byte != b'\n' {
            if let Some(place) = self.line.get_mut(self.length) {
                *place = byte;
                self.length += 1;
            }
            return None;
        }
        let length = core::mem::take(&mut self.length);
        let line = str::from_utf8(&self.line[..length]).unwrap_or_default().trim_end_matches('\r');
        let (state, said) = match self.state {
            State::Idle => match heading(line) {
                Some(bank) => (State::Count(bank), None),
                None => (State::Idle, written(line)),
            },
            State::Count(bank) => {
                let count = line.trim().parse().unwrap_or(0);
                (State::Values(bank, 0), Some(Said::Count(bank, count)))
            }
            State::Values(bank, _) if line == "end" => (State::Ended(bank), Some(Said::Answer("done\n"))),
            State::Values(bank, at) => (State::Values(bank, at + 1), Some(Said::Value(bank, at, line))),
            State::Ended(bank) => {
                let next = match bank {
                    Bank::Tid => Said::Answer("EPCS\n"),
                    Bank::Epc => Said::Answer("RES\n"),
                    Bank::Reserved => Said::Answer("MEM\n"),
                    Bank::User => Said::Finished,
                };
                (State::Idle, Some(next))
            }
        };
        self.state = state;
        said
    }
}

fn heading(line: &str) -> Option<Bank> {
    Some(match line {
        "TID" => Bank::Tid,
        "TR" => Bank::Epc,
        "RES" => Bank::Reserved,
        "MEM" => Bank::User,
        _ => return None,
    })
}

fn written(line: &str) -> Option<Said<'static>> {
    let (bank, end) = line.split_at_checked(2)?;
    let bank = match bank {
        "EV" => Bank::Epc,
        "RV" => Bank::Reserved,
        "TV" => Bank::Tid,
        "UV" => Bank::User,
        _ => return None,
    };
    match end {
        "OK" => Some(Said::Written(bank, true)),
        "BAD" => Some(Said::Written(bank, false)),
        _ => None,
    }
}
