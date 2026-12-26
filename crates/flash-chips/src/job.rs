// SPDX-License-Identifier: GPL-3.0-only

use crate::chip::Reach;
use crate::{Chip, Head, Id, Span, Step, Then, Vendor, Writes};

mod command {
    pub const READ_ID: u8 = 0x9F;
    pub const READ: u8 = 0x03;
    pub const WRITE: u8 = 0x02;
    pub const WRITE_BYTES: u8 = 0xAF;
    pub const WRITE_WORDS: u8 = 0xAD;
    pub const ERASE: u8 = 0xC7;
    pub const ALLOW: u8 = 0x06;
    pub const FORBID: u8 = 0x04;
    pub const READ_STATUS: u8 = 0x05;
    pub const ALLOW_STATUS: u8 = 0x50;
    pub const WRITE_STATUS: u8 = 0x01;
    pub const WAKE: u8 = 0xAB;
    pub const LONG_ADDRESSES: u8 = 0xB7;
    pub const SHORT_ADDRESSES: u8 = 0xE9;
    pub const WRITE_BANK: u8 = 0x17;

    // The AT45DB161D has these in its document 3500, sections 7 and 8.
    pub const DATA_FLASH_STATUS: u8 = 0xD7;
    /// Takes a page into the first buffer of the chip.
    pub const DATA_FLASH_LOAD: u8 = 0x53;
    /// Fills the first buffer, erases a page and writes the buffer to it.
    pub const DATA_FLASH_WRITE: u8 = 0x82;
    /// Erases eight pages.
    pub const DATA_FLASH_ERASE: u8 = 0x50;
    pub const DATA_FLASH_UNPROTECT: [u8; 4] = [0x3D, 0x2A, 0x7F, 0x9A];
}

/// The id is asked again before each block of so many bytes, so that a chip that was pulled out is noticed.
const BLOCK: u32 = 4096;
/// A chip that is busy says so. One that answers with nothing but ones or zeros for so long is not there. Old chips do
/// answer like that while they write, but not for seconds.
const SILENCE: u16 = 10_000;
/// How long to wait for a chip that has to be left in order, when the job is over anyway.
const LAST_WAIT: u16 = 20;
/// How many times the protection is taken away in some way before the chip is believed.
const ATTEMPTS: u8 = 3;

/// Looks for a chip, until one answers or whoever looks has enough.
#[derive(Clone, Debug)]
pub struct Detect {
    next: Look,
    is_asked: bool,
}

#[derive(Clone, Copy, Debug)]
enum Look {
    Ask,
    /// A chip that sleeps does nothing but wake up.
    Wake,
    /// One of SST that was left in the middle of its writing hears nothing else.
    Leave,
    Rest,
}

/// Something that takes the whole chip, or as much of it as a file has.
#[derive(Clone, Debug)]
pub struct Job {
    chip: Chip,
    act: Act,
    next: Phase,
    is_asked: bool,
    at: u32,
    end: u32,
    /// How long the chip answered nothing.
    silent: u16,
    is_long: bool,
    /// Whether the chip counts the address by itself, and takes nothing but the next bytes.
    is_streaming: bool,
    /// Whether the chip was still there after all was done.
    is_seen: bool,
    result: Result<(), Fault>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Act {
    /// So many bytes at a time.
    Read(usize),
    Erase,
    Write,
    /// How many times it was tried.
    Unprotect(u8),
}

/// Each asks for one step.
#[derive(Clone, Copy, Debug)]
enum Phase {
    /// How the chip is, at first or after something was done.
    Status(Point),
    Rest(Point),
    /// With the bit of the status that is not about protection.
    AllowStatus(u8),
    WriteStatus(u8),
    AllowReach {
        is_long: bool,
    },
    Reach {
        is_long: bool,
    },
    Identify,
    Allow,
    Allowed,
    /// Brings what a page has, before only a part of it is written.
    Load,
    Act,
    Forbid,
    Over,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Point {
    Opened,
    Loaded,
    Acted,
    Stopped,
}

/// Why a job ended before its end.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fault {
    /// The chip is not the one from before: somebody pulled it out, or changed it.
    OtherChip(Id),
    /// It does not answer any more.
    Silent,
    /// It does not let itself be erased or written. [`Job::unprotect`] may help. The pin WP can also hold it.
    Protected,
    /// It answers, and did not do what it was told.
    Refused,
    /// With [`Job::stop`].
    Stopped,
}

/// Where the first byte is that differs, when this is what the chip and the file have from `at` on.
pub fn difference(at: u32, chip: &[u8], file: &[u8]) -> Option<u32> {
    chip.iter().zip(file).position(|(chip, file)| chip != file).map(|count| at + count as u32)
}

impl Default for Detect {
    fn default() -> Self {
        Self::new()
    }
}

impl Detect {
    pub const fn new() -> Self {
        Self { next: Look::Ask, is_asked: false }
    }

