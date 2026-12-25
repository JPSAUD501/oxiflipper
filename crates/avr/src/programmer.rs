// SPDX-License-Identifier: GPL-3.0-only

use core::convert::Infallible;
use core::mem::replace;

use crate::enter::Enter;
use crate::instruction::{Instruction, answer};
use crate::memory::{LONGEST_WRITE, Read, Write};
use crate::{Level, Memory, Step};

/// The language of the STK500, version 1, from the application note AVR061 of Atmel.
mod stk {
    pub const OK: u8 = 0x10;
    pub const FAILED: u8 = 0x11;
    pub const UNKNOWN: u8 = 0x12;
    pub const NO_DEVICE: u8 = 0x13;
    pub const IN_SYNC: u8 = 0x14;
    pub const NO_SYNC: u8 = 0x15;
    /// Ends every command.
    pub const END: u8 = 0x20;

    pub const GET_SYNC: u8 = 0x30;
    pub const GET_SIGN_ON: u8 = 0x31;
    pub const SET_PARAMETER: u8 = 0x40;
    pub const GET_PARAMETER: u8 = 0x41;
    pub const SET_DEVICE: u8 = 0x42;
    pub const SET_DEVICE_MORE: u8 = 0x45;
    pub const ENTER: u8 = 0x50;
    pub const LEAVE: u8 = 0x51;
    pub const LOAD_ADDRESS: u8 = 0x55;
    pub const UNIVERSAL: u8 = 0x56;
    pub const WRITE_FLASH: u8 = 0x60;
    pub const WRITE_EEPROM: u8 = 0x61;
    pub const WRITE_PAGE: u8 = 0x64;
    pub const READ_PAGE: u8 = 0x74;
    pub const READ_SIGNATURE: u8 = 0x75;

    pub const FLASH: u8 = b'F';
    pub const EEPROM: u8 = b'E';

    /// Who we are, as the sketch ArduinoISP says it.
    pub const SIGN_ON: &[u8] = b"AVR ISP";
    pub const HARDWARE: (u8, u8) = (0x80, 2);
    pub const MAJOR: (u8, u8) = (0x81, 1);
    pub const MINOR: (u8, u8) = (0x82, 18);
    /// The programmer is on a serial line.
    pub const CONNECTION: (u8, u8) = (0x93, b'S');
}

/// The command, a length, a kind of memory, the bytes, and the end.
const LONGEST_COMMAND: usize = 4 + LONGEST_WRITE + 1;

const SIGNATURE: [u8; 12] = [0x30, 0, 0, 0, 0x30, 0, 1, 0, 0x30, 0, 2, 0];

/// Makes of the Flipper a programmer for a computer, which gives its commands over a serial line. `avrdude -c
/// arduino_as_isp` speaks to it, and so does the Arduino IDE, as "Arduino as ISP".
///
/// Give it what the computer sends with [`listen`](Self::listen), and do what [`turn`](Self::turn) says. The computer
/// decides what is erased and written, so a person has to see that this is on.
#[derive(Clone, Debug)]
pub struct Programmer {
    command: [u8; LONGEST_COMMAND],
    /// How many bytes of the command came, also those that there is no room for.
    heard: usize,
    device: Device,
    /// Of a word, in the segment that the computer has told the chip.
    address: u16,
    is_entered: bool,
    task: Task,
    is_asked: bool,
    reply: Reply,
}

