// SPDX-License-Identifier: GPL-3.0-only

//! What goes over the line to a module with the chip M100, such as the YRM100, and what comes back.
//!
//! A frame is `BB`, who sends it, a command, the length of what follows in two bytes, that, the sum of all but the first
//! byte, and `7E`. The end of one is found by its length, as `7E` can be in the middle too.
//!
//! The commands and their answers are the ones of the public document of the chip ("Common Control Commands", as M5Stack has
//! it for its UHF unit). The document has more, which Momentum's app does not use and is not here: single channels, the
//! demodulator, tests of the radio, sleep, and what only the tags of NXP and Impinj know.

use crate::tag::{Bank, Control, Epc, Lock, Region, Target, Words};

const START: u8 = 0xBB;
const END: u8 = 0x7E;
/// The start, the sender, the command and the length.
const HEAD: usize = 5;
/// See [`Command::Select`].
const COMPARED: usize = 15;

/// What a reader can be told.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Command {
    About(About),
    /// Looks once for a tag.
    Poll,
    /// Looks so many times, and answers for each tag each time.
    PollMany(u16),
    /// Ends that.
    Stop,
    /// From now on, what is done to a tag is done to the one with this code. It also sets [`Mode::Changes`]. The length of
    /// what is compared goes in one byte, so of a longer code only the first [`COMPARED`] words count.
    Select(Words<31>),
    Selected,
    SelectMode(Mode),
    /// Addresses and counts are in words.
    Read {
        password: u32,
        bank: Bank,
        address: u16,
        count: u16,
    },
    Write {
        password: u32,
        bank: Bank,
        address: u16,
        /// The chip takes no more at once.
        words: Words<32>,
    },
    Lock {
        password: u32,
        target: Target,
        lock: Lock,
    },
    /// The tag never answers again.
    Kill {
        password: u32,
    },
    /// The speed of the line, in baud. There is no answer: it goes on at that speed.
    Speed(u32),
    /// How tags are asked to share the air. The bits are the ones of the Query command of the standard.
    Query,
    SetQuery(u16),
    Region,
    SetRegion(Region),
    /// How strong it sends, in hundredths of a dBm.
    Power,
    SetPower(u16),
}

/// What a module says about itself.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum About {
    Hardware = 0,
    Software = 1,
    Maker = 2,
}

impl About {
    pub const ALL: [Self; 3] = [Self::Hardware, Self::Software, Self::Maker];
}

/// When the tag that was selected is called by its code first.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Always = 0,
    Never = 1,
    /// For everything but looking for tags.
    Changes = 2,
}

impl Command {
    pub const fn code(&self) -> u8 {
        match self {
            Self::About(_) => 0x03,
            Self::SetRegion(_) => 0x07,
            Self::Region => 0x08,
            Self::Selected => 0x0B,
            Self::Select(_) => 0x0C,
            Self::Query => 0x0D,
            Self::SetQuery(_) => 0x0E,
            Self::Speed(_) => 0x11,
            Self::SelectMode(_) => 0x12,
            Self::Poll => 0x22,
            Self::PollMany(_) => 0x27,
            Self::Stop => 0x28,
            Self::Read { .. } => 0x39,
            Self::Write { .. } => 0x49,
            Self::Kill { .. } => 0x65,
            Self::Lock { .. } => 0x82,
            Self::SetPower(_) => 0xB6,
            Self::Power => 0xB7,
        }
    }

