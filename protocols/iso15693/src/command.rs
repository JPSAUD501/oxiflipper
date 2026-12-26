// SPDX-License-Identifier: GPL-3.0-only

//! The words of the standard that a reader and a tag share.

use oxiflipper_nfc::{Cycles, Frame};

use crate::ANSWER;

/// Every question asks for the fast bit rate.
pub(crate) const FAST: u8 = 0x02;
/// The question looks for tags, and has the meaning of the upper four bits from another table.
pub(crate) const SEARCHES: u8 = 0x04;
/// The question is of a later version of the standard.
pub(crate) const EXTENDED: u8 = 0x08;
/// In a question to one tag: only for the one that was selected.
pub(crate) const SELECTED: u8 = 0x10;
/// In a search: only for tags of an application.
pub(crate) const HAS_AFI: u8 = 0x10;
/// In a question to one tag: with its UID.
pub(crate) const ADDRESSED: u8 = 0x20;
/// In a search: all answer at once, and not in 16 slots.
pub(crate) const ONE_SLOT: u8 = 0x20;
/// What it means depends on the command.
pub(crate) const OPTION: u8 = 0x40;

pub(crate) const INVENTORY: u8 = 0x01;
pub(crate) const STAY_QUIET: u8 = 0x02;
pub(crate) const READ: u8 = 0x20;
pub(crate) const WRITE: u8 = 0x21;
pub(crate) const LOCK: u8 = 0x22;
pub(crate) const READ_MANY: u8 = 0x23;
pub(crate) const WRITE_MANY: u8 = 0x24;
pub(crate) const SELECT: u8 = 0x25;
pub(crate) const RESET_TO_READY: u8 = 0x26;
pub(crate) const WRITE_AFI: u8 = 0x27;
pub(crate) const LOCK_AFI: u8 = 0x28;
pub(crate) const WRITE_DSFID: u8 = 0x29;
pub(crate) const LOCK_DSFID: u8 = 0x2A;
pub(crate) const INFO: u8 = 0x2B;
pub(crate) const SECURITY: u8 = 0x2C;
/// With this bit, a command has block numbers of two bytes. The commands are in the datasheet of the ST25DV.
pub(crate) const LONG: u8 = 0x10;
/// From here on, the maker of the chip comes after the command.
pub(crate) const CUSTOM: u8 = 0xA0;

pub(crate) const HAS_DSFID: u8 = 0x01;
pub(crate) const HAS_APPLICATION: u8 = 0x02;
pub(crate) const HAS_MEMORY: u8 = 0x04;
pub(crate) const HAS_IC: u8 = 0x08;
/// The answer to the long question says with it that blocks have numbers of two bytes.
pub(crate) const HAS_LONG_NUMBERS: u8 = 0x10;

/// How long a tag may take to write. The standard gives it 20 ms.
pub const WRITTEN: Cycles = Cycles::millis(20).plus(ANSWER);

/// Why a tag does not do what it was asked.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Refusal {
    NotSupported,
    /// The question makes no sense to it.
    Malformed,
    NoSuchOption,
    /// It does not say why.
    Unknown,
    NoSuchBlock,
    AlreadyLocked,
    Locked,
    NotWritten,
    NotLocked,
    /// A reason of its maker.
    Other(u8),
}

impl Refusal {
    pub const fn new(code: u8) -> Self {
        match code {
            0x01 => Self::NotSupported,
            0x02 => Self::Malformed,
            0x03 => Self::NoSuchOption,
            0x0F => Self::Unknown,
            0x10 => Self::NoSuchBlock,
            0x11 => Self::AlreadyLocked,
            0x12 => Self::Locked,
            0x13 => Self::NotWritten,
            0x14 => Self::NotLocked,
            _ => Self::Other(code),
        }
    }

    pub const fn code(self) -> u8 {
        match self {
            Self::NotSupported => 0x01,
            Self::Malformed => 0x02,
            Self::NoSuchOption => 0x03,
            Self::Unknown => 0x0F,
            Self::NoSuchBlock => 0x10,
            Self::AlreadyLocked => 0x11,
            Self::Locked => 0x12,
            Self::NotWritten => 0x13,
            Self::NotLocked => 0x14,
            Self::Other(code) => code,
        }
    }
}

/// Starts a question to this tag alone. What the command needs comes after it. A command of a maker has its number.
pub fn ask(question: &mut Frame, uid: [u8; 8], command: u8, maker: Option<u8>) {
    ask_with(question, uid, command, maker, false);
}

pub(crate) fn ask_with(question: &mut Frame, uid: [u8; 8], command: u8, maker: Option<u8>, has_option: bool) {
    question.push(FAST | ADDRESSED | if has_option { OPTION } else { 0 });
    question.push(command);
    if let Some(maker) = maker {
        question.push(maker);
    }
    extend_uid(question, uid);
}

/// Starts a question about a block. Only a number that does not fit in one byte needs the longer command.
pub(crate) fn ask_block(question: &mut Frame, uid: [u8; 8], command: u8, at: u16, has_option: bool) {
    match u8::try_from(at) {
        Ok(at) => {
            ask_with(question, uid, command, None, has_option);
            question.push(at);
        }
        Err(_) => {
            ask_with(question, uid, command | LONG, None, has_option);
            question.extend(&at.to_le_bytes());
        }
    }
}

/// What an answer says after its first byte. None is when it is none.
pub fn answered(answer: &[u8]) -> Option<Result<&[u8], Refusal>> {
    match answer {
        [flags, code, ..] if flags & 0x01 != 0 => Some(Err(Refusal::new(*code))),
        [flags, rest @ ..] if flags & 0x01 == 0 => Some(Ok(rest)),
        _ => None,
    }
}

/// On the air, the last byte of a UID comes first.
pub(crate) fn extend_uid(frame: &mut Frame, uid: [u8; 8]) {
    frame.extend(&u64::from_be_bytes(uid).to_le_bytes());
}
