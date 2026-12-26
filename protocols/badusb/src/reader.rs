// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_stays::Stays;
use crate::Layout;
use crate::command::{Command, Fault, Parsed, Text, is_space};

const LONGEST_COMMAND: usize = 128;
const MARK: [u8; 3] = [0xEF, 0xBB, 0xBF];

/// A line of the script: its number, from 1, and where it starts in the file.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Place {
    pub line: u32,
    pub offset: u32,
}

/// Finds commands and texts in a script that comes byte by byte.
///
/// A command has to fit in here, and is read when its line ends. What follows it in the line does not. A text can have
/// any length, so each of its bytes goes out as it comes.
#[derive(Stays)]
pub(crate) struct Reader {
    state: State,
    command: [u8; LONGEST_COMMAND],
    length: usize,
    /// Of the line that is being read.
    line: Place,
    /// Of the next byte.
    offset: u32,
    letter: Letter,
}

#[derive(Clone, Copy, PartialEq, Eq, Stays)]
enum State {
    Command,
    /// A command whose line is longer than what is kept of it.
    Cut,
    Comment,
    Text,
}

/// A letter that is not ASCII, as far as its bytes came.
#[derive(Clone, Copy, Default, Stays)]
struct Letter {
    bytes: [u8; 4],
    length: usize,
    /// The first one of the line that is whole, or that cannot be.
    first: Option<char>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Piece {
    /// After [`Command::Text`] come its bytes, and then `TextEnd`.
    Command(Place, Result<Parsed, Fault>),
    Byte(u8),
    /// The first letter of the text that is not ASCII, if there was one. No layout has any of those.
    TextEnd(Option<char>),
}

impl Letter {
    fn push(&mut self, byte: u8) {
        if let Some(slot) = self.bytes.get_mut(self.length) {
            *slot = byte;
            self.length += 1;
        }
        let Some(bytes) = self.bytes.get(..self.length) else { return };
        match str::from_utf8(bytes) {
            Ok(text) => {
                self.first = self.first.or(text.chars().next());
                self.length = 0;
            }
            Err(error) if error.error_len().is_some() => self.break_off(),
            Err(_) => {}
        }
    }

    fn break_off(&mut self) {
        if self.length > 0 {
            self.first = self.first.or(Some(char::REPLACEMENT_CHARACTER));
            self.length = 0;
        }
    }
}

impl Reader {
    pub fn new() -> Self {
        Self {
            state: State::Command,
            command: [0; LONGEST_COMMAND],
            length: 0,
            line: Place { line: 1, offset: 0 },
            offset: 0,
            letter: Letter::default(),
        }
    }

    /// Where the next byte is.
    pub const fn place(&self) -> Place {
        Place { line: self.line.line, offset: self.offset }
    }

    /// How many lines there were, as an editor counts them.
    pub const fn lines(&self) -> u32 {
        if self.offset > self.line.offset { self.line.line } else { self.line.line - 1 }
    }

    /// Reads a text again that starts at this place.
    pub fn go_to_text(&mut self, place: Place) {
        self.go_to_line(place);
        self.state = State::Text;
    }

    pub fn go_to_line(&mut self, place: Place) {
        self.line = place;
        self.offset = place.offset;
        self.length = 0;
        self.state = State::Command;
    }

    pub fn push(&mut self, byte: u8, layout: &Layout) -> Option<Piece> {
        let is_mark = MARK.get(usize::try_from(self.offset).ok()?) == Some(&byte) && self.length == 0;
        self.offset += 1;
        match byte {
            b'\n' => self.end_line(layout),
            b'\r' => None,
            _ if is_mark => None,
            _ => match self.state {
                State::Comment | State::Cut => None,
                State::Text => {
                    if byte.is_ascii() {
                        self.letter.break_off();
                    } else {
                        self.letter.push(byte);
                    }
                    Some(Piece::Byte(byte))
                }
                State::Command => self.push_command(byte),
            },
        }
    }

    fn push_command(&mut self, byte: u8) -> Option<Piece> {
        if is_space(char::from(byte)) {
            let word = self.command.get(..self.length)?;
            if word.is_empty() {
                return None;
            }
            if word == b"REM" {
                self.state = State::Comment;
                return None;
            }
            if let Some(text) = Text::named(word) {
                self.state = State::Text;
                let parsed = Parsed { command: Command::Text(text), doubt: None };
                return Some(Piece::Command(self.line, Ok(parsed)));
            }
        }
        match self.command.get_mut(self.length) {
            Some(slot) => {
                *slot = byte;
                self.length += 1;
            }
            // Spaces at the end of a line say nothing, however many there are.
            None if is_space(char::from(byte)) => {}
            None => self.state = State::Cut,
        }
        None
    }

    /// The end of the file, which also ends the last line. What comes back is the last piece.
    pub fn finish(&mut self, layout: &Layout) -> Option<Piece> {
        let piece = self.end_line(layout);
        self.line.line -= 1;
        piece
    }

    fn end_line(&mut self, layout: &Layout) -> Option<Piece> {
        let place = self.line;
        let length = core::mem::take(&mut self.length);
        self.line = Place { line: place.line + 1, offset: self.offset };
        match core::mem::replace(&mut self.state, State::Command) {
            State::Comment => Some(Piece::Command(place, Ok(Parsed::NOTHING))),
            State::Text => {
                self.letter.break_off();
                Some(Piece::TextEnd(self.letter.first.take()))
            }
            state => {
                let chunk = self.command.get(..length)?.utf8_chunks().next()?;
                let cut = match state {
                    State::Cut => Some(Fault::LineTooLong),
                    _ if chunk.invalid().is_empty() => None,
                    _ => Some(Fault::Unknown),
                };
                let read = match (chunk.valid().trim_end(), cut) {
                    ("", None) => return None,
                    ("", Some(cut)) => Err(cut),
                    (line, cut) => Parsed::read(line, cut, layout),
                };
                Some(Piece::Command(place, read))
            }
        }
    }
}
