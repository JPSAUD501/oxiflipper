// SPDX-License-Identifier: GPL-3.0-only

use crate::{
    bytes::{Bytes, is_text},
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
    /// There is more of it than [`LONGEST`](crate::bytes::LONGEST).
    TooLong,
}

impl Method {
    pub fn work(self, input: &Input<'_>, out: &mut Bytes) -> Result<Form, Wrong> {
        if let Some(form) = self.change(input, out) {
            return form;
        }
        let key = match self {
            Self::SipHash => sixteen(input.keys.phrase(Phrase::Sixteen).as_str().as_bytes())?,
            _ => &[0; 16],
        };
        hash(self, key, input.text.as_bytes(), out);
        form_of(out)
    }

    /// The same for what has a way back. None is a hash.
    #[inline(never)] // Whoever asks for the way back has room for no hash.
    pub fn change(self, input: &Input<'_>, out: &mut Bytes) -> Option<Result<Form, Wrong>> {
        out.clear();
        let done = cipher(self, input, out).or_else(|| code(self, input, out))?;
        Some(done.and_then(|()| form_of(out)))
    }
}

fn form_of(out: &mut Bytes) -> Result<Form, Wrong> {
    if out.as_slice().is_empty() {
        return Err(Wrong::Nothing);
    }
    let form = if is_text(out.as_slice()) { Form::Text } else { Form::Bytes };
    if form == Form::Bytes {
        out.turn_to_hex();
    }
    if out.is_cut() { Err(Wrong::TooLong) } else { Ok(form) }
}
