// SPDX-License-Identifier: GPL-3.0-only

use crate::{
    bytes::{Bytes, Put, is_text},
    ciphers::cipher,
    codes::{Code, code, from_base_58, sixteen, to_base_58},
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
        out.clear();
        let text = input.text;
        match (self, input.way) {
            (Self::Base58, Way::To) => to_base_58(text, out),
            (Self::Base58, Way::From) => from_base_58(text, out)?,
            _ => match self.change(input, &mut |byte| out.push(byte)) {
                Some(done) => done?,
                None => {
                    let key = match self {
                        Self::SipHash => sixteen(input.keys.phrase(Phrase::Sixteen).as_str().as_bytes())?,
                        _ => &[0; 16],
                    };
                    hash(self, key, text.as_bytes(), out);
                }
            },
        }
        form_of(out)
    }

    /// What has a way back, but for Base58. None is a hash.
    fn change(self, input: &Input<'_>, out: Put<'_>) -> Option<Result<(), Wrong>> {
        cipher(self, input, out).or_else(|| code(self, input, out))
    }

    /// Whether the way back from `made` comes to this text again. Nothing of it is kept, because there is no room for a
    /// third one.
    pub fn gives_back(self, way: Way, keys: &Keys, (made, form): (&str, Form), text: &str) -> bool {
        if self == Self::Base58 {
            // A number has one way to write it, but for the spaces that are left out.
            return way == Way::To || form == Form::Text && !text.bytes().any(|byte| byte.is_ascii_whitespace());
        }
        let (mut rest, mut is_same) = (text.bytes(), true);
        let input = Input { way: way.other(), keys, text: made };
        let done = self.change(&input, &mut |byte| is_same &= rest.next() == Some(byte));
        matches!(done, Some(Ok(()))) && is_same && rest.next().is_none()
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