    pub fn step(&mut self, heard: &[u8]) -> Step<Id> {
        if self.is_asked {
            self.next = match self.next {
                Look::Ask => match heard {
                    [maker, kind, capacity] if !Id([*maker, *kind, *capacity]).is_nobody() => {
                        self.is_asked = false;
                        return Step::Done(Id([*maker, *kind, *capacity]));
                    }
                    _ => Look::Wake,
                },
                Look::Wake => Look::Leave,
                Look::Leave => Look::Rest,
                Look::Rest => Look::Ask,
            };
        }
        self.is_asked = true;
        match self.next {
            Look::Ask => ask(&[command::READ_ID], 3),
            Look::Wake => tell(&[command::WAKE]),
            Look::Leave => tell(&[command::FORBID]),
            Look::Rest => Step::Wait(10),
        }
    }
}

impl Job {
    /// Reads from the start as many bytes as this, or as many as there are. They come as [`Then::Content`], never more
    /// than `room` at a time.
    ///
    /// To compare a chip with a file is to read it, and [`difference`] says where they are not the same.
    pub fn read(chip: &Chip, count: u32, room: usize) -> Self {
        Self::new(chip, Act::Read(room.max(1)), count)
    }

    /// Erases everything. It takes from less than a second to several minutes, and a chip that has begun goes on when the
    /// job does not.
    pub fn erase(chip: &Chip) -> Self {
        Self::new(chip, Act::Erase, chip.size)
    }

    /// Writes a file of so many bytes from the start on, or as much of it as there is room for. It asks for them as
    /// [`Then::File`], in order, and never for more than a page.
    pub fn write(chip: &Chip, count: u32) -> Self {
        Self::new(chip, Act::Write, count)
    }

    /// Takes the protection away that keeps a chip from being erased and written. The chips of SST and some of Atmel
    /// always wake up with it.
    ///
    /// First in the way that a chip forgets when its power goes. When it does not know that one, for good.
    pub fn unprotect(chip: &Chip) -> Self {
        Self::new(chip, Act::Unprotect(0), 0)
    }

    fn new(chip: &Chip, act: Act, count: u32) -> Self {
        Self {
            chip: *chip,
            act,
            next: Phase::Status(Point::Opened),
            is_asked: false,
            at: 0,
            end: count.min(chip.size),
            silent: 0,
            is_long: false,
            is_streaming: false,
            is_seen: false,
            result: Ok(()),
        }
    }

    /// How many bytes are done, and how many there are. Only a DataFlash says while it is erased how far it is.
    pub const fn progress(&self) -> (u32, u32) {
        (self.at, self.end)
    }

    /// Ends it now. A few steps may still come, which leave the chip as others expect it.
    ///
    /// To drop the job does no harm either: the next one finds the chip as it is. But until its power goes, a chip of
    /// more than 16 MiB wants long addresses, which other programs may not know.
    pub fn stop(&mut self) {
        if matches!(self.next, Phase::Over) || self.result.is_err() {
            return;
        }
        if self.is_asked {
            // What the chip was just told also has to be taken back.
            self.is_long |= matches!(self.next, Phase::Reach { .. });
            self.is_streaming |= matches!(self.next, Phase::Act) && self.act == Act::Write && self.span_streams();
        }
        self.result = Err(Fault::Stopped);
        self.is_asked = false;
        self.silent = 0;
        let is_left_open = self.is_long || self.is_streaming;
        self.next = if is_left_open { Phase::Status(Point::Stopped) } else { Phase::Over };
    }

