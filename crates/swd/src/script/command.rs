// SPDX-License-Identifier: GPL-3.0-only

use crate::cortex::Register;

/// One line of a script.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Command<'a> {
    /// An empty line, a comment, or a word after `errors` that means nothing.
    Nothing,
    /// `.label name`
    Label(&'a str),
    /// `goto name`: to the first label of this file with that name.
    Goto(&'a str),
    /// `call name`: the file `name.swd` beside this one.
    Call(&'a str),
    /// `status 0` shows no more what is being done, and `status 1` does again.
    Status { is_shown: bool },
    /// `errors ignore` goes on after a command that failed, and `errors fail` does not.
    Errors { are_ignored: bool },
    /// `message milliseconds text`, and then `dialog` when the person has to say whether to go on.
    Message { milliseconds: u32, text: &'a str, asks: bool },
    /// `beep 0` or `beep 1`
    Beep(Tune),
    /// `max_tries count`: how often a read or a write of memory is tried.
    MaxTries(u16),
    /// `swd_clock_delay microseconds`: how long half a pulse is made longer.
    ClockDelay(u32),
    /// `swd_idle_bits count`: pulses between two words.
    IdleBits(u8),
    /// `block_size bytes`: how much `mem_dump` reads at once.
    BlockSize(u16),
    /// `abort`: clears what went wrong.
    Abort,
    /// `mem_dump file address length flags`. Of the flags, 1 goes on after what cannot be read, and 2 is happy with a
    /// part of it.
    Dump { file: &'a str, address: u32, length: u32, skips: bool, takes_less: bool },
    /// `mem_ldmst address value mask`: keeps the bits of the mask, and adds the value.
    Modify { address: u32, value: u32, mask: u32 },
    /// `mem_write address value`
    Write { address: u32, value: u32 },
    /// `mem_read address`
    Read { address: u32 },
    /// `dp_write value register bank`. Here registers go from 0 to 3. Without a bank, or with one above 15, it is the one
    /// that was selected last.
    WriteDebug { value: u32, register: u8, bank: Option<u8> },
    /// `dp_read register bank`
    ReadDebug { register: u8, bank: Option<u8> },
    /// `ap_scan`: looks for all access ports.
    Ports,
    /// `ap_select port`: the one that everything after it goes through.
    SelectPort(u8),
    /// `ap_read register`. Here registers go from 0 to 0xFC.
    ReadPort { register: u8 },
    /// `ap_write value register`
    WritePort { value: u32, register: u8 },
    /// `core_halt`
    Halt,
    /// `core_step`
    Step,
    /// `core_continue`
    Resume,
    /// `core_regs`
    Registers,
    /// `core_reg_get register`
    ReadRegister(Register),
    /// `core_reg_set register value`
    WriteRegister(Register, u32),
    /// `core_cpuid`
    CoreId,
}

/// What `beep` plays.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tune {
    Good,
    Bad,
}

/// The words that a line can begin with.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Name {
    Comment,
    Label,
    Goto,
    Call,
    Status,
    Errors,
    Message,
    Beep,
    MaxTries,
    ClockDelay,
    IdleBits,
    BlockSize,
    Abort,
    Dump,
    Modify,
    Write,
    Read,
    WriteDebug,
    ReadDebug,
    Ports,
    SelectPort,
    ReadPort,
    WritePort,
    Halt,
    Step,
    Resume,
    Registers,
    ReadRegister,
    WriteRegister,
    CoreId,
}

impl Name {
    /// As they are written. The README of SWD Probe still has the two last ones by their old names, which that app does
    /// not know any more.
    pub const ALL: [(&str, Self); 32] = [
        ("#", Self::Comment),
        (".label", Self::Label),
        ("goto", Self::Goto),
        ("call", Self::Call),
        ("status", Self::Status),
        ("errors", Self::Errors),
        ("message", Self::Message),
        ("beep", Self::Beep),
        ("max_tries", Self::MaxTries),
        ("swd_clock_delay", Self::ClockDelay),
        ("swd_idle_bits", Self::IdleBits),
        ("block_size", Self::BlockSize),
        ("abort", Self::Abort),
        ("mem_dump", Self::Dump),
        ("mem_ldmst", Self::Modify),
        ("mem_write", Self::Write),
        ("mem_read", Self::Read),
        ("dp_write", Self::WriteDebug),
        ("dp_read", Self::ReadDebug),
        ("ap_scan", Self::Ports),
        ("ap_select", Self::SelectPort),
        ("ap_read", Self::ReadPort),
        ("ap_write", Self::WritePort),
        ("core_halt", Self::Halt),
        ("core_step", Self::Step),
        ("core_continue", Self::Resume),
        ("core_regs", Self::Registers),
        ("core_reg_get", Self::ReadRegister),
        ("core_reg_set", Self::WriteRegister),
        ("core_cpuid", Self::CoreId),
        ("apscan", Self::Ports),
        ("apselect", Self::SelectPort),
    ];

    /// The one that a line begins with. Nothing has to be between it and what follows, as in `beep1` or `#so`.
    pub fn of(line: &[u8]) -> Option<(Self, &'static str)> {
        let found = Self::ALL.iter().find(|(word, _)| line.starts_with(word.as_bytes()));
        found.map(|(word, name)| (*name, *word))
    }
}

/// What is wrong with a line.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mistake {
    /// It begins with no command that there is.
    Unknown,
    /// It has less than the command needs.
    Missing,
    /// What should be a number is none, or one of more than 32 bits. They are written as 26 or 0x1A.
    NotANumber,
    /// The number is one that the command does not take.
    OutOfRange,
    /// It is too long to be kept, or a name in it is.
    TooLong,
    /// It has bytes that are no text.
    NotText,
    /// There is no label with this name in the file.
    NoLabel,
    /// Files call each other too deep.
    TooDeep,
    /// There are no labels to go to when each line is typed by itself.
    OnlyInAFile,
}

/// The words of a line. Quotes keep spaces in a word, and are taken out of it, also from the middle.
struct Words<'a> {
    rest: &'a mut [u8],
}

