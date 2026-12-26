// SPDX-License-Identifier: GPL-3.0-only

//! ISO 7816-4 from the side of the card: the command that came, and the answer.

use crate::Commands;

/// What the computer wants from the card, whole.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Command<'a> {
    pub class: u8,
    pub instruction: u8,
    pub parameters: [u8; 2],
    pub data: &'a [u8],
    /// The most that may come back, from 1 to 65,536. None is when nothing but the status is expected. By T=0 it is also
    /// None when the computer sent data and wants some back: what the card gives then waits until it is fetched.
    pub expects: Option<u32>,
}

impl<'a> Command<'a> {
    /// All of it, as a program sends one: with lengths of one byte where they are enough.
    pub fn bytes(&self) -> impl Iterator<Item = u8> + use<'a> {
        let is_long = self.data.len() > 255 || self.expects.is_some_and(|expects| expects > 256);
        let head = [self.class, self.instruction, self.parameters[0], self.parameters[1]];
        // The highest number does not fit, and is a zero.
        let number = move |number: u32| number.to_be_bytes().into_iter().skip(if is_long { 2 } else { 3 });
        // The first zero says that the numbers are long, and there is one of them.
        let mark = is_long.then_some(0);
        let length = (!self.data.is_empty()).then(|| number(self.data.len() as u32)).into_iter().flatten();
        let expects = self.expects.map(number).into_iter().flatten();
        head.into_iter().chain(mark).chain(length).chain(self.data.iter().copied()).chain(expects)
    }
}

/// The two bytes at the end of an answer.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Status(pub u16);

impl Status {
    pub const DONE: Self = Self(0x9000);
    pub const WRONG_LENGTH: Self = Self(0x6700);
    /// The last command of a chain was expected.
    pub const CHAIN_NOT_OVER: Self = Self(0x6883);
    /// Something is wrong with the parameters, and nothing more is said.
    pub const WRONG_PARAMETERS: Self = Self(0x6A00);
    pub const NOT_FOUND: Self = Self(0x6A82);
    /// The command does not have these parameters.
    pub const NO_SUCH_PARAMETERS: Self = Self(0x6A86);
    /// The answer has another length than the one that was asked for.
    pub const WRONG_EXPECTED_LENGTH: Self = Self(0x6C00);
    pub const NO_SUCH_COMMAND: Self = Self(0x6D00);
    pub const NO_SUCH_CLASS: Self = Self(0x6E00);
    /// Something went wrong inside the card.
    pub const BROKEN: Self = Self(0x6F00);

    /// So many bytes wait for GET RESPONSE. 256 of them or more are a zero.
    pub(crate) fn more(waiting: usize) -> Self {
        Self(0x6100 | (waiting.min(256) & 0xFF) as u16)
    }
}

/// The room for the data of an answer.
pub struct Reply<'r> {
    room: &'r mut [u8],
    length: usize,
}

/// It did not fit, and nothing of it was taken.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Full;

impl<'r> Reply<'r> {
    pub(crate) const fn new(room: &'r mut [u8]) -> Self {
        Self { room, length: 0 }
    }

    pub fn push(&mut self, bytes: &[u8]) -> Result<(), Full> {
        let place = self.room.get_mut(self.length..).and_then(|rest| rest.get_mut(..bytes.len())).ok_or(Full)?;
        place.copy_from_slice(bytes);
        self.length += bytes.len();
        Ok(())
    }

    pub(crate) const fn length(&self) -> usize {
        self.length
    }
}

/// A command whose data is somewhere else: from the byte `from` on.
#[derive(Clone, Copy)]
pub(crate) struct Outline {
    pub class: u8,
    pub instruction: u8,
    pub parameters: [u8; 2],
    pub from: usize,
    pub length: usize,
    pub expects: Option<u32>,
}

impl Outline {
    /// None is when the lengths in it do not add up, or when it is a long one and those are not taken.
    pub fn read(bytes: &[u8], commands: Commands) -> Option<Self> {
        let (&[class, instruction, first, second], body) = bytes.split_first_chunk::<4>()?;
        let is_long = commands == Commands::Long;
        // Where the data begins, or 0 when there is none, and then how much the computer wants back.
        let (from, length, rest) = match *body {
            [] | [_] => (0, 0, body),
            [0, _, _] if is_long => (0, 0, body),
            [0, high, low, ref rest @ ..] if is_long => (7, usize::from(u16::from_be_bytes([high, low])), rest),
            [length, ref rest @ ..] => (5, usize::from(length), rest),
        };
        // Data that is announced has at least a byte.
        if from > 0 && length == 0 {
            return None;
        }
        // The highest number that there is does not fit, and is a zero.
        let expects = match (from, rest.get(length..)?) {
            (_, []) => None,
            (0 | 5, &[low]) => Some(if low == 0 { 256 } else { u32::from(low) }),
            (0, &[0, high, low]) | (7, &[high, low]) => {
                let most = u16::from_be_bytes([high, low]);
                Some(if most == 0 { 65_536 } else { u32::from(most) })
            }
            _ => return None,
        };
        Some(Self { class, instruction, parameters: [first, second], from, length, expects })
    }

    pub fn of<'a>(&self, room: &'a [u8]) -> Command<'a> {
        Command {
            class: self.class,
            instruction: self.instruction,
            parameters: self.parameters,
            data: room.get(self.from..self.from + self.length).unwrap_or_default(),
            expects: self.expects,
        }
    }
}