    pub fn packet(&self) -> Packet {
        let mut packet = Packet { bytes: [0; Packet::MOST], length: 0 };
        packet.add(&[START, 0, self.code(), 0, 0]);
        match self {
            Self::About(about) => packet.add(&[*about as u8]),
            Self::Select(code) => {
                // The bits of the bank with the code, from where the code begins.
                packet.add(&[Bank::Epc as u8]);
                packet.add(&32_u32.to_be_bytes());
                let compared = &code.bytes()[..code.bytes().len().min(COMPARED * 2)];
                // How many bits, and that the tag answers with all of its code.
                packet.add(&[(compared.len() * 8) as u8, 0]);
                packet.add(compared);
            }
            Self::SelectMode(mode) => packet.add(&[*mode as u8]),
            // The first byte has no meaning in the document.
            Self::PollMany(times) => {
                packet.add(&[0x22]);
                packet.add(&times.to_be_bytes());
            }
            Self::Read { password, bank, address, count } => {
                packet.add(&password.to_be_bytes());
                packet.add(&[*bank as u8]);
                packet.add(&address.to_be_bytes());
                packet.add(&count.to_be_bytes());
            }
            Self::Write { password, bank, address, words } => {
                packet.add(&password.to_be_bytes());
                packet.add(&[*bank as u8]);
                packet.add(&address.to_be_bytes());
                packet.add(&(words.count() as u16).to_be_bytes());
                packet.add(words.bytes());
            }
            Self::Lock { password, target, lock } => {
                packet.add(&password.to_be_bytes());
                packet.add(&lock.bits(*target).to_be_bytes()[1..]);
            }
            Self::Kill { password } => packet.add(&password.to_be_bytes()),
            Self::Speed(speed) => packet.add(&((speed / 100) as u16).to_be_bytes()),
            Self::SetQuery(value) | Self::SetPower(value) => packet.add(&value.to_be_bytes()),
            Self::SetRegion(region) => packet.add(&[code_of(*region)]),
            Self::Poll | Self::Stop | Self::Selected | Self::Query | Self::Region | Self::Power => {}
        }
        let length = (packet.length - HEAD) as u16;
        packet.bytes[3..HEAD].copy_from_slice(&length.to_be_bytes());
        packet.add(&[sum(&packet.bytes[1..packet.length]), END]);
        packet
    }
}

const fn code_of(region: Region) -> u8 {
    match region {
        Region::China900 => 1,
        Region::Usa => 2,
        Region::Europe => 3,
        Region::China800 => 4,
        Region::Korea => 6,
    }
}

fn sum(bytes: &[u8]) -> u8 {
    bytes.iter().fold(0, |sum, byte| sum.wrapping_add(*byte))
}

/// A frame to send.
#[derive(Clone, Debug)]
pub struct Packet {
    bytes: [u8; Self::MOST],
    length: usize,
}

impl Packet {
    /// The longest is a write of 32 words, with a password, a bank, an address and a count.
    const MOST: usize = HEAD + 9 + 64 + 2;

    fn add(&mut self, bytes: &[u8]) {
        if let Some(place) = self.bytes.get_mut(self.length..self.length + bytes.len()) {
            place.copy_from_slice(bytes);
            self.length += bytes.len();
        }
    }

    pub fn bytes(&self) -> &[u8] {
        &self.bytes[..self.length]
    }
}

/// What a module can answer.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Answer {
    About(About, Label),
    /// A tag, and how strong it was in dBm.
    Seen {
        epc: Epc,
        strength: i8,
    },
    Read {
        epc: Epc,
        words: Words<64>,
    },
    /// It did what this command says, to a tag or to itself.
    Did(u8),
    Region(Region),
    Power(u16),
    Query(u16),
    Selected(Words<31>),
    Refused(Refusal),
}

/// Why a command came to nothing.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Refusal {
    /// The module does not know the command, or not with these values.
    Command,
    /// All of the channels were busy.
    Busy,
    /// Nothing answered the poll.
    NoTag,
    /// The tag did not take the password.
    Password,
    /// The tag did not answer. A tag that is not killed because of a wrong password says nothing either.
    Unanswered,
    /// There is no such address in the tag.
    Overrun,
    /// The bank is locked, or is only for reading.
    Locked,
    /// The tag gets too little power to write. It helps to hold it closer.
    Weak,
    /// The tag refuses, and does not say why.
    Tag(u8),
    Other(u8),
}

impl Refusal {
    const fn of(code: u8) -> Self {
        match code {
            0x17 => Self::Command,
            0x20 => Self::Busy,
            0x15 => Self::NoTag,
            0x16 => Self::Password,
            0x09 | 0x10 | 0x12 | 0x13 => Self::Unanswered,
            // For a read, a write, a lock and a kill. The rest is what the tag said, by the standard.
            0xA0..=0xDF => match code & 0x0F {
                0x3 => Self::Overrun,
                0x4 => Self::Locked,
                0xB => Self::Weak,
                code => Self::Tag(code),
            },
            code => Self::Other(code),
        }
    }
}

/// A few letters that a module has about itself. What does not fit is left out.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Label {
    letters: [u8; 32],
    length: usize,
}

