// SPDX-License-Identifier: GPL-3.0-only

//! What works with bytes and not with letters: the ciphers of computers, whose secret is written in hex, and the
//! encodings.

use crate::{
    aes,
    bytes::{Bytes, Put, hex},
    method::{Method, Phrase, Way},
    rc4::Rc4,
    work::{Input, Wrong},
};

/// How a text of bytes is written.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Code {
    Hex,
    Base32,
    Base58,
    Base64,
}

const BASE_32: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
const BASE_58: &[u8; 58] = b"123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz";
const BASE_64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// None for a method that is not here. The digits of Base58 are one number, so they need a place to become it: see
/// [`from_base_58`] and [`to_base_58`].
pub fn code(method: Method, input: &Input<'_>, out: Put<'_>) -> Option<Result<(), Wrong>> {
    let Input { way, keys, text } = *input;
    let code = match method {
        Method::Aes128 | Method::Rc4 => Code::Hex,
        Method::Base32 => Code::Base32,
        Method::Base64 => Code::Base64,
        _ => return None,
    };
    if code != Code::Hex {
        return Some(match way {
            Way::To => {
                pack(text.as_bytes(), if code == Code::Base32 { BASE_32 } else { BASE_64 }, out);
                Ok(())
            }
            Way::From => read(code, text, out),
        });
    }
    let mut stream = match Stream::new(method, keys.phrase(Phrase::Secret).as_str().as_bytes()) {
        Ok(stream) => stream,
        Err(wrong) => return Some(Err(wrong)),
    };
    Some(match way {
        Way::To => {
            text.bytes().for_each(|byte| hex(byte ^ stream.next()).into_iter().for_each(&mut *out));
            Ok(())
        }
        Way::From => read(code, text, &mut |byte| out(byte ^ stream.next())),
    })
}

/// The key of AES-128 and of SipHash.
pub fn sixteen(secret: &[u8]) -> Result<&[u8; 16], Wrong> {
    secret.try_into().map_err(|_| Wrong::KeyLength(secret.len()))
}

/// What a key gives for each byte of a text. The same one takes it away again, so either is its own way back.
#[expect(clippy::large_enum_variant, reason = "there is one of them, for as long as a text takes")]
enum Stream<'k> {
    /// In counter mode from 0, as in Momentum's app.
    Aes {
        key: &'k [u8; 16],
        count: usize,
        block: [u8; 16],
    },
    Rc4(Rc4),
}

impl<'k> Stream<'k> {
    fn new(method: Method, secret: &'k [u8]) -> Result<Self, Wrong> {
        Ok(match method {
            Method::Aes128 => Self::Aes { key: sixteen(secret)?, count: 0, block: [0; 16] },
            _ => Self::Rc4(Rc4::new(secret).ok_or(Wrong::KeyLength(secret.len()))?),
        })
    }

    fn next(&mut self) -> u8 {
        match self {
            Self::Aes { key, count, block } => {
                if *count % 16 == 0 {
                    *block = (*count as u128 / 16).to_be_bytes();
                    aes::encrypt(key, block);
                }
                *count += 1;
                block[(*count - 1) % 16]
            }
            Self::Rc4(cipher) => cipher.next(),
        }
    }
}

/// Spaces and ends of lines are nothing, because a long code is often written in groups. Anything else that is not of
/// the code is a mistake.
fn letters(text: &str) -> impl Iterator<Item = u8> + Clone {
    text.bytes().filter(|byte| !byte.is_ascii_whitespace())
}

