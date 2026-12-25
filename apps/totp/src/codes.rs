// SPDX-License-Identifier: GPL-3.0-only

//! The codes of RFC 4226 and RFC 6238, those of Steam, and the two ways to write a secret.

use hmac::{Hmac, KeyInit, Mac};
use sha1::Sha1;
use sha2::{Sha256, Sha512};
use zeroize::Zeroizing;

/// The longest secret in bytes. The 255 letters that Momentum's keyboard takes are 159 of them.
pub const LONGEST_SECRET: usize = 256;

/// The secret of an account as it is. It is wiped as it goes away.
pub struct Plain {
    bytes: Zeroizing<[u8; LONGEST_SECRET]>,
    length: usize,
}

/// The code as a person types it.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Code {
    letters: [u8; 8],
    count: usize,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Algorithm {
    Sha1,
    Sha256,
    Sha512,
    /// SHA-1, with letters in the code.
    Steam,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Digits {
    Five = 5,
    Six = 6,
    Eight = 8,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Encoding {
    Base32,
    Base64,
}

/// Those that nobody takes for another one.
const STEAM: &[u8; 26] = b"23456789BCDFGHJKMNPQRTVWXY";
const BASE32: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";

impl Algorithm {
    pub const ALL: [Self; 4] = [Self::Sha1, Self::Sha256, Self::Sha512, Self::Steam];

    /// As files and commands write it.
    pub const fn word(self) -> &'static str {
        match self {
            Self::Sha1 => "sha1",
            Self::Sha256 => "sha256",
            Self::Sha512 => "sha512",
            Self::Steam => "steam",
        }
    }

    pub fn named(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|algorithm| algorithm.word().eq_ignore_ascii_case(word))
    }

    /// The four bytes that the code is made of, without the highest bit.
    fn number(self, secret: &[u8], message: &[u8]) -> u32 {
        fn cut<M: KeyInit + Mac>(secret: &[u8], message: &[u8]) -> u32 {
            // A key of any length is right for these, so there is always one.
            let Ok(mut mac) = <M as KeyInit>::new_from_slice(secret) else { return 0 };
            mac.update(message);
            let hash = mac.finalize().into_bytes();
            let from = hash.last().map_or(0, |last| usize::from(last & 0xF));
            hash.iter().skip(from).take(4).fold(0, |number, byte| number << 8 | u32::from(*byte)) & 0x7FFF_FFFF
        }
        match self {
            Self::Sha1 | Self::Steam => cut::<Hmac<Sha1>>(secret, message),
            Self::Sha256 => cut::<Hmac<Sha256>>(secret, message),
            Self::Sha512 => cut::<Hmac<Sha512>>(secret, message),
        }
    }

    pub fn code(self, secret: &Plain, counter: u64, digits: Digits) -> Code {
        let mut rest = self.number(secret.as_slice(), &counter.to_be_bytes()) as usize;
        let mut code = Code { letters: [0; 8], count: digits as usize };
        let letters: &[u8] = if self == Self::Steam { STEAM } else { b"0123456789" };
        for place in &mut code.letters[..code.count] {
            *place = letters[rest % letters.len()];
            rest /= letters.len();
        }
        // Steam has the one that counts the least first, and everybody else has it last.
        if self != Self::Steam {
            code.letters[..code.count].reverse();
        }
        code
    }
}

impl Code {
    pub fn as_str(&self) -> &str {
        str::from_utf8(&self.letters[..self.count]).unwrap_or_default()
    }
}

impl Digits {
    pub const ALL: [Self; 3] = [Self::Five, Self::Six, Self::Eight];

    pub fn new(count: u32) -> Option<Self> {
        Self::ALL.into_iter().find(|digits| *digits as u32 == count)
    }
}

impl Plain {
    /// None is that there is nothing, or too much.
    pub fn new(bytes: &[u8]) -> Option<Self> {
        let mut plain = Self { bytes: Zeroizing::new([0; LONGEST_SECRET]), length: bytes.len() };
        plain.bytes.get_mut(..bytes.len())?.copy_from_slice(bytes);
        (!bytes.is_empty()).then_some(plain)
    }

    /// Reads what a person got from the place where the login is. A `=` only says that it is over. None is that it is no
    /// secret.
    pub fn read(text: &str, encoding: Encoding) -> Option<Self> {
        let (bits, digit): (u32, fn(u8) -> Option<u32>) = match encoding {
            Encoding::Base32 => (5, base32),
            Encoding::Base64 => (6, base64),
        };
        let mut plain = Self { bytes: Zeroizing::new([0; LONGEST_SECRET]), length: 0 };
        let (mut held, mut count) = (0_u32, 0);
        // Upstream looks at no letter after this many bytes, so what is left there does not make a secret wrong.
        let most = if encoding == Encoding::Base32 { text.len() * 5 / 8 } else { usize::MAX };
        for letter in text.bytes().take_while(|letter| *letter != b'=') {
            if plain.length == most {
                break;
            }
            match letter {
                b' ' | b'\t' | b'\r' | b'\n' => continue,
                b'-' if encoding == Encoding::Base32 => continue,
                _ => {}
            }
            (held, count) = (held << bits | digit(letter)?, count + bits);
            if count >= 8 {
                count -= 8;
                *plain.bytes.get_mut(plain.length)? = (held >> count) as u8;
                plain.length += 1;
            }
        }
        (plain.length > 0).then_some(plain)
    }

    pub fn as_slice(&self) -> &[u8] {
        &self.bytes[..self.length]
    }

    /// In base32, without the signs that would only fill it up.
    pub fn letters(&self) -> impl Iterator<Item = char> {
        let bytes = self.as_slice();
        (0..(bytes.len() * 8).div_ceil(5)).map(move |at| {
            let from = at * 5;
            let pair = [from / 8, from / 8 + 1].map(|at| u16::from(bytes.get(at).copied().unwrap_or(0)));
            let bits = (pair[0] << 8 | pair[1]) >> (11 - from % 8);
            char::from(BASE32[usize::from(bits & 0x1F)])
        })
    }
}

fn base32(letter: u8) -> Option<u32> {
    // Digits that are not in it were read wrong from a letter that looks the same.
    let letter = match letter.to_ascii_uppercase() {
        b'0' => b'O',
        b'1' => b'L',
        b'8' => b'B',
        letter => letter,
    };
    BASE32.iter().position(|known| *known == letter).map(|at| at as u32)
}

fn base64(letter: u8) -> Option<u32> {
    Some(u32::from(match letter {
        b'A'..=b'Z' => letter - b'A',
        b'a'..=b'z' => letter - b'a' + 26,
        b'0'..=b'9' => letter - b'0' + 52,
        b'+' => 62,
        b'/' => 63,
        _ => return None,
    }))
}