impl Label {
    fn of(bytes: &[u8]) -> Self {
        let mut label = Self::default();
        for byte in bytes.iter().filter(|byte| matches!(byte, b' '..=b'~')) {
            if let Some(place) = label.letters.get_mut(label.length) {
                *place = *byte;
                label.length += 1;
            }
        }
        label
    }

    pub fn text(&self) -> &str {
        core::str::from_utf8(&self.letters[..self.length]).unwrap_or_default()
    }
}

/// The longest is the answer to a read of 64 words from a tag with the longest code.
const LONGEST: usize = HEAD + 3 + 62 + 128 + 2;

/// Finds the frames in what comes from a module.
#[derive(Clone, Debug)]
pub struct Frames {
    bytes: [u8; LONGEST],
    length: usize,
}

impl Default for Frames {
    fn default() -> Self {
        Self::new()
    }
}

impl Frames {
    pub const fn new() -> Self {
        Self { bytes: [0; LONGEST], length: 0 }
    }

    /// Takes the next byte, and gives the answer that it ends. What is no frame, or has the wrong sum, is passed over, and
    /// so is an answer that is not known.
    pub fn feed(&mut self, byte: u8) -> Option<Answer> {
        if let Some(place) = self.bytes.get_mut(self.length) {
            *place = byte;
            self.length += 1;
        }
        // One byte can end a frame that begins inside of something that only looked like one.
        while self.length > 0 {
            let whole = match self.bytes[..self.length] {
                [START] | [START, _] | [START, _, _] | [START, _, _, _] => return None,
                [START, _, _, high, low, ..] => HEAD + usize::from(u16::from_be_bytes([high, low])) + 2,
                _ => 0,
            };
            if whole > LONGEST || whole == 0 {
                self.skip(1);
                continue;
            }
            let frame = self.bytes[..self.length].get(..whole)?;
            let (body, tail) = frame.split_at(whole - 2);
            if tail != [sum(&body[1..]), END] {
                self.skip(1);
                continue;
            }
            // The answers are from the module, which sends a 1, or a 2 for what it says by itself.
            let answer = if body[1] == 0 { None } else { answer(body[2], &body[HEAD..]) };
            self.skip(whole);
            if answer.is_some() {
                return answer;
            }
        }
        None
    }

    fn skip(&mut self, count: usize) {
        self.bytes.copy_within(count..self.length, 0);
        self.length -= count;
    }
}

fn answer(command: u8, values: &[u8]) -> Option<Answer> {
    let number = || values.first_chunk().map(|bytes| u16::from_be_bytes(*bytes));
    Some(match command {
        0xFF => Answer::Refused(Refusal::of(*values.first()?)),
        0x03 => {
            let (kind, letters) = values.split_first()?;
            let about = About::ALL.into_iter().find(|about| *about as u8 == *kind)?;
            Answer::About(about, Label::of(letters))
        }
        0x08 => {
            let region = Region::ALL.into_iter().find(|region| values == [code_of(*region)])?;
            Answer::Region(region)
        }
        0x0B => Answer::Selected(Words::of(values.get(7..)?)?),
        0x0D => Answer::Query(number()?),
        0xB7 => Answer::Power(number()?),
        0x22 | 0x27 => {
            let (strength, rest) = values.split_first()?;
            let (body, crc) = rest.split_last_chunk()?;
            let (epc, rest) = epc(body)?;
            let is_whole = rest.is_empty() && epc.crc() == u16::from_be_bytes(*crc);
            is_whole.then_some(Answer::Seen { epc, strength: strength.cast_signed() })?
        }
        0x39 => {
            // The length of the control and the code comes first.
            let (length, rest) = values.split_first()?;
            let (head, data) = rest.split_at_checked(usize::from(*length))?;
            let (epc, rest) = epc(head)?;
            Answer::Read { epc: rest.is_empty().then_some(epc)?, words: Words::of(data)? }
        }
        // The last byte says whether it went well.
        command => match values.last()? {
            0 => Answer::Did(command),
            code => Answer::Refused(Refusal::Other(*code)),
        },
    })
}

/// The code of a tag, and what comes after it.
fn epc(bytes: &[u8]) -> Option<(Epc, &[u8])> {
    let (control, rest) = bytes.split_first_chunk()?;
    let control = Control(u16::from_be_bytes(*control));
    let (code, rest) = rest.split_at_checked(control.words() * 2)?;
    Some((Epc::new(control, Words::of(code)?), rest))
}
