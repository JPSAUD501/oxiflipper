// SPDX-License-Identifier: GPL-3.0-only

use core::fmt::{self, Display, Write};

use crate::Payload;

/// Words on a card, letter by letter. A byte that is no letter is [`char::REPLACEMENT_CHARACTER`].
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Text<'m> {
    /// Links have the start that most of them have as a number.
    prefix: &'static str,
    payload: Payload<'m>,
    coding: Coding,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Coding {
    Utf8,
    Utf16 {
        is_little: bool,
    },
    /// Of a contact: it ends with the line, and goes on when the next one starts with a space.
    Line,
}

impl<'m> Text<'m> {
    pub(crate) fn utf_8(payload: Payload<'m>) -> Self {
        Self { prefix: "", payload, coding: Coding::Utf8 }
    }

    pub(crate) fn after(prefix: &'static str, payload: Payload<'m>) -> Self {
        Self { prefix, payload, coding: Coding::Utf8 }
    }

    pub(crate) fn line(payload: Payload<'m>) -> Self {
        Self { prefix: "", payload, coding: Coding::Line }
    }

    /// The first two bytes can say which half of a letter comes first. The higher one does when they do not.
    pub(crate) fn utf_16(payload: Payload<'m>) -> Self {
        let mut rest = payload;
        let (payload, is_little) = match rest.take_bytes() {
            Some([0xFF, 0xFE]) => (rest, true),
            Some([0xFE, 0xFF]) => (rest, false),
            _ => (payload, false),
        };
        Self { prefix: "", payload, coding: Coding::Utf16 { is_little } }
    }

    pub fn letters(&self) -> impl Iterator<Item = char> + use<'m> {
        let Self { prefix, mut payload, coding } = *self;
        prefix.chars().chain(core::iter::from_fn(move || match coding {
            Coding::Utf8 => utf_8(&mut payload),
            Coding::Utf16 { is_little } => utf_16(&mut payload, is_little),
            Coding::Line => {
                payload = unfolded(payload)?;
                match utf_8(&mut payload)? {
                    '\\' => Some(match utf_8(&mut payload)? {
                        'n' | 'N' => '\n',
                        letter => letter,
                    }),
                    letter => Some(letter),
                }
            }
        }))
    }

    pub fn is_empty(&self) -> bool {
        self.letters().next().is_none()
    }

    pub(crate) fn starts_with(&self, start: &str) -> bool {
        let mut letters = self.letters();
        start.chars().all(|wanted| letters.next().is_some_and(|letter| letter.eq_ignore_ascii_case(&wanted)))
    }
}

impl Display for Text<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.letters().try_for_each(|letter| f.write_char(letter))
    }
}

/// What is left of a line, without the ends of a line that do not count in front of it. None is when it is over.
fn unfolded(line: Payload<'_>) -> Option<Payload<'_>> {
    let mut line = line;
    loop {
        let mut ahead = line;
        let end = match ahead.next()? {
            b'\r' => ahead.next()?,
            other => other,
        };
        if end != b'\n' {
            return Some(line);
        }
        if !matches!(ahead.next()?, b' ' | b'\t') {
            return None;
        }
        line = ahead;
    }
}

fn utf_8(bytes: &mut Payload<'_>) -> Option<char> {
    let first = bytes.next()?;
    let length = match first {
        0xC2..=0xDF => 2,
        0xE0..=0xEF => 3,
        0xF0..=0xF4 => 4,
        _ => 1,
    };
    let mut letter = [first, 0, 0, 0];
    let mut ahead = *bytes;
    letter[1..length].iter_mut().zip(&mut ahead).for_each(|(place, byte)| *place = byte);
    match core::str::from_utf8(&letter[..length]).ok().and_then(|text| text.chars().next()) {
        Some(letter) => {
            *bytes = ahead;
            Some(letter)
        }
        None => Some(char::REPLACEMENT_CHARACTER),
    }
}

fn utf_16(bytes: &mut Payload<'_>, is_little: bool) -> Option<char> {
    let unit = |bytes: &mut Payload<'_>| {
        let pair = bytes.take_bytes()?;
        Some(if is_little { u16::from_le_bytes(pair) } else { u16::from_be_bytes(pair) })
    };
    let first = unit(bytes)?;
    let mut ahead = *bytes;
    let second = if matches!(first, 0xD800..=0xDBFF) { unit(&mut ahead) } else { None };
    let letter = char::decode_utf16([Some(first), second].into_iter().flatten()).next()?;
    if letter.is_ok() && second.is_some() {
        *bytes = ahead;
    }
    Some(letter.unwrap_or(char::REPLACEMENT_CHARACTER))
}