    /// What to do next, after what the last step read. When it is over it says so as often as it is asked.
    pub fn step(&mut self, heard: &[u8]) -> Step<Result<(), Fault>> {
        if self.is_asked {
            self.next = self.hear(heard).unwrap_or_else(|fault| {
                self.result = self.result.and(Err(fault));
                self.wind_down()
            });
        }
        self.is_asked = true;
        self.ask()
    }

    fn ask(&self) -> Step<Result<(), Fault>> {
        match self.next {
            Phase::Status(_) => ask(&[self.status_command()], 1),
            Phase::Rest(_) => Step::Wait(self.rest()),
            Phase::AllowStatus(_) => tell(&[match self.act {
                Act::Unprotect(0) => command::ALLOW_STATUS,
                _ => command::ALLOW,
            }]),
            Phase::WriteStatus(_) if self.data_flash().is_some() => tell(&command::DATA_FLASH_UNPROTECT),
            Phase::WriteStatus(status) => tell(&[command::WRITE_STATUS, status]),
            Phase::AllowReach { .. } | Phase::Allow => tell(&[command::ALLOW]),
            Phase::Reach { is_long } => match (self.chip.reach(), is_long) {
                (Reach::Bank, _) => tell(&[command::WRITE_BANK, u8::from(is_long) << 7]),
                (_, true) => tell(&[command::LONG_ADDRESSES]),
                (_, false) => tell(&[command::SHORT_ADDRESSES]),
            },
            Phase::Identify => ask(&[command::READ_ID], 3),
            Phase::Allowed => ask(&[command::READ_STATUS], 1),
            Phase::Load => tell(&self.addressed(command::DATA_FLASH_LOAD)),
            Phase::Act => self.ask_to_act(),
            Phase::Forbid => tell(&[command::FORBID]),
            Phase::Over => Step::Done(self.result),
        }
    }

    fn ask_to_act(&self) -> Step<Result<(), Fault>> {
        let span = self.span();
        let writes = match self.act {
            Act::Read(_) => return Step::Exchange { send: self.addressed(command::READ), then: Then::Content(span) },
            Act::Erase => {
                return match self.data_flash() {
                    Some(_) => tell(&self.addressed(command::DATA_FLASH_ERASE)),
                    None => tell(&[command::ERASE]),
                };
            }
            Act::Write | Act::Unprotect(_) => self.chip.writes,
        };
        let send = match writes {
            Writes::DataFlash(_) => self.addressed(command::DATA_FLASH_WRITE),
            Writes::Words if span.count == 1 => self.addressed(command::WRITE),
            Writes::Bytes if self.is_streaming => Head::new(&[command::WRITE_BYTES]),
            Writes::Words if self.is_streaming => Head::new(&[command::WRITE_WORDS]),
            Writes::Bytes => self.addressed(command::WRITE_BYTES),
            Writes::Words => self.addressed(command::WRITE_WORDS),
            Writes::Pages(_) => self.addressed(command::WRITE),
        };
        Step::Exchange { send, then: Then::File(span) }
    }

