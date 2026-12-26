// SPDX-License-Identifier: GPL-3.0-only

/// The letter that a Mayhem board puts in its text when it sees something move. Upstream answers with two notes, D5 for
/// 100 ms and B4 for 50 ms, and a red light.
pub const ALARM: u8 = b'!';

/// Takes what is for a person out of what a board writes: it leaves out the codes that color a terminal, and what cannot be
/// shown. Upstream also sends every byte back to the board.
#[derive(Clone, Debug, Default)]
pub struct Text {
    last: u8,
    is_code: bool,
}

/// What a byte brought.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Said {
    /// A letter, a digit, a sign or a space of ASCII.
    Letter(u8),
    /// The line is over. Several ends in a row are one.
    End,
}

impl Text {
    pub const fn new() -> Self {
        Self { last: 0, is_code: false }
    }

    pub fn feed(&mut self, byte: u8) -> Option<Said> {
        const ESCAPE: u8 = 0x1B;
        let last = core::mem::replace(&mut self.last, byte);
        if self.is_code {
            self.is_code = !byte.is_ascii_alphabetic();
            return None;
        }
        match byte {
            b'[' if last == ESCAPE => {
                self.is_code = true;
                None
            }
            b' '..=b'~' => Some(Said::Letter(byte)),
            b'\n' | b'\r' if !matches!(last, b'\n' | b'\r') => Some(Said::End),
            _ => None,
        }
    }
}

/// A text that Morse Flash offers. The board turns it into Morse code with its strong light by itself, and wants an end of
/// line after it, as after what a person types.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Message {
    /// What the list calls it.
    pub name: &'static str,
    pub text: &'static str,
}

pub const MESSAGES: [Message; 8] = [
    Message { name: "SOS", text: "sos" },
    Message { name: "CQD", text: "cqd" },
    Message { name: "VVV", text: "vvv" },
    Message { name: "Eureka", text: "eureka" },
    Message { name: "E.T ph...", text: "e.t. phone home" },
    Message { name: "what h...", text: "what hath god wrought!" },
    Message { name: "Mayhem", text: "let the mayhem begin" },
    Message { name: "Flipper", text: "flipper zero in da housa" },
];
