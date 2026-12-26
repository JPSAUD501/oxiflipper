// SPDX-License-Identifier: GPL-3.0-only

//! The `.qrcode` file of Momentum's app.

use oxiflipper_files::{Data, Fault as Wrong, Header, Kind, Line as FileLine, header};
use oxiflipper_kit::{Fault, Files, Over, Trouble, read_lines, save_lines};
use oxiflipper_qr::{Level, Mode};

use crate::shape::Wish;

pub const ENDS: &str = ".qrcode";
const KINDS: &[Kind<()>] = &[Kind { name: "QRCode", versions: 0..=1, kind: () }];
/// As many digits as the largest code has room for, and nothing takes less room than a digit.
const LONGEST: usize = 772;

/// The text in a code. In a file it may be any bytes: a program on a computer may have written it in Latin-1, and the
/// code has them as they are.
#[derive(Clone)]
pub struct Text {
    bytes: [u8; LONGEST],
    length: usize,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Problem {
    File(Fault),
    /// No code here has room for the text.
    TooLong,
}

impl Text {
    pub const EMPTY: Self = Self { bytes: [0; LONGEST], length: 0 };

    pub fn new(text: &str) -> Result<Self, Problem> {
        let mut new = Self::EMPTY;
        new.push(text.as_bytes())?;
        Ok(new)
    }

    fn push(&mut self, text: &[u8]) -> Result<(), Problem> {
        let end = self.length + text.len();
        self.bytes.get_mut(self.length..end).ok_or(Problem::TooLong)?.copy_from_slice(text);
        self.length = end;
        Ok(())
    }

    pub fn bytes(&self) -> &[u8] {
        &self.bytes[..self.length]
    }

    pub fn as_str(&self) -> &str {
        str::from_utf8(self.bytes()).unwrap_or_default()
    }
}

pub fn read(files: &mut dyn Files, name: &str) -> Result<(Text, Wish), Problem> {
    let mut start = Header::new(KINDS);
    let mut version = 0;
    // Momentum's app takes the first of each, whatever it says, and never sees another one.
    let (mut mode, mut size, mut level) = (None, None, None);
    let mut text: Option<Result<Text, Problem>> = None;
    let mut last_line = 0;
    // The longest line that can be right, with its key.
    let result = read_lines::<{ LONGEST + 64 }>(files, name, |part| {
        last_line = part.place.line;
        if let Some(((), found)) = start.read(&part)? {
            version = found;
        }
        let Some(field) = part.field.filter(|_| start.missing().is_none()) else { return Ok(()) };
        // One letter says it, as Momentum's app writes and reads it. Whatever else is there is not a wish.
        let letter = field.value.beginning().trim().as_bytes().first().map(u8::to_ascii_uppercase);
        match field.key {
            "QRMode" if version >= 1 => {
                mode.get_or_insert(match letter {
                    Some(b'N') => Some(Mode::Numbers),
                    Some(b'A') => Some(Mode::Capitals),
                    Some(b'B') => Some(Mode::Bytes),
                    _ => None,
                });
            }
            "QRVersion" if version >= 1 => {
                size.get_or_insert(field.value.beginning().trim().parse().ok());
            }
            "QRECC" if version >= 1 => {
                level.get_or_insert(match letter {
                    Some(b'L') => Some(Level::Low),
                    Some(b'M') => Some(Level::Medium),
                    Some(b'Q') => Some(Level::Quartile),
                    Some(b'H') => Some(Level::High),
                    _ => None,
                });
            }
            "Message" => {
                // A line that comes in parts is longer than any code.
                let line = if part.is_first && part.is_last { Ok(field.value.raw()?) } else { Err(Problem::TooLong) };
                text = Some(match text.take() {
                    None => line.and_then(|line| {
                        let mut new = Text::EMPTY;
                        new.push(line).map(|()| new)
                    }),
                    // Each more is a line of the text, since version 1.
                    Some(Ok(mut before)) if version >= 1 => {
                        line.and_then(|line| before.push(b"\n").and_then(|()| before.push(line)).map(|()| before))
                    }
                    Some(before) => before,
                });
            }
            _ => {}
        }
        Ok(())
    });
    result.map_err(Problem::File)?;
    let missing = |fault| Problem::File(Fault::Content(oxiflipper_files::Error { line: last_line, fault }));
    if let Some(fault) = start.missing() {
        return Err(missing(fault));
    }
    let wish = Wish { mode: mode.flatten(), version: size.flatten(), level: level.flatten() };
    Ok((text.ok_or_else(|| missing(Wrong::Missing("Message")))??, wish))
}

/// It is typed on one line, so it is a file that every version of the app opens.
pub fn save(files: &mut dyn Files, name: &str, text: &Text) -> Result<(), Trouble> {
    let message = FileLine::Field("Message", Data::Text(text.as_str()));
    save_lines(files, name, Over::Nothing, header(KINDS[0].name, 0).into_iter().chain([message]))
}

#[cfg(test)]
mod tests;