    fn hear(&mut self, heard: &[u8]) -> Result<Phase, Fault> {
        Ok(match self.next {
            Phase::Status(point) => return self.hear_status(heard.first().copied().unwrap_or(0xFF), point),
            Phase::Rest(point) => Phase::Status(point),
            Phase::AllowStatus(status) => Phase::WriteStatus(status),
            Phase::WriteStatus(_) => Phase::Status(Point::Acted),
            Phase::AllowReach { is_long } => Phase::Reach { is_long },
            Phase::Reach { is_long } => {
                self.is_long = is_long;
                if is_long { self.go_on() } else { Phase::Over }
            }
            Phase::Identify => {
                let id = Id([0, 1, 2].map(|at| heard.get(at).copied().unwrap_or(0xFF)));
                if id != self.chip.id {
                    return Err(Fault::OtherChip(id));
                }
                match (self.act, self.data_flash()) {
                    _ if self.at == self.end => {
                        self.is_seen = true;
                        self.wind_down()
                    }
                    (Act::Erase | Act::Write, None) => Phase::Allow,
                    (Act::Write, Some(page)) if self.span().count < page as usize => Phase::Load,
                    _ => Phase::Act,
                }
            }
            Phase::Allow => Phase::Allowed,
            Phase::Allowed if is_allowed(heard) => Phase::Act,
            Phase::Allowed => return Err(Fault::Refused),
            Phase::Load => Phase::Status(Point::Loaded),
            Phase::Act => {
                self.is_streaming = self.act == Act::Write && self.span_streams();
                self.at += self.span().count as u32;
                match self.act {
                    Act::Read(_) if self.at < self.end && !self.at.is_multiple_of(BLOCK) => Phase::Act,
                    Act::Read(_) => self.go_on(),
                    _ => Phase::Status(Point::Acted),
                }
            }
            Phase::Forbid => {
                self.is_streaming = false;
                // The last byte of an odd number is written by itself.
                if self.result.is_ok() && self.at < self.end { Phase::Allow } else { self.wind_down() }
            }
            Phase::Over => Phase::Over,
        })
    }

    fn hear_status(&mut self, status: u8, point: Point) -> Result<Phase, Fault> {
        let is_busy = match self.data_flash() {
            Some(_) => status & 1 << 7 == 0,
            None => status & 1 != 0,
        };
        if is_busy {
            let is_silent = matches!(status, 0x00 | 0xFF);
            self.silent = if is_silent { self.silent.saturating_add(self.rest()) } else { 0 };
            let patience = if point == Point::Stopped { LAST_WAIT } else { SILENCE };
            if self.silent < patience {
                return Ok(Phase::Rest(point));
            }
            return if point == Point::Stopped { Ok(self.wind_down()) } else { Err(Fault::Silent) };
        }
        self.silent = 0;
        let is_protected = self.is_protected(status);
        match (point, self.act) {
            (Point::Stopped, _) => Ok(self.wind_down()),
            (Point::Loaded, _) => Ok(Phase::Act),
            (_, Act::Unprotect(_)) if !is_protected => Ok(Phase::Over),
            (Point::Opened, Act::Unprotect(_)) => Ok(self.write_status(status)),
            (Point::Acted, Act::Unprotect(attempt)) if attempt + 1 < ATTEMPTS => {
                self.act = Act::Unprotect(attempt + 1);
                Ok(self.write_status(status))
            }
            (Point::Acted, Act::Unprotect(_)) => Err(Fault::Protected),
            (Point::Opened, Act::Erase | Act::Write) if is_protected => Err(Fault::Protected),
            (Point::Opened, _) => {
                self.settle_pages(status);
                Ok(self.begin())
            }
            _ if self.is_streaming && self.span_streams() => Ok(Phase::Act),
            _ if self.is_streaming => Ok(Phase::Forbid),
            // A chip that did what it was allowed to does not allow it any longer.
            _ if self.data_flash().is_none() && status & 1 << 1 != 0 => Err(Fault::Refused),
            (Point::Acted, Act::Erase) if self.at < self.end => Ok(Phase::Act),
            (Point::Acted, _) => Ok(self.go_on()),
        }
    }

    /// The first thing after the chip said that it has time.
    fn begin(&mut self) -> Phase {
        if self.at == self.end {
            return Phase::Over;
        }
        match self.chip.reach() {
            Reach::Allowed if self.act != Act::Erase => Phase::AllowReach { is_long: true },
            Reach::Command | Reach::Bank if self.act != Act::Erase => Phase::Reach { is_long: true },
            _ => Phase::Identify,
        }
    }

    /// The next block, if there is one.
    fn go_on(&mut self) -> Phase {
        if self.at < self.end { Phase::Identify } else { self.wind_down() }
    }

    /// Whether what is written next is a part of a stream. The last byte of an odd number is not one of words.
    fn span_streams(&self) -> bool {
        match self.chip.writes {
            Writes::Bytes => self.at < self.end,
            Writes::Words => self.end - self.at >= 2,
            Writes::Pages(_) | Writes::DataFlash(_) => false,
        }
    }

