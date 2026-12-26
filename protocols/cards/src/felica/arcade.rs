// SPDX-License-Identifier: GPL-3.0-only

//! The cards of arcades in Japan, which are a FeliCa Lite or Lite-S: Aime, Bandai Namco Passport, e-amusement and NESiCA.
//!
//! What is known of them is on sega.bsnk.me, and is here as Momentum's `aic.c` has it.

use oxiflipper_felica::{Card, LiteBlock};

use super::arcade_tables::{BOXES, DIGITS, PAIRS};
use crate::Number;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Arcade {
    pub maker: Maker,
    /// The first block without its cipher.
    pub block: [u8; 16],
    /// The number on the back of the card. None is when the block does not have digits there.
    pub access_code: Option<AccessCode>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Maker {
    BandaiNamco,
    OldBandaiNamco,
    Konami,
    Sega,
    Taito,
}

impl Maker {
    pub const fn name(self) -> &'static str {
        match self {
            Self::BandaiNamco | Self::OldBandaiNamco => "Bandai Namco Passport",
            Self::Konami => "e-amusement pass",
            Self::Sega => "Aime",
            Self::Taito => "NESiCA",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct AccessCode {
    pub number: Number,
    /// What the maker counts its cards with. None is a number that does not start with 5, as those of these cards do.
    pub serial: Option<Serial>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Serial {
    pub number: Number,
    /// Whether the last digits of the access code fit the others.
    pub is_right: bool,
}

/// Both digits of the format, in the block for the number of the card.
const FORMAT: usize = 8;

impl Arcade {
    pub fn new(card: &Card) -> Option<Self> {
        if !matches!(card.identity.pmm[1], 0xF0 | 0xF1) {
            return None;
        }
        let id = card.block(LiteBlock::Id)?;
        let maker = match id.data[FORMAT..] {
            [0x00, 0x2A, ..] => Maker::BandaiNamco,
            [0x00, 0x3A, ..] => Maker::OldBandaiNamco,
            [0x00, 0x68, ..] => Maker::Konami,
            [0x00, 0x78, ..] => Maker::Sega,
            [0x00, 0x79, ..] => Maker::Taito,
            _ => return None,
        };
        let block = decipher(*card.block(LiteBlock::Pad(0))?.data);
        let access_code = Number::of_decimal(&block[6..], &[4; 5]).map(|number| AccessCode {
            number,
            serial: number.digits().first_chunk().filter(|digits: &&[u8; 20]| digits[0] == 5).map(Serial::new),
        });
        Some(Self { maker, block, access_code })
    }
}

fn decipher(block: [u8; 16]) -> [u8; 16] {
    let [first @ .., last] = block.map(|byte| BOXES[8][usize::from(byte)]);
    let mut first: [u8; 15] = first;
    // The last byte says how many rounds there are, and which table is the first.
    for round in (0..(last >> 4) + 7).rev() {
        let table = &BOXES[(usize::from(last) + 5 * usize::from(round)) % 8];
        let before = first;
        for (at, byte) in first.iter_mut().enumerate() {
            let turned = before[at] >> 5 | before[(at + 14) % 15] << 3;
            *byte = table[usize::from(turned)];
        }
    }
    let mut clear = [last; 16];
    clear[..15].copy_from_slice(&first);
    clear
}

impl Serial {
    fn new(code: &[u8; 20]) -> Self {
        let check: [usize; 5] = core::array::from_fn(|at| usize::from(code[15 + at]));
        let [a, b, c, d, e] = check;
        let mut pairs: [u8; 6] = core::array::from_fn(|at| code[3 + 2 * at] * 10 + code[4 + 2 * at]);
        for (pair, by) in pairs.iter_mut().zip([(d + c) % 10, c, d, e, (e + a) % 10, b]) {
            *pair = PAIRS[4][by][usize::from(*pair)];
        }
        // The first digit chooses the table for the others, and stays as it is.
        let table = pairs[0] / 10;
        let [first, rest @ ..] = &mut pairs;
        *first = table * 10 + DIGITS[(b + a) % 10][usize::from(*first % 10)];
        for (pair, by) in rest.iter_mut().zip([b, c, d, e, (e + b) % 10]) {
            *pair = PAIRS[usize::from(table)][by][usize::from(*pair)];
        }
        let digits = pairs.iter().flat_map(|pair| [pair / 10, pair % 10]);
        let message = code[..3].iter().copied().chain(digits.clone());
        let expected = check.iter().fold(0, |sum, digit| sum * 10 + digit);
        Self {
            number: Number::new(digits.fold(0, |number, digit| number * 10 + u64::from(digit)), &[4; 3]),
            is_right: usize::from(checksum(message)) == expected,
        }
    }
}

/// The usual checksum of 16 bits, over four bits for each digit, with the last digit first.
fn checksum(digits: impl Iterator<Item = u8>) -> u16 {
    let mut left = digits.fold(0, |message: u64, digit| message << 4 | u64::from(digit));
    let mut sum = 0xFFFF_u16;
    for _ in 0..60 {
        let is_odd = (sum ^ left as u16) & 1 != 0;
        sum = sum >> 1 ^ if is_odd { 0x8408 } else { 0 };
        left >>= 1;
    }
    sum
}
