// SPDX-License-Identifier: GPL-3.0-only

use core::fmt;

/// A block of a Lite. Only the first 14 and [`Reg`](Self::Reg) are for data.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LiteBlock {
    /// From 0 to 13.
    Pad(u8),
    /// Two numbers that only go down.
    Reg,
    /// The challenge of a reader. It reads as zeros.
    Rc,
    /// The proof of the older chip.
    Mac,
    /// The number of the card, and 8 bytes for who gives it out.
    Id,
    /// What the card answers to a search.
    DId,
    /// The codes of its service and of its system.
    SerC,
    SysC,
    /// The version of the key, and the key, which reads as zeros.
    Ckv,
    Ck,
    /// What may be done with the others: [`Permissions`].
    Mc,
    /// How often it was written.
    Wcnt,
    /// The proof that says for which blocks it is.
    MacA,
    /// Whether a reader is logged in.
    State,
    CrcCheck,
}

/// What is known of a block that was asked for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Block<'a> {
    /// What the card said about it: zeros, or why it does not give it.
    pub status: [u8; 2],
    /// Zeros when the card did not give it.
    pub data: &'a [u8; 16],
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Access {
    Read,
    Write,
}

/// The memory configuration, which says what may be done with each block. A 1 in it can only be written once, or a 0.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Permissions(pub [u8; 16]);

const PADS: u8 = 14;

/// The others, in the order of a file.
const OTHERS: [LiteBlock; LiteBlock::COUNT - PADS as usize] = [
    LiteBlock::Reg,
    LiteBlock::Rc,
    LiteBlock::Mac,
    LiteBlock::Id,
    LiteBlock::DId,
    LiteBlock::SerC,
    LiteBlock::SysC,
    LiteBlock::Ckv,
    LiteBlock::Ck,
    LiteBlock::Mc,
    LiteBlock::Wcnt,
    LiteBlock::MacA,
    LiteBlock::State,
    LiteBlock::CrcCheck,
];

/// The bytes of the configuration.
const WRITABLE: usize = 0;
const SYSTEM_WRITABLE: usize = 2;
const HAS_NDEF: usize = 3;
const KEY_NEEDS_PROOF: usize = 5;
const READ_NEEDS_LOGIN: usize = 6;
const WRITE_NEEDS_LOGIN: usize = 8;
const WRITE_NEEDS_PROOF: usize = 10;
const STATE_NEEDS_PROOF: usize = 12;

impl LiteBlock {
    pub const COUNT: usize = 28;

    /// The blocks for data, and then the others.
    pub fn all() -> impl Iterator<Item = Self> {
        (0..Self::COUNT).filter_map(Self::at)
    }

    /// The one that has this place in a file.
    pub fn at(position: usize) -> Option<Self> {
        match position.checked_sub(PADS.into()) {
            None => Some(Self::Pad(position as u8)),
            Some(other) => OTHERS.get(other).copied(),
        }
    }

    /// Its place in a file, which has no gaps between the numbers.
    pub fn position(self) -> usize {
        match self {
            Self::Pad(at) => at.min(PADS - 1).into(),
            // They are in the order of the list.
            other => usize::from(PADS) + OTHERS.iter().position(|block| *block == other).unwrap_or_default(),
        }
    }

    /// The number that a reader asks for.
    pub const fn number(self) -> u8 {
        match self {
            Self::Pad(at) => at,
            Self::Reg => 0x0E,
            Self::Rc => 0x80,
            Self::Mac => 0x81,
            Self::Id => 0x82,
            Self::DId => 0x83,
            Self::SerC => 0x84,
            Self::SysC => 0x85,
            Self::Ckv => 0x86,
            Self::Ck => 0x87,
            Self::Mc => 0x88,
            Self::Wcnt => 0x90,
            Self::MacA => 0x91,
            Self::State => 0x92,
            Self::CrcCheck => 0xA0,
        }
    }

    pub fn with_number(number: u16) -> Option<Self> {
        Self::all().find(|block| u16::from(block.number()) == number)
    }