fn read(code: Code, text: &str, out: Put<'_>) -> Result<(), Wrong> {
    let (bits, alphabet): (_, &[u8]) = match code {
        Code::Base64 => (6, BASE_64),
        Code::Base32 => (5, BASE_32),
        _ => (4, b"0123456789ABCDEF"),
    };
    let digit = |byte: u8| {
        let plain = match byte {
            // Addresses have a code of their own, where these two are other signs.
            b'-' if code == Code::Base64 => b'+',
            b'_' if code == Code::Base64 => b'/',
            byte if code == Code::Base64 => byte,
            byte => byte.to_ascii_uppercase(),
        };
        alphabet.iter().position(|other| *other == plain)
    };
    // What is before the "=", which only more of them can follow. Many leave them out, and hex has none.
    let is_letter = |byte: &u8| *byte != b'=' || code == Code::Hex;
    let has_more = letters(text).skip_while(is_letter).any(|byte| is_letter(&byte));
    let whole = letters(text).take_while(is_letter);
    (!has_more).then_some(()).and_then(|()| unpack(whole, bits, digit, out)).ok_or(Wrong::Code(code))
}

pub fn to_base_58(text: &str, out: &mut Bytes) {
    let bytes = text.as_bytes();
    let zeros = bytes.iter().take_while(|byte| **byte == 0).count();
    (0..zeros).for_each(|_| out.push(0));
    change_base(bytes[zeros..].iter().copied(), 256, 58, zeros, out);
    out.as_mut_slice().iter_mut().for_each(|digit| *digit = BASE_58[usize::from(*digit)]);
}

pub fn from_base_58(text: &str, out: &mut Bytes) -> Result<(), Wrong> {
    let digit = |byte: u8| BASE_58.iter().position(|other| *other == byte).map(|digit| digit as u8);
    if letters(text).any(|byte| digit(byte).is_none()) {
        return Err(Wrong::Code(Code::Base58));
    }
    let zeros = letters(text).take_while(|byte| *byte == b'1').count();
    (0..zeros).for_each(|_| out.push(0));
    change_base(letters(text).skip(zeros).filter_map(digit), 58, 256, zeros, out);
    Ok(())
}

/// A number in another base, the largest digit first, after what is already there. Three digits go in at once, as many
/// as 32 bits have room for: the longest text takes a third of the time, which grows with its square.
fn change_base(mut digits: impl Iterator<Item = u8>, from: u32, to: u32, start: usize, out: &mut Bytes) {
    while !out.is_cut()
        && let Some(first) = digits.next()
    {
        let (mut carry, mut by) = (u32::from(first), from);
        for digit in digits.by_ref().take(2) {
            (carry, by) = (carry * from + u32::from(digit), by * from);
        }
        for place in &mut out.as_mut_slice()[start..] {
            carry += by * u32::from(*place);
            (*place, carry) = ((carry % to) as u8, carry / to);
        }
        while carry > 0 {
            out.push((carry % to) as u8);
            carry /= to;
        }
    }
    out.as_mut_slice()[start..].reverse();
}

/// As many bits for each letter as the alphabet has room for, and "=" until the letters are whole bytes.
fn pack(bytes: &[u8], alphabet: &[u8], out: Put<'_>) {
    let bits = alphabet.len().ilog2() as usize;
    let letters = (8 * bytes.len()).div_ceil(bits);
    for letter in 0..letters {
        let bit = |at: usize| bytes.get(at / 8).map_or(0, |byte| byte >> (7 - at % 8) & 1);
        let place = (letter * bits..(letter + 1) * bits).fold(0, |place, at| place << 1 | bit(at));
        out(alphabet[usize::from(place)]);
    }
    let whole = if bits == 5 { 8 } else { 4 };
    (letters..letters.next_multiple_of(whole)).for_each(|_| out(b'='));
}

/// None when a letter is not in the alphabet, or when the last one is not enough for a byte.
fn unpack(
    letters: impl Iterator<Item = u8>,
    bits: u32,
    digit: impl Fn(u8) -> Option<usize>,
    out: Put<'_>,
) -> Option<()> {
    let (mut held, mut count) = (0_u32, 0);
    for letter in letters {
        held = (held << bits | digit(letter)? as u32) & 0xFFFF;
        count += bits;
        if count >= 8 {
            count -= 8;
            out((held >> count) as u8);
        }
    }
    (count < bits).then_some(())
}
