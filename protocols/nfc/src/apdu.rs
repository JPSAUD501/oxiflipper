// SPDX-License-Identifier: GPL-3.0-only

//! ISO7816-4: how the commands and answers of cards with files look, inside the messages of [`blocks`](crate::blocks).

use crate::blocks::Message;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Command<'a> {
    pub class: u8,
    pub instruction: u8,
    pub parameters: [u8; 2],
    pub data: &'a [u8],
    /// The most that may come back, from 1 to 65536. None is when nothing does but the status.
    pub expects: Option<u32>,
}

/// The two bytes at the end of an answer.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Status(pub u16);

impl Status {
    pub const DONE: Self = Self(0x9000);
    pub const WRONG_LENGTH: Self = Self(0x6700);
    pub const NOT_FOUND: Self = Self(0x6A82);
    pub const WRONG_PLACE: Self = Self(0x6B00);
    pub const NO_SUCH_COMMAND: Self = Self(0x6D00);

    /// Ends an answer of a card.
    pub fn end(self, answer: &mut Message) {
        answer.extend(&self.0.to_be_bytes());
    }
}

/// What a card answered, and how it went.
pub fn answer(message: &[u8]) -> Option<(&[u8], Status)> {
    let (data, status) = message.split_last_chunk::<2>()?;
    Some((data, Status(u16::from_be_bytes(*status))))
}

impl<'a> Command<'a> {
    /// SELECT, by the name of an application.
    pub const fn select(name: &'a [u8]) -> Self {
        Self { class: 0x00, instruction: 0xA4, parameters: [0x04, 0x00], data: name, expects: Some(256) }
    }

    pub fn write(&self, message: &mut Message) {
        let is_long = self.data.len() > 255 || self.expects.is_some_and(|most| most > 256);
        let [first, second] = self.parameters;
        message.extend(&[self.class, self.instruction, first, second]);
        // A zero in front of the first length says that both have two bytes.
        if is_long {
            message.push(0);
        }
        if !self.data.is_empty() {
            write_length(message, self.data.len() as u32, is_long);
            message.extend(self.data);
        }
        if let Some(most) = self.expects {
            write_length(message, most, is_long);
        }
    }

    /// What a reader sent. None is when its lengths do not add up.
    pub fn read(message: &'a [u8]) -> Option<Self> {
        let (&[class, instruction, first, second], body) = message.split_first_chunk::<4>()?;
        let (data, rest, is_long) = match *body {
            [] | [_] => (&[][..], body, false),
            [0, _, _] => (&[][..], &body[1..], true),
            [0, high, low, ref rest @ ..] => {
                let (data, rest) = rest.split_at_checked(usize::from(u16::from_be_bytes([high, low])))?;
                (data, rest, true)
            }
            [length, ref rest @ ..] => {
                let (data, rest) = rest.split_at_checked(usize::from(length))?;
                (data, rest, false)
            }
        };
        // The highest number that there is does not fit, and is a zero.
        let expects = match (rest, is_long) {
            ([], _) => None,
            ([0], false) => Some(256),
            ([0, 0], true) => Some(65536),
            ([low], false) => Some(u32::from(*low)),
            ([high, low], true) => Some(u32::from(u16::from_be_bytes([*high, *low]))),
            _ => return None,
        };
        Some(Self { class, instruction, parameters: [first, second], data, expects })
    }
}

fn write_length(message: &mut Message, length: u32, is_long: bool) {
    let [.., high, low] = length.to_be_bytes();
    if is_long {
        message.push(high);
    }
    message.push(low);
}
