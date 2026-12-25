// SPDX-License-Identifier: GPL-3.0-only

//! What works with bytes and not with letters: the ciphers of computers, whose secret is written in hex, and the
//! encodings.

use aes::{
    Aes128Enc,
    cipher::{BlockCipherEncrypt as _, KeyInit as _},
};
use rc4::{Rc4, StreamCipher as _};

use crate::{
    bytes::Bytes,
    method::{Method, Phrase, Way},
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

/// None for a method that is not here.
pub fn code(method: Method, input: &Input<'_>, out: &mut Bytes) -> Option<Result<(), Wrong>> {
    let Input { way, keys, text } = *input;
    let secret = keys.phrase(Phrase::Secret).as_str().as_bytes();
    let apply: fn(&[u8], &mut [u8]) -> Result<(), Wrong> = match method {
        Method::Aes128 => aes_128,
        Method::Rc4 => rc4,
        Method::Base32 | Method::Base58 | Method::Base64 => {
            let code = match method {
                Method::Base32 => Code::Base32,
                Method::Base58 => Code::Base58,
                _ => Code::Base64,
            };
            return Some(match way {
                Way::To => {
                    code.write(text.as_bytes(), out);
                    Ok(())
                }
                Way::From => code.read(text, out),
            });
        }
        _ => return None,
    };
    Some(match way {
        Way::To => {
            out.extend(text.as_bytes());
            apply(secret, out.as_mut_slice()).map(|()| out.turn_to_hex())
        }
        Way::From => Code::Hex.read(text, out).and_then(|()| apply(secret, out.as_mut_slice())),
    })
}

/// The key of AES-128 and of SipHash.
pub fn sixteen(secret: &[u8]) -> Result<[u8; 16], Wrong> {
    secret.try_into().map_err(|_| Wrong::KeyLength(secret.len()))
}

/// In counter mode from 0, as in Momentum's app. It is its own way back.
fn aes_128(key: &[u8], bytes: &mut [u8]) -> Result<(), Wrong> {
    let cipher = Aes128Enc::new(&sixteen(key)?.into());
    for (count, piece) in bytes.chunks_mut(16).enumerate() {
        let mut block = (count as u128).to_be_bytes().into();
        cipher.encrypt_block(&mut block);
        piece.iter_mut().zip(block).for_each(|(byte, key)| *byte ^= key);
    }
    Ok(())
}

/// It is its own way back, too.
fn rc4(key: &[u8], bytes: &mut [u8]) -> Result<(), Wrong> {
    let mut cipher = Rc4::new_from_slice(key).map_err(|_| Wrong::KeyLength(key.len()))?;
    cipher.apply_keystream(bytes);
    Ok(())
}

impl Code {
    fn write(self, bytes: &[u8], out: &mut Bytes) {
        match self {
            Self::Hex => out.hex(bytes),
            Self::Base32 => pack(bytes, BASE_32, out),
            Self::Base64 => pack(bytes, BASE_64, out),
            Self::Base58 => {
                let zeros = bytes.iter().take_while(|byte| **byte == 0).count();
                (0..zeros).for_each(|_| out.push(0));
                change_base(bytes[zeros..].iter().copied(), 256, 58, zeros, out);
                out.as_mut_slice().iter_mut().for_each(|digit| *digit = BASE_58[usize::from(*digit)]);
            }
        }
    }

    /// Spaces and ends of lines are nothing, because a long code is often written in groups. Anything else that is not
    /// of the code is a mistake.
    fn read(self, text: &str, out: &mut Bytes) -> Result<(), Wrong> {
        let wrong = Wrong::Code(self);
        let letters = text.bytes().filter(|byte| !byte.is_ascii_whitespace());
        match self {
            Self::Hex => {
                let digit = |byte: u8| char::from(byte).to_digit(16);
                unpack(letters, 4, digit, out).ok_or(wrong)
            }
            Self::Base32 => {
                let digit = |byte: u8| BASE_32.iter().position(|other| *other == byte.to_ascii_uppercase());
                unpack(unpadded(letters).ok_or(wrong)?, 5, |byte| digit(byte).map(|digit| digit as u32), out)
                    .ok_or(wrong)
            }
            Self::Base64 => {
                // Addresses have a code of their own, where these two are other signs.
                let plain = |byte: u8| match byte {
                    b'-' => b'+',
                    b'_' => b'/',
                    byte => byte,
                };
                let digit = |byte: u8| BASE_64.iter().position(|other| *other == plain(byte));
                unpack(unpadded(letters).ok_or(wrong)?, 6, |byte| digit(byte).map(|digit| digit as u32), out)
                    .ok_or(wrong)
            }
            Self::Base58 => {
                let digit = |byte: u8| BASE_58.iter().position(|other| *other == byte).map(|digit| digit as u8);
                if letters.clone().any(|byte| digit(byte).is_none()) {
                    return Err(wrong);
                }
                let zeros = letters.clone().take_while(|byte| *byte == b'1').count();
                (0..zeros).for_each(|_| out.push(0));
                change_base(letters.skip(zeros).filter_map(digit), 58, 256, zeros, out);
                Ok(())
            }
        }
    }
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
fn pack(bytes: &[u8], alphabet: &[u8], out: &mut Bytes) {
    let bits = alphabet.len().ilog2() as usize;
    let letters = (8 * bytes.len()).div_ceil(bits);
    for letter in 0..letters {
        let bit = |at: usize| bytes.get(at / 8).map_or(0, |byte| byte >> (7 - at % 8) & 1);
        let place = (letter * bits..(letter + 1) * bits).fold(0, |place, at| place << 1 | bit(at));
        out.push(alphabet[usize::from(place)]);
    }
    let whole = if bits == 5 { 8 } else { 4 };
    (letters..letters.next_multiple_of(whole)).for_each(|_| out.push(b'='));
}

/// What is before the "=", which only more of them can follow. Many leave them out.
fn unpadded(letters: impl Iterator<Item = u8> + Clone) -> Option<impl Iterator<Item = u8> + Clone> {
    let is_letter = |byte: &u8| *byte != b'=';
    let has_more = letters.clone().skip_while(is_letter).any(|byte| is_letter(&byte));
    (!has_more).then(|| letters.take_while(is_letter))
}

/// None when a letter is not in the alphabet, or when the last one is not enough for a byte.
fn unpack(
    letters: impl Iterator<Item = u8>,
    bits: u32,
    digit: impl Fn(u8) -> Option<u32>,
    out: &mut Bytes,
) -> Option<()> {
    let (mut held, mut count) = (0_u32, 0);
    for letter in letters {
        held = (held << bits | digit(letter)?) & 0xFFFF;
        count += bits;
        if count >= 8 {
            count -= 8;
            out.push((held >> count) as u8);
        }
    }
    (count < bits).then_some(())
}