const fn is_blank(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\r' | b'\n')
}

impl<'a> Words<'a> {
    fn next(&mut self) -> Result<Option<&'a str>, Mistake> {
        let line = core::mem::take(&mut self.rest);
        let Some(start) = line.iter().position(|&byte| !is_blank(byte)) else {
            return Ok(None);
        };
        let line = &mut line[start..];
        let (mut length, mut read, mut is_quoted) = (0, 0, false);
        while let Some(&byte) = line.get(read) {
            read += 1;
            match byte {
                b'"' => is_quoted = !is_quoted,
                _ if !is_quoted && is_blank(byte) => break,
                _ => {
                    line[length] = byte;
                    length += 1;
                }
            }
        }
        let (before, rest) = line.split_at_mut(read);
        self.rest = rest;
        core::str::from_utf8(&before[..length]).map(Some).map_err(|_| Mistake::NotText)
    }

    fn word(&mut self) -> Result<&'a str, Mistake> {
        self.next()?.ok_or(Mistake::Missing)
    }

    fn number(&mut self) -> Result<u32, Mistake> {
        number(self.word()?)
    }

    /// 0 when there is none.
    fn number_or_0(&mut self) -> Result<u32, Mistake> {
        self.next()?.map_or(Ok(0), number)
    }

    fn bank(&mut self) -> Result<Option<u8>, Mistake> {
        let bank = self.next()?.map(number).transpose()?;
        Ok(bank.filter(|bank| *bank < 16).map(|bank| bank as u8))
    }

    fn number_to(&mut self, last: u32) -> Result<u32, Mistake> {
        within(self.number()?, 0, last)
    }
}