    /// Whether it is for data, whose permissions are given one by one. It is the bit of this block in them.
    fn bit(self) -> Option<u8> {
        matches!(self, Self::Pad(_) | Self::Reg).then_some(self.number())
    }
}

impl fmt::Display for LiteBlock {
    /// Its name in the manual of the card.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            Self::Pad(at) => return write!(f, "S_PAD{at}"),
            Self::Reg => "REG",
            Self::Rc => "RC",
            Self::Mac => "MAC",
            Self::Id => "ID",
            Self::DId => "D_ID",
            Self::SerC => "SER_C",
            Self::SysC => "SYS_C",
            Self::Ckv => "CKV",
            Self::Ck => "CK",
            Self::Mc => "MC",
            Self::Wcnt => "WCNT",
            Self::MacA => "MAC_A",
            Self::State => "STATE",
            Self::CrcCheck => "CRC_CHECK",
        };
        f.write_str(name)
    }
}

impl Block<'_> {
    pub fn is_read(&self) -> bool {
        self.status[0] == 0
    }
}

impl Permissions {
    fn has(&self, at: usize, bit: u8) -> bool {
        self.0[at + usize::from(bit / 8)] >> (bit % 8) & 1 != 0
    }

    /// Whether the key and the numbers of the card can still be changed.
    pub fn is_system_writable(&self) -> bool {
        self.0[SYSTEM_WRITABLE] == 0xFF
    }

    /// Whether the card also answers to those who look for an NDEF message.
    pub fn has_ndef(&self) -> bool {
        self.0[HAS_NDEF] == 1
    }

    pub fn is_writable(&self, block: LiteBlock) -> bool {
        match block {
            LiteBlock::Pad(_) | LiteBlock::Reg => block.bit().is_some_and(|bit| self.has(WRITABLE, bit)),
            LiteBlock::Id | LiteBlock::SerC => self.is_system_writable(),
            // Whoever proves to know the old key can still change it when the rest is closed.
            LiteBlock::Ckv | LiteBlock::Ck => self.is_system_writable() || self.needs_proof(block),
            LiteBlock::Rc | LiteBlock::Mc | LiteBlock::MacA | LiteBlock::State => true,
            LiteBlock::Mac | LiteBlock::DId | LiteBlock::SysC | LiteBlock::Wcnt | LiteBlock::CrcCheck => false,
        }
    }

    /// Whether a reader has to be logged in for this.
    pub fn needs_login(&self, block: LiteBlock, access: Access) -> bool {
        let at = match access {
            Access::Read => READ_NEEDS_LOGIN,
            Access::Write => WRITE_NEEDS_LOGIN,
        };
        block.bit().is_some_and(|bit| self.has(at, bit))
    }

    /// Whether a reader has to prove that it is the one who writes.
    pub fn needs_proof(&self, block: LiteBlock) -> bool {
        match block {
            LiteBlock::Pad(_) | LiteBlock::Reg => block.bit().is_some_and(|bit| self.has(WRITE_NEEDS_PROOF, bit)),
            LiteBlock::Ck | LiteBlock::Ckv => self.has(KEY_NEEDS_PROOF, 0),
            LiteBlock::State => self.has(STATE_NEEDS_PROOF, 0),
            _ => false,
        }
    }

    /// What it is after a reader wrote this into it, while these permissions are the ones that count. What was taken away
    /// can be given back as long as the field is on, and never after that.
    pub(crate) fn written(&self, new: &[u8; 16]) -> [u8; 16] {
        let is_system_open = self.is_system_writable();
        // The last bit of the first two bytes is for these very bytes.
        let is_open = self.has(WRITABLE, 15);
        core::array::from_fn(|at| {
            let (old, new) = (self.0[at], new[at]);
            match at {
                WRITABLE..SYSTEM_WRITABLE if is_open => old & new,
                SYSTEM_WRITABLE..READ_NEEDS_LOGIN if is_system_open => new,
                READ_NEEDS_LOGIN..=STATE_NEEDS_PROOF if is_open => old | new,
                13.. => 0,
                _ => old,
            }
        })
    }
}
