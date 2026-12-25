// SPDX-License-Identifier: GPL-3.0-only

use crate::{
    bytes::{Made, is_text},
    ciphers::cipher,
    codes::{Code, code, sixteen},
    hashes::hash,
    method::{Keys, Method, Phrase, Way},
};

/// What a method works with.
#[derive(Clone, Copy)]
pub struct Input<'a> {
    pub way: Way,
    pub keys: &'a Keys,
    /// At most [`LONGEST`](crate::bytes::LONGEST) bytes.
    pub text: &'a str,
}

/// What came out.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Form {
    Text,
    /// Bytes that are no text, written in hex. The wrong key gives that, too.
    Bytes,
}

/// Why nothing came out.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Wrong {
    /// The key has no letter.
    KeyLetters,
    /// The key has this many bytes, and it needs 16.
    KeyLength(usize),
    /// The text is not in this code.
    Code(Code),
    /// Playfair reads pairs, and there are this many letters.
    Alone(usize),
    /// There is nothing in the text that the method takes.
    Nothing,
}

impl Method {
    pub fn work(self, input: &Input<'_>, out: &mut Made) -> Result<Form, Wrong> {
        out.clear();
        if let Some(done) = cipher(self, input, out).or_else(|| code(self, input, out)) {
            done?;
        } else {
            let key = match self {
                Self::SipHash => sixteen(input.keys.phrase(Phrase::Sixteen).as_str().as_bytes())?,
                _ => [0; 16],
            };
            hash(self, key, input.text.as_bytes(), out);
        }
        if out.as_slice().is_empty() {
            return Err(Wrong::Nothing);
        }
        if is_text(out.as_slice()) {
            return Ok(Form::Text);
        }
        out.turn_to_hex();
        Ok(Form::Bytes)
    }
}