    /// Leaves the chip as it was found, one step after the other.
    fn wind_down(&mut self) -> Phase {
        if self.is_streaming {
            Phase::Forbid
        } else if self.result.is_ok() && !self.is_seen {
            Phase::Identify
        } else if !self.is_long {
            Phase::Over
        } else if self.chip.reach() == Reach::Allowed {
            Phase::AllowReach { is_long: false }
        } else {
            Phase::Reach { is_long: false }
        }
    }

    fn write_status(&self, status: u8) -> Phase {
        // Bit 6 allows the four wires of Macronix, and nobody asked to change that. Zero in the others allows writing
        // everywhere, and the chips of Atmel take it as an order for all of their sectors.
        let kept = status & 1 << 6;
        if self.data_flash().is_some() { Phase::WriteStatus(kept) } else { Phase::AllowStatus(kept) }
    }

    /// An AT45DB can be set for good to pages of 256 or 512 bytes. Then it has a little less room.
    fn settle_pages(&mut self, status: u8) {
        if let Writes::DataFlash(page) = self.chip.writes
            && status & 1 != 0
            && !page.is_power_of_two()
        {
            let count = self.chip.size / u32::from(page);
            let page = 1 << page.ilog2();
            self.chip.writes = Writes::DataFlash(page);
            self.chip.size = count * u32::from(page);
            self.end = self.end.min(self.chip.size);
        }
    }

    fn is_protected(&self, status: u8) -> bool {
        let bits = match (self.chip.writes, self.chip.vendor) {
            (Writes::DataFlash(_), _) => 1 << 1,
            // Bit 4 is the pin WP here.
            (_, Vendor::Atmel | Vendor::Adesto) => 0b0000_1100,
            // Bits 5 and 6 are a fourth of these in some chips, and another thing in others.
            _ => 0b0001_1100,
        };
        status & bits != 0
    }

    const fn data_flash(&self) -> Option<u16> {
        match self.chip.writes {
            Writes::DataFlash(page) => Some(page),
            _ => None,
        }
    }

    const fn status_command(&self) -> u8 {
        match self.data_flash() {
            Some(_) => command::DATA_FLASH_STATUS,
            None => command::READ_STATUS,
        }
    }

    /// How long to leave a busy chip alone, in milliseconds.
    const fn rest(&self) -> u16 {
        match self.act {
            Act::Erase => 50,
            Act::Read(_) => 10,
            Act::Write | Act::Unprotect(_) => 1,
        }
    }

    /// What the next command is about.
    fn span(&self) -> Span {
        let left = self.end - self.at;
        let to_the_end_of = |size: u32| size - self.at % size;
        let count = match (self.act, self.chip.writes) {
            (Act::Read(room), _) => to_the_end_of(BLOCK).min(u32::try_from(room).unwrap_or(BLOCK)),
            (Act::Erase, Writes::DataFlash(page)) => 8 * u32::from(page),
            (Act::Erase, _) => left,
            (Act::Write | Act::Unprotect(_), Writes::Pages(page) | Writes::DataFlash(page)) => {
                to_the_end_of(page.into())
            }
            (Act::Write | Act::Unprotect(_), Writes::Bytes) => 1,
            (Act::Write | Act::Unprotect(_), Writes::Words) => 2,
        };
        Span { at: self.at, count: count.min(left) as usize }
    }

    fn addressed(&self, command: u8) -> Head {
        let address = match self.data_flash() {
            // The page, and then as many bits as it takes to count the bytes of one.
            Some(page) => {
                let page = u32::from(page);
                ((self.at / page) << ((page - 1).ilog2() + 1)) | (self.at % page)
            }
            None => self.at,
        };
        Head::with_address(command, address, if self.is_long { 4 } else { 3 })
    }
}

fn is_allowed(heard: &[u8]) -> bool {
    heard.first().is_some_and(|status| status & 1 << 1 != 0)
}

fn tell<T>(bytes: &[u8]) -> Step<T> {
    Step::Exchange { send: Head::new(bytes), then: Then::Nothing }
}

fn ask<T>(bytes: &[u8], count: usize) -> Step<T> {
    Step::Exchange { send: Head::new(bytes), then: Then::Answer(count) }
}
