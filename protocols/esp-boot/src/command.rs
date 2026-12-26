// SPDX-License-Identifier: GPL-3.0-only

use crate::slip;

/// How much of the flash [`Command::ReadFlash`] gives. It has to start where this ends.
pub(crate) const PIECE: u32 = 64;

/// What the ROM can be told, as far as it takes to write a flash.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Command<'a> {
    /// From this the ROM finds the speed of the line. It answers eight times.
    Sync,
    /// Which chip it is and what of it was locked. The older ones do not know it.
    Security,
    ReadRegister(u32),
    WriteRegister {
        address: u32,
        value: u32,
    },
    /// Which pins the flash is on. 0 is the ones of the chip.
    Attach(u32),
    /// How many bytes the flash has.
    Parameters(u32),
    /// Erases, and gets ready for so many blocks.
    Begin {
        address: u32,
        erased: u32,
        blocks: u32,
        block: u32,
        has_encryption: bool,
    },
    Data {
        number: u32,
        bytes: &'a [u8],
    },
    End {
        is_staying: bool,
    },
    ReadFlash(u32),
    Speed(u32),
    /// The MD5 of what is in the flash.
    Digest {
        address: u32,
        length: u32,
    },
}

const fn word(value: u32) -> [u8; 4] {
    value.to_le_bytes()
}

impl<'a> Command<'a> {
    pub const fn code(&self) -> u8 {
        match self {
            Self::Begin { .. } => 0x02,
            Self::Data { .. } => 0x03,
            Self::End { .. } => 0x04,
            Self::Sync => 0x08,
            Self::WriteRegister { .. } => 0x09,
            Self::ReadRegister(_) => 0x0A,
            Self::Parameters(_) => 0x0B,
            Self::Attach(_) => 0x0D,
            Self::ReadFlash(_) => 0x0E,
            Self::Speed(_) => 0x0F,
            Self::Digest { .. } => 0x13,
            Self::Security => 0x14,
        }
    }

    /// How many bytes come back between the head and the status.
    pub(crate) const fn answer(&self) -> Length {
        match self {
            Self::ReadFlash(_) => Length::Exactly(PIECE as usize),
            // As text, in hexadecimal digits.
            Self::Digest { .. } => Length::Exactly(32),
            Self::Security => Length::Either(20, 12),
            _ => Length::Exactly(0),
        }
    }

    pub(crate) const fn answers(&self) -> u8 {
        if matches!(self, Self::Sync) { 8 } else { 1 }
    }

    /// As it goes over the line.
    pub fn packet(self) -> Packet<'a> {
        let mut head = Head { bytes: [0; HEAD], length: 8 };
        let mut body: &[u8] = &[];
        let mut sum = 0;
        match self {
            Self::Sync => {
                head.add(&[0x07, 0x07, 0x12, 0x20]);
                head.add(&[0x55; 32]);
            }
            Self::Security => {}
            Self::ReadRegister(address) => head.add(&word(address)),
            // All of its bits, and no pause after it.
            Self::WriteRegister { address, value } => head.words([address, value, u32::MAX, 0]),
            Self::Attach(pins) => head.words([pins, 0]),
            // Its number, then how big it, a block, a sector and a page are, and the bits of its status.
            Self::Parameters(size) => head.words([0, size, 64 * 1024, crate::chip::SECTOR, 256, 0xFFFF]),
            Self::Begin { address, erased, blocks, block, has_encryption } => {
                head.words([erased, blocks, block, address]);
                if has_encryption {
                    head.add(&word(0));
                }
            }
            Self::Data { number, bytes } => {
                head.words([bytes.len() as u32, number, 0, 0]);
                body = bytes;
                sum = bytes.iter().fold(0xEF, |sum, byte| sum ^ u32::from(*byte));
            }
            Self::End { is_staying } => head.add(&word(is_staying.into())),
            Self::ReadFlash(address) => head.words([address, PIECE]),
            Self::Speed(speed) => head.words([speed, 0]),
            Self::Digest { address, length } => head.words([address, length, 0, 0]),
        }
        let length = (head.length - 8 + body.len()) as u16;
        head.bytes[1] = self.code();
        head.bytes[2..4].copy_from_slice(&length.to_le_bytes());
        head.bytes[4..8].copy_from_slice(&word(sum));
        Packet { head, body, at: 0, escaped: None }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Length {
    Exactly(usize),
    Either(usize, usize),
}

/// The longest is the one of [`Command::Sync`].
const HEAD: usize = 8 + 36;

#[derive(Clone, Debug)]
struct Head {
    bytes: [u8; HEAD],
    length: usize,
}

impl Head {
    fn add(&mut self, bytes: &[u8]) {
        if let Some(place) = self.bytes.get_mut(self.length..self.length + bytes.len()) {
            place.copy_from_slice(bytes);
            self.length += bytes.len();
        }
    }

    fn words<const COUNT: usize>(&mut self, words: [u32; COUNT]) {
        for value in words {
            self.add(&word(value));
        }
    }
}

/// The bytes to send for a command, one after the other.
#[derive(Clone, Debug)]
pub struct Packet<'a> {
    head: Head,
    body: &'a [u8],
    at: usize,
    escaped: Option<u8>,
}

impl Iterator for Packet<'_> {
    type Item = u8;

    fn next(&mut self) -> Option<u8> {
        if let Some(byte) = self.escaped.take() {
            return Some(byte);
        }
        let at = self.at;
        let length = self.head.length + self.body.len();
        if at > length + 1 {
            return None;
        }
        self.at += 1;
        if at == 0 || at > length {
            return Some(slip::END);
        }
        let at = at - 1;
        let head = &self.head.bytes[..self.head.length];
        let byte = head.get(at).or_else(|| self.body.get(at - head.len()))?;
        let (first, second) = slip::escape(*byte);
        self.escaped = second;
        Some(first)
    }
}

/// Why the ROM did not do what it was told.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Refusal {
    /// It does not know the command, or not with these values.
    Command,
    Failed,
    /// The block came with another sum.
    Sum,
    /// What it reads after writing is not what it wrote.
    Write,
    Read,
    /// It was asked for too much at once.
    Length,
    Other(u8),
}

impl Refusal {
    pub(crate) const fn of(code: u8) -> Self {
        match code {
            0x05 => Self::Command,
            0x06 => Self::Failed,
            0x07 => Self::Sum,
            0x08 => Self::Write,
            0x09 => Self::Read,
            0x0A => Self::Length,
            code => Self::Other(code),
        }
    }
}