/// What to do now.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Turn<'a> {
    /// Wait for the computer.
    Listen,
    /// Send this to the computer.
    Reply(&'a [u8]),
    /// Do this with the chip. What was read is given to the next turn, as for any job. It never ends by itself.
    Do(Step<'a, Infallible>),
}

/// What the computer said of the chip.
#[derive(Clone, Copy, Debug)]
struct Device {
    /// Before it said anything, each word is written by itself. That is right for pages of any size.
    page: u16,
    eeprom: u16,
    /// The level of RESET that stops the chip.
    active: Level,
}

#[derive(Clone, Debug)]
struct Reply {
    bytes: [u8; LONGEST_WRITE + 2],
    length: usize,
}

#[expect(clippy::large_enum_variant, reason = "there is one, and no heap")]
#[derive(Clone, Debug)]
enum Task {
    Listen,
    Reply,
    Enter(Enter),
    /// Lets go of the chip, and then replies when it was asked to.
    Free {
        replies: bool,
    },
    Release {
        replies: bool,
    },
    /// The answer to the instruction is the reply.
    Tell(Instruction),
    Identify,
    Read(Read),
    Write(Write),
}

impl Default for Programmer {
    fn default() -> Self {
        Self::new()
    }
}

impl Programmer {
    pub const fn new() -> Self {
        Self {
            command: [0; LONGEST_COMMAND],
            heard: 0,
            device: Device { page: 2, eeprom: 0, active: Level::Low },
            address: 0,
            is_entered: false,
            task: Task::Listen,
            is_asked: false,
            reply: Reply { bytes: [0; LONGEST_WRITE + 2], length: 0 },
        }
    }

    /// Whether the chip is held now, so that it does not run its program.
    pub const fn is_holding(&self) -> bool {
        self.is_entered || matches!(self.task, Task::Enter(_) | Task::Free { .. } | Task::Release { .. })
    }

    /// Takes from the start of `bytes` up to the end of a command. It takes nothing while it does the last one.
    pub fn listen(&mut self, bytes: &mut &[u8]) {
        while let (Task::Listen, Some((first, rest))) = (&self.task, bytes.split_first()) {
            *bytes = rest;
            if let Some(place) = self.command.get_mut(self.heard) {
                *place = *first;
            }
            self.heard += 1;
            if self.heard == self.length() {
                self.heard = 0;
                self.is_asked = false;
                self.task = self.obey(*first);
            }
        }
    }

    /// Lets go of the chip, when the person wants the pins back or the computer went away. A step or two may still come
    /// before it listens again.
    pub fn stop(&mut self) {
        self.task = if self.is_holding() { Task::Free { replies: false } } else { Task::Listen };
        self.is_entered = false;
        self.is_asked = false;
        self.heard = 0;
    }

    pub fn turn(&mut self, heard: &[u8]) -> Turn<'_> {
        if replace(&mut self.is_asked, true) {
            self.advance(heard);
        }
        self.settle();
        let step = match &self.task {
            Task::Listen => None,
            Task::Reply => return Turn::Reply(&self.reply.bytes[..self.reply.length]),
            Task::Enter(enter) => enter.ask().of(),
            Task::Free { .. } => Some(Step::Reset(!self.device.active)),
            Task::Release { .. } => Some(Step::Release),
            Task::Tell(instruction) => Some(Step::Exchange(instruction)),
            Task::Identify => Some(Step::Exchange(&SIGNATURE)),
            Task::Read(read) => read.ask().of(),
            Task::Write(write) => write.ask().of(),
        };
        step.map_or(Turn::Listen, Turn::Do)
    }

    /// The last step is done, and this was read.
    fn advance(&mut self, heard: &[u8]) {
        self.task = match &mut self.task {
            Task::Listen | Task::Reply | Task::Release { replies: false } => Task::Listen,
            Task::Free { replies } => Task::Release { replies: *replies },
            Task::Release { replies: true } => self.reply.end(stk::OK),
            Task::Tell(_) => {
                self.reply.push(&[answer(heard, 0)]);
                self.reply.end(stk::OK)
            }
            Task::Identify => {
                self.reply.push(&[0, 1, 2].map(|at| answer(heard, at)));
                self.reply.end(stk::OK)
            }
            Task::Enter(enter) => return enter.hear(heard),
            Task::Read(read) => return read.hear(heard),
            Task::Write(write) => return write.hear(heard),
        };
    }

    /// Goes on past what needs nobody: the bytes that were read, and the end of a job.
    fn settle(&mut self) {
        self.task = loop {
            match &mut self.task {
                Task::Enter(enter) => {
                    let Step::Done(entered) = enter.ask() else { return };
                    self.is_entered = entered.is_some();
                    break self.reply.end(if self.is_entered { stk::OK } else { stk::NO_DEVICE });
                }
                Task::Read(read) => {
                    match read.ask() {
                        Step::Content { bytes, .. } => self.reply.push(bytes),
                        Step::Done(_) => break self.reply.end(stk::OK),
                        _ => return,
                    }
                    read.hear(&[]);
                }
                Task::Write(write) => {
                    let Step::Done(result) = write.ask() else { return };
                    break self.reply.end(if result.is_ok() { stk::OK } else { stk::FAILED });
                }
                _ => return,
            }
        };
    }

    /// How long the command is. As long as nobody can say, it is longer than anything.
    fn length(&self) -> usize {
        match self.command[0] {
            // It is how a computer finds the end of what it does not know.
            stk::END => 1,
            stk::GET_PARAMETER | stk::WRITE_EEPROM => 3,
            stk::SET_PARAMETER | stk::LOAD_ADDRESS | stk::WRITE_FLASH => 4,
            stk::READ_PAGE => 5,
            stk::UNIVERSAL => 6,
            stk::SET_DEVICE_MORE => 7,
            stk::SET_DEVICE => 22,
            stk::WRITE_PAGE if self.heard < 3 => usize::MAX,
            stk::WRITE_PAGE => 4 + self.count() + 1,
            _ => 2,
        }
    }

    /// The bytes that a page has, in the command to read or write one.
    fn count(&self) -> usize {
        u16::from_be_bytes([self.command[1], self.command[2]]).into()
    }

    /// The whole command is there, and this is its last byte.
    fn obey(&mut self, last: u8) -> Task {
        self.reply.length = 0;
        let command = self.command[0];
        if command == stk::END || last != stk::END {
            return self.reply.end(stk::NO_SYNC);
        }
        self.reply.push(&[stk::IN_SYNC]);
        match command {
            stk::GET_SYNC | stk::SET_DEVICE_MORE => self.reply.end(stk::OK),
            stk::GET_SIGN_ON => {
                self.reply.push(stk::SIGN_ON);
                self.reply.end(stk::OK)
            }
            stk::GET_PARAMETER => {
                let known = [stk::HARDWARE, stk::MAJOR, stk::MINOR, stk::CONNECTION];
                let value =
                    known.iter().find(|(parameter, _)| *parameter == self.command[1]).map_or(0, |known| known.1);
                self.reply.push(&[value]);
                self.reply.end(stk::OK)
            }
            stk::SET_DEVICE => {
                let device = &self.command[1..];
                self.device = Device {
                    page: u16::from_be_bytes([device[12], device[13]]),
                    eeprom: u16::from_be_bytes([device[14], device[15]]),
                    // The codes from here on are those of the AT89S, which are no AVR.
                    active: if device[0] >= 0xE0 { Level::High } else { Level::Low },
                };
                self.reply.end(stk::OK)
            }
            // Also when it is in already: after it has erased the chip, a computer asks for it again, and only letting go
            // of RESET ends that.
            stk::ENTER => {
                self.is_entered = false;
                let mut enter = Enter::with_reset(self.device.active);
                enter.hear(&[]);
                Task::Enter(enter)
            }
            stk::LEAVE if replace(&mut self.is_entered, false) => Task::Free { replies: true },
            stk::LEAVE => self.reply.end(stk::OK),
            stk::LOAD_ADDRESS => {
                self.address = u16::from_le_bytes([self.command[1], self.command[2]]);
                self.reply.end(stk::OK)
            }
            stk::UNIVERSAL if self.is_entered => {
                let [_, a, b, c, d, ..] = self.command;
                Task::Tell([a, b, c, d])
            }
            stk::READ_SIGNATURE if self.is_entered => Task::Identify,
            stk::READ_PAGE if self.is_entered => self.read_page(),
            stk::WRITE_PAGE if self.is_entered => self.write_page(),
            // Nothing can be set. And a word or a byte alone is not written: avrdude never asks for it.
            stk::UNIVERSAL
            | stk::READ_SIGNATURE
            | stk::READ_PAGE
            | stk::WRITE_PAGE
            | stk::SET_PARAMETER
            | stk::WRITE_FLASH
            | stk::WRITE_EEPROM => self.reply.end(stk::FAILED),
            _ => {
                self.reply.length = 0;
                self.reply.end(stk::UNKNOWN)
            }
        }
    }

    fn read_page(&mut self) -> Task {
        let count = self.count();
        let Some(memory) = self.memory().filter(|_| count <= LONGEST_WRITE) else {
            return self.reply.end(stk::FAILED);
        };
        let at = 2 * u32::from(self.address);
        self.pass(memory, count);
        let mut read = Read::plain(memory, at..at + count as u32);
        read.hear(&[]);
        Task::Read(read)
    }

    fn write_page(&mut self) -> Task {
        let count = self.count();
        let at = 2 * u32::from(self.address);
        let write = self
            .memory()
            .filter(|memory| *memory == Memory::Flash || count <= self.device.eeprom.into())
            .zip(self.command.get(4..4 + count))
            .and_then(|(memory, bytes)| Some((memory, Write::plain(memory, Some(self.device.page), at, bytes)?)));
        let Some((memory, mut write)) = write else { return self.reply.end(stk::FAILED) };
        self.pass(memory, count);
        write.hear(&[]);
        Task::Write(write)
    }

    /// Which memory the command to read or write a page is about.
    fn memory(&self) -> Option<Memory> {
        match self.command[3] {
            stk::FLASH => Some(Memory::Flash),
            stk::EEPROM => Some(Memory::Eeprom),
            _ => None,
        }
    }

    /// After a page of the flash the next one follows. The computer always says where it is in the EEPROM.
    fn pass(&mut self, memory: Memory, count: usize) {
        if memory == Memory::Flash {
            self.address = self.address.wrapping_add(count.div_ceil(2) as u16);
        }
    }
}

impl Reply {
    /// What does not fit is left out. Nothing that is that long is ever asked for.
    fn push(&mut self, bytes: &[u8]) {
        for (place, byte) in self.bytes[self.length..].iter_mut().zip(bytes) {
            *place = *byte;
            self.length += 1;
        }
    }

    fn end(&mut self, status: u8) -> Task {
        self.push(&[status]);
        Task::Reply
    }
}
