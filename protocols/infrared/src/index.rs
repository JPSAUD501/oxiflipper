// SPDX-License-Identifier: GPL-3.0-only

//! What is in a library, in a file beside it, so that nobody has to read all of the library to find something in it.
//!
//! The file has a head, then each name of the library, then where the signals of the first name are, those of the second,
//! and so on, and at last the codes in order, with the name that each one has. Every record has a fixed size, so any of
//! them is found without the others. The numbers have their lowest byte first.

use crate::{Message, Protocol};

const MARK: [u8; 4] = *b"OXIR";
/// Another one for each change of what follows, or of the order of [`Protocol::ALL`].
const VERSION: u8 = 1;

/// The head, which says how much there is of everything.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Index {
    /// How large the library is. If it is not, this is the index of something else.
    pub library: u32,
    pub names: u8,
    pub spots: u32,
    pub codes: u32,
}

/// A name of a library, and which of the [`Spot`]s are its signals.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Group {
    name: [u8; Group::NAME],
    pub first: u32,
    pub count: u32,
}

/// Where a signal is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Spot {
    /// The line of its name.
    pub place: oxiflipper_files::Place,
    /// Where the comment starts that says which device it is of. 0 when there is none.
    pub model: u32,
    /// How often it is there, one after the other. All of them are one signal, that goes out as often.
    pub times: u8,
}

/// The name that a code has in the library.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Code {
    pub message: Message,
    /// The place of its [`Group`].
    pub name: u8,
}

impl Index {
    /// What the name of the library has after it.
    pub const TYPE: &str = ".index";
    pub const SIZE: usize = 20;

    pub fn to_bytes(self) -> [u8; Self::SIZE] {
        let mut bytes = [0; Self::SIZE];
        bytes[..4].copy_from_slice(&MARK);
        (bytes[4], bytes[5]) = (VERSION, self.names);
        bytes[8..12].copy_from_slice(&self.library.to_le_bytes());
        bytes[12..16].copy_from_slice(&self.spots.to_le_bytes());
        bytes[16..].copy_from_slice(&self.codes.to_le_bytes());
        bytes
    }

    /// None when it is of something else, or of another version.
    pub fn of(bytes: &[u8; Self::SIZE]) -> Option<Self> {
        (bytes[..4] == MARK && bytes[4] == VERSION).then(|| Self {
            library: number(bytes, 8),
            names: bytes[5],
            spots: number(bytes, 12),
            codes: number(bytes, 16),
        })
    }

    pub fn name_at(&self, at: u32) -> u64 {
        Self::SIZE as u64 + u64::from(at) * Group::SIZE as u64
    }

    pub fn spot_at(&self, at: u32) -> u64 {
        self.name_at(self.names.into()) + u64::from(at) * Spot::SIZE as u64
    }

    pub fn code_at(&self, at: u32) -> u64 {
        self.spot_at(self.spots) + u64::from(at) * Code::SIZE as u64
    }

    /// How large the whole file is.
    pub fn end(&self) -> u64 {
        self.code_at(self.codes)
    }
}

impl Group {
    /// How long a name can be.
    pub const NAME: usize = 24;
    pub const SIZE: usize = Self::NAME + 8;

    /// None when the name is too long.
    pub fn new(name: &str, first: u32, count: u32) -> Option<Self> {
        let mut bytes = [0; Self::NAME];
        bytes.get_mut(..name.len())?.copy_from_slice(name.as_bytes());
        Some(Self { name: bytes, first, count })
    }

    pub fn name(&self) -> &str {
        let end = self.name.iter().position(|byte| *byte == 0).unwrap_or(Self::NAME);
        str::from_utf8(&self.name[..end]).unwrap_or_default()
    }

    pub fn to_bytes(self) -> [u8; Self::SIZE] {
        let mut bytes = [0; Self::SIZE];
        bytes[..Self::NAME].copy_from_slice(&self.name);
        bytes[Self::NAME..Self::NAME + 4].copy_from_slice(&self.first.to_le_bytes());
        bytes[Self::NAME + 4..].copy_from_slice(&self.count.to_le_bytes());
        bytes
    }

    pub fn of(bytes: &[u8; Self::SIZE]) -> Self {
        let mut name = [0; Self::NAME];
        name.copy_from_slice(&bytes[..Self::NAME]);
        Self { name, first: number(bytes, Self::NAME), count: number(bytes, Self::NAME + 4) }
    }
}

impl Spot {
    pub const SIZE: usize = 13;

    pub fn to_bytes(self) -> [u8; Self::SIZE] {
        let mut bytes = [0; Self::SIZE];
        bytes[..4].copy_from_slice(&self.place.offset.to_le_bytes());
        bytes[4..8].copy_from_slice(&self.place.line.to_le_bytes());
        bytes[8..12].copy_from_slice(&self.model.to_le_bytes());
        bytes[12] = self.times;
        bytes
    }

    pub fn of(bytes: &[u8; Self::SIZE]) -> Self {
        let place = oxiflipper_files::Place { offset: number(bytes, 0), line: number(bytes, 4) };
        Self { place, model: number(bytes, 8), times: bytes[12] }
    }
}

impl Code {
    pub const SIZE: usize = 10;

    /// Those of a file are in the order of this.
    pub fn order(message: &Message) -> (u8, u32, u32) {
        (message.protocol() as u8, message.address(), message.command())
    }

    pub fn to_bytes(self) -> [u8; Self::SIZE] {
        let mut bytes = [0; Self::SIZE];
        (bytes[0], bytes[1]) = (self.message.protocol() as u8, self.name);
        bytes[2..6].copy_from_slice(&self.message.address().to_le_bytes());
        bytes[6..].copy_from_slice(&self.message.command().to_le_bytes());
        bytes
    }

    pub fn of(bytes: &[u8; Self::SIZE]) -> Option<Self> {
        let protocol = *Protocol::ALL.get(usize::from(bytes[0]))?;
        let message = Message::new(protocol, number(bytes, 2), number(bytes, 6))?;
        Some(Self { message, name: bytes[1] })
    }
}

fn number(bytes: &[u8], at: usize) -> u32 {
    let mut number = [0; 4];
    number.iter_mut().zip(bytes.iter().skip(at)).for_each(|(place, byte)| *place = *byte);
    u32::from_le_bytes(number)
}