fn number(word: &str) -> Result<u32, Mistake> {
    let hex = word.strip_prefix("0x").or_else(|| word.strip_prefix("0X"));
    let (digits, radix) = hex.map_or((word, 10), |digits| (digits, 16));
    if digits.starts_with('+') {
        return Err(Mistake::NotANumber);
    }
    u32::from_str_radix(digits, radix).map_err(|_| Mistake::NotANumber)
}

fn within(number: u32, first: u32, last: u32) -> Result<u32, Mistake> {
    if (first..=last).contains(&number) { Ok(number) } else { Err(Mistake::OutOfRange) }
}

impl<'a> Command<'a> {
    /// What the line says. It is changed on the way, because the quotes go out of it.
    pub fn parse(line: &'a mut [u8]) -> Result<Self, Mistake> {
        if line.iter().all(|&byte| is_blank(byte)) {
            return Ok(Self::Nothing);
        }
        let (name, word) = Name::of(line).ok_or(Mistake::Unknown)?;
        let mut words = Words { rest: &mut line[word.len()..] };
        Ok(match name {
            Name::Comment => Self::Nothing,
            Name::Label => Self::Label(words.word()?),
            Name::Goto => Self::Goto(words.word()?),
            Name::Call => Self::Call(words.word()?),
            Name::Status => Self::Status { is_shown: words.number_or_0()? != 0 },
            Name::Errors => match words.word()? {
                "ignore" => Self::Errors { are_ignored: true },
                "fail" => Self::Errors { are_ignored: false },
                _ => Self::Nothing,
            },
            Name::Message => Self::Message {
                milliseconds: within(words.number()?, 0, 60_000)?,
                text: words.next()?.unwrap_or(""),
                asks: words.next()? == Some("dialog"),
            },
            Name::Beep => match words.number_or_0()? {
                0 => Self::Beep(Tune::Good),
                1 => Self::Beep(Tune::Bad),
                _ => return Err(Mistake::OutOfRange),
            },
            Name::MaxTries => Self::MaxTries(within(words.number()?, 1, 1024)? as u16),
            Name::ClockDelay => Self::ClockDelay(words.number_to(1_000_000)?),
            Name::IdleBits => Self::IdleBits(words.number_to(32)? as u8),
            Name::BlockSize => match within(words.number()?, 4, 4096)? {
                size if size % 4 == 0 => Self::BlockSize(size as u16),
                _ => return Err(Mistake::OutOfRange),
            },
            Name::Abort => Self::Abort,
            Name::Dump => {
                let (file, address, length) = (words.word()?, words.number()?, words.number()?);
                let flags = words.number_or_0()?;
                Self::Dump { file, address, length, skips: flags & 1 != 0, takes_less: flags & 2 != 0 }
            }
            Name::Modify => Self::Modify { address: words.number()?, value: words.number()?, mask: words.number()? },
            Name::Write => Self::Write { address: words.number()?, value: words.number()? },
            Name::Read => Self::Read { address: words.number()? },
            Name::WriteDebug => {
                Self::WriteDebug { value: words.number()?, register: words.number_to(3)? as u8, bank: words.bank()? }
            }
            Name::ReadDebug => Self::ReadDebug { register: words.number_to(3)? as u8, bank: words.bank()? },
            Name::Ports => Self::Ports,
            Name::SelectPort => Self::SelectPort(words.number_to(255)? as u8),
            Name::ReadPort => Self::ReadPort { register: words.number_to(255)? as u8 },
            Name::WritePort => Self::WritePort { value: words.number()?, register: words.number_to(255)? as u8 },
            Name::Halt => Self::Halt,
            Name::Step => Self::Step,
            Name::Resume => Self::Resume,
            Name::Registers => Self::Registers,
            Name::ReadRegister => Self::ReadRegister(Register(words.number_to(0x7F)? as u8)),
            Name::WriteRegister => Self::WriteRegister(Register(words.number_to(0x7F)? as u8), words.number()?),
            Name::CoreId => Self::CoreId,
        })
    }
}
