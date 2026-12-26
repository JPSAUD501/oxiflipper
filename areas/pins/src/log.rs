// SPDX-License-Identifier: GPL-3.0-only

//! What a serial output said, as text that can be read: without the colors and the other codes of a terminal.

use oxiflipper_ui::Stays;

/// How much of it stays, in bytes. An area of the device has room for not much more.
pub(crate) const MOST: usize = 2560;
/// While a program talks, the end of it has what goes out and what comes back, as it is.
pub(crate) const LENT: usize = 1024;

#[derive(Stays)]
pub(crate) struct Log {
    /// Up to [`Self::room`] it is text.
    text: [u8; MOST],
    room: usize,
    count: usize,
    /// The bytes of the lines that are gone from the start.
    pub dropped: usize,
    code: Code,
    /// The start of a letter of more than one byte.
    letter: [u8; 4],
    has: usize,
}

/// Where in a code of a terminal the text is.
#[derive(Clone, Copy, PartialEq, Eq, Stays)]
enum Code {
    None,
    /// After an escape.
    Begun,
    /// It ends with a letter: a color, a place on the display.
    Long,
    /// It ends with a bell or an escape: the title of a window.
    Title,
}

impl Log {
    pub const fn new() -> Self {
        Self { text: [0; MOST], room: MOST, count: 0, dropped: 0, code: Code::None, letter: [0; 4], has: 0 }
    }

    pub fn text(&self) -> &str {
        let text = self.text.get(..self.count).unwrap_or_default();
        // Only whole letters go in, and only whole lines go out.
        core::str::from_utf8(text).unwrap_or_default()
    }

    /// One that is empty, with its end for a program.
    pub const fn lending() -> Self {
        Self { room: MOST - LENT, ..Self::new() }
    }

    pub fn lent(&self) -> &[u8] {
        self.text.get(self.room..).unwrap_or_default()
    }

    pub fn lent_mut(&mut self) -> &mut [u8] {
        self.text.get_mut(self.room..).unwrap_or_default()
    }

    /// The program is done, and all of it is for text again.
    pub fn take_back(&mut self) {
        self.room = MOST;
    }

    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    pub fn hear(&mut self, bytes: &[u8]) {
        bytes.iter().for_each(|byte| self.take(*byte));
    }

    /// Something that we say about it, where it happened.
    pub fn note(&mut self, words: &str) {
        self.has = 0;
        self.push(words);
    }

    fn take(&mut self, byte: u8) {
        match (self.code, byte) {
            (_, 0x1B) => (self.code, self.has) = (Code::Begun, 0),
            (Code::Begun, b'[') => self.code = Code::Long,
            (Code::Begun, b']') => self.code = Code::Title,
            // Those that choose the letters have one more.
            (Code::Begun, b'(' | b')') => {}
            (Code::Begun, _) | (Code::Long, 0x40..=0x7E) | (Code::Title, 0x07) => self.code = Code::None,
            (Code::Long | Code::Title, _) => {}
            (Code::None, b'\n') => self.push("\n"),
            (Code::None, b'\t') => self.push(" "),
            (Code::None, 0..0x20 | 0x7F) => {}
            (Code::None, _) => self.spell(byte),
        }
    }

    /// Puts a letter together. Bytes that are no text at all show as a dot.
    fn spell(&mut self, byte: u8) {
        if let Some(place) = self.letter.get_mut(self.has) {
            *place = byte;
            self.has += 1;
        }
        let letter = self.letter;
        let bytes = letter.get(..self.has).unwrap_or_default();
        match core::str::from_utf8(bytes) {
            Ok(text) => {
                self.has = 0;
                self.push(text);
            }
            Err(error) if error.error_len().is_none() => {}
            Err(_) => {
                let is_start = self.has > 1 && byte < 0x80;
                self.has = 0;
                self.push("·");
                if is_start {
                    self.spell(byte);
                }
            }
        }
    }

    fn push(&mut self, text: &str) {
        if self.count + text.len() > self.room {
            self.drop_lines();
        }
        let end = self.count + text.len();
        if let Some(place) = self.text.get_mut(self.count..end).filter(|_| end <= self.room) {
            place.copy_from_slice(text.as_bytes());
            self.count = end;
        }
    }

    /// Whole lines, from the start, until an eighth is free. One that is longer than that is cut between two letters.
    fn drop_lines(&mut self) {
        let least = MOST / 8;
        let text = self.text();
        let end = text.bytes().skip(least).position(|byte| byte == b'\n').map(|at| least + at + 1);
        let end = end.filter(|end| *end < self.count).unwrap_or_else(|| text.ceil_char_boundary(least));
        self.text.copy_within(end..self.count, 0);
        (self.count, self.dropped) = (self.count - end, self.dropped + end);
    }

    pub fn clear(&mut self) {
        *self = Self::new();
    }
}

#[cfg(test)]
mod tests {
    use super::{Log, MOST};

    #[test]
    fn the_codes_of_a_terminal_are_not_text() {
        let mut log = Log::new();
        // In pieces, as they come from a line.
        for part in ["\x1b[1;3", "2mI (31) \x1b[0mwifi:\tol\u{e1}\r\n", "\x1b]0;esp32\x07>"] {
            log.hear(part.as_bytes());
        }
        log.hear(&[0xC3]);
        log.hear(&[0xA9, 0xFF, 0xC3, b'x']);
        assert_eq!(log.text(), "I (31) wifi: olá\n>é··x");
    }

    #[test]
    fn a_full_log_loses_whole_lines() {
        let mut log = Log::new();
        let mut said = String::new();
        for line in 0..400 {
            let line = format!("line {line} é\n");
            log.hear(line.as_bytes());
            said.push_str(&line);
        }
        assert!(log.text().starts_with("line ") && log.text().len() <= MOST);
        assert_eq!(said.get(log.dropped..), Some(log.text()));
    }
}
