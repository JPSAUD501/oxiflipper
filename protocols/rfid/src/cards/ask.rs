// SPDX-License-Identifier: GPL-3.0-only

//! The other cards that change the strength of the field: Viking, PAC and Stanley, Gallagher, Securakey Radio Key,
//! Noralsy and Hillman InstaFob.

use oxiflipper_signal::{Crc, bits};

use super::{Bytes, Check, open_whole};
use crate::code::{Code, even_parity, odd_parity};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Viking {
    pub number: u32,
}

impl Viking {
    pub(super) fn read(data: &Bytes) -> Self {
        Self { number: bits::read(data, 0, 32) as u32 }
    }

    pub(super) fn write(&self, data: &mut Bytes) {
        bits::write(data, 0, 32, self.number.into());
    }
}

/// Eight bytes that cancel each other out up to 0xA8.
pub(super) fn close_viking(data: &Bytes, code: &mut Code) {
    code.set(0, 24, 0xF2_0000);
    code.set(24, 32, bits::read(data, 0, 32));
    code.set(56, 8, (data[..4].iter().fold(0xF2 ^ 0xA8, |sum, byte| sum ^ byte)).into());
}

pub(super) fn open_viking(code: &Code, data: &mut Bytes) -> bool {
    bits::write(data, 0, 32, code.get(24, 32));
    (0..8).fold(0, |sum, at| sum ^ code.byte(8 * at)) == 0xA8
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PacStanley {
    /// Eight digits of base 16, which the card sends as letters.
    pub number: u32,
}

impl PacStanley {
    pub(super) fn read(data: &Bytes) -> Self {
        Self { number: bits::read(data, 0, 32) as u32 }
    }

    pub(super) fn write(&self, data: &mut Bytes) {
        bits::write(data, 0, 32, self.number.into());
    }
}

/// Where the letter with this index starts. Each has a zero before it, its lowest bit first, a parity and a one.
const fn letter(index: usize) -> usize {
    8 + 10 * index
}

/// Eight ones, the letters STX, `2` and `0`, those of the number, and one that all of them cancel out to.
pub(super) fn close_pac(data: &Bytes, code: &mut Code) {
    code.set(0, 8, 0xFF);
    let digits: [u8; 8] = core::array::from_fn(|at| match bits::read(data, 4 * at, 4) as u8 {
        digit @ ..10 => b'0' + digit,
        digit => b'A' - 10 + digit,
    });
    let check = digits.iter().fold(0, |sum, digit| sum ^ digit);
    for (index, sent) in [2, b'2', b'0'].into_iter().chain(digits).chain([check]).enumerate() {
        let sent = u64::from(sent);
        code.set(letter(index), 10, bits::reversed(sent, 7) << 2 | odd_parity(sent) << 1 | 1);
    }
}

pub(super) fn open_pac(code: &Code, data: &mut Bytes) -> bool {
    let mut sum = 0;
    for at in 0..9 {
        let sent = code.get(letter(3 + at) + 1, 8);
        let letter = bits::reversed(sent >> 1, 7) as u8;
        sum ^= letter;
        if odd_parity(sent) != 0 {
            return false;
        }
        if at < 8 {
            let Some(digit) = char::from(letter).to_digit(16) else { return false };
            bits::write(data, 4 * at, 4, digit.into());
        }
    }
    sum == 0
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Gallagher {
    /// Four bits.
    pub region: u8,
    /// Sixteen bits are sent. Upstream keeps 24 in its files.
    pub facility: u32,
    /// 24 bits are sent. Upstream keeps 32 in its files.
    pub number: u32,
    /// How often the card was made again. Four bits.
    pub issue: u8,
}

impl Gallagher {
    pub(super) fn read(data: &Bytes) -> Self {
        Self {
            region: data[0] >> 4,
            facility: bits::read(data, 8, 24) as u32,
            number: bits::read(data, 32, 32) as u32,
            issue: data[0] & 0xF,
        }
    }

    pub(super) fn write(&self, data: &mut Bytes) -> bool {
        data[0] = self.region << 4 | self.issue;
        bits::write(data, 8, 24, self.facility.into());
        bits::write(data, 32, 32, self.number.into());
        self.region < 0x10 && self.issue < 0x10 && self.facility >> 16 == 0 && self.number >> 24 == 0
    }
}

/// Which byte is sent for each. Read in upstream, `protocol_gallagher.c`.
const GALLAGHER: [u8; 256] = [
    0xA3, 0xB0, 0x80, 0xC6, 0xB2, 0xF4, 0x5C, 0x6C, 0x81, 0xF1, 0xBB, 0xEB, 0x55, 0x67, 0x3C, 0x05, 0x1A, 0x0E, 0x61,
    0xF6, 0x22, 0xCE, 0xAA, 0x8F, 0xBD, 0x3B, 0x1F, 0x5E, 0x44, 0x04, 0x51, 0x2E, 0x4D, 0x9A, 0x84, 0xEA, 0xF8, 0x66,
    0x74, 0x29, 0x7F, 0x70, 0xD8, 0x31, 0x7A, 0x6D, 0xA4, 0x00, 0x82, 0xB9, 0x5F, 0xB4, 0x16, 0xAB, 0xFF, 0xC2, 0x39,
    0xDC, 0x19, 0x65, 0x57, 0x7C, 0x20, 0xFA, 0x5A, 0x49, 0x13, 0xD0, 0xFB, 0xA8, 0x91, 0x73, 0xB1, 0x33, 0x18, 0xBE,
    0x21, 0x72, 0x48, 0xB6, 0xDB, 0xA0, 0x5D, 0xCC, 0xE6, 0x17, 0x27, 0xE5, 0xD4, 0x53, 0x42, 0xF3, 0xDD, 0x7B, 0x24,
    0xAC, 0x2B, 0x58, 0x1E, 0xA7, 0xE7, 0x86, 0x40, 0xD3, 0x98, 0x97, 0x71, 0xCB, 0x3A, 0x0F, 0x01, 0x9B, 0x6E, 0x1B,
    0xFC, 0x34, 0xA6, 0xDA, 0x07, 0x0C, 0xAE, 0x37, 0xCA, 0x54, 0xFD, 0x26, 0xFE, 0x0A, 0x45, 0xA2, 0x2A, 0xC4, 0x12,
    0x0D, 0xF5, 0x4F, 0x69, 0xE0, 0x8A, 0x77, 0x60, 0x3F, 0x99, 0x95, 0xD2, 0x38, 0x36, 0x62, 0xB7, 0x32, 0x7E, 0x79,
    0xC0, 0x46, 0x93, 0x2F, 0xA5, 0xBA, 0x5B, 0xAF, 0x52, 0x1D, 0xC3, 0x75, 0xCF, 0xD6, 0x4C, 0x83, 0xE8, 0x3D, 0x30,
    0x4E, 0xBC, 0x08, 0x2D, 0x09, 0x06, 0xD9, 0x25, 0x9E, 0x89, 0xF2, 0x96, 0x88, 0xC1, 0x8C, 0x94, 0x0B, 0x28, 0xF0,
    0x47, 0x63, 0xD5, 0xB3, 0x68, 0x56, 0x9C, 0xF9, 0x6F, 0x41, 0x50, 0x85, 0x8B, 0x9D, 0x59, 0xBF, 0x9F, 0xE2, 0x8E,
    0x6A, 0x11, 0x23, 0xA1, 0xCD, 0xB5, 0x7D, 0xC7, 0xA9, 0xC8, 0xEF, 0xDF, 0x02, 0xB8, 0x03, 0x6B, 0x35, 0x3E, 0x2C,
    0x76, 0xC9, 0xDE, 0x1C, 0x4B, 0xD1, 0xED, 0x14, 0xC5, 0xAD, 0xE9, 0x64, 0x4A, 0xEC, 0x8D, 0xF7, 0x10, 0x43, 0x78,
    0x15, 0x87, 0xE4, 0xD7, 0x92, 0xE1, 0xEE, 0xE3, 0x90,
];

const GALLAGHER_CRC: Crc = Crc { width: 8, polynomial: 0x07, start: 0x2C, is_reflected: false, flip: 0 };

/// Eight bytes with the opposite of their last bit behind each, and a checksum.
pub(super) fn close_gallagher(data: &Bytes, code: &mut Code) {
    let Gallagher { region, facility, number, issue } = Gallagher::read(data);
    let plain = [
        (number >> 16) as u8,
        (facility >> 4) as u8,
        (number >> 3) as u8,
        (number << 5) as u8 | region << 1,
        (number >> 11) as u8 & 0x1F,
        (facility >> 12) as u8 & 0xF,
        0,
        (facility << 4) as u8 | issue,
    ];
    let sent = plain.map(|byte| GALLAGHER[usize::from(byte)]);
    code.set(0, 16, 0x7FEA);
    for (at, byte) in sent.into_iter().map(u64::from).enumerate() {
        code.set(16 + 9 * at, 9, byte << 1 | byte & 1 ^ 1);
    }
    code.set(88, 8, GALLAGHER_CRC.of(&sent).into());
}

pub(super) fn open_gallagher(code: &Code, data: &mut Bytes) -> bool {
    let sent: [u8; 8] = core::array::from_fn(|at| code.byte(16 + 9 * at));
    let plain = sent.map(|sent| GALLAGHER.iter().position(|byte| *byte == sent).unwrap_or(0) as u32);
    let issue = plain[7] & 0xF;
    let region = plain[3] >> 1 & 0xF;
    let facility = (plain[5] & 0xF) << 12 | plain[1] << 4 | plain[7] >> 4;
    let number = plain[0] << 16 | (plain[4] & 0x1F) << 11 | plain[2] << 3 | plain[3] >> 5;
    Gallagher { region: region as u8, facility, number, issue: issue as u8 }.write(data)
        && GALLAGHER_CRC.of(&sent) == code.byte(88).into()
}

/// A fob of Securakey.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RadioKey {
    /// It has a number and nothing else.
    Plain { number: u32 },
    /// It has the bits for a door, 26 or 32 of them, and two bytes that check them. How they do it is not known, to
    /// upstream or to Proxmark3, so a card that somebody types may not open anything.
    Door { length: RadioKeyLength, facility: u16, number: u16, check: [u8; 2] },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RadioKeyLength {
    /// Eight bits for the site.
    Bits26,
    /// Fourteen bits for the site.
    Bits32,
}

impl RadioKey {
    /// A file does not say which length a card has. As upstream does, a site above 255 is what tells.
    pub(super) fn read(data: &Bytes) -> Self {
        let facility = bits::read(data, 0, 16) as u16;
        let length = match facility {
            0 => return Self::Plain { number: bits::read(data, 16, 32) as u32 },
            1..0x100 => RadioKeyLength::Bits26,
            _ => RadioKeyLength::Bits32,
        };
        Self::Door { length, facility, number: bits::read(data, 16, 16) as u16, check: [data[4], data[5]] }
    }

    /// False when a file could not tell this card from another one.
    pub(super) fn write(&self, data: &mut Bytes) -> bool {
        match *self {
            Self::Plain { number } => bits::write(data, 16, 32, number.into()),
            Self::Door { facility, number, check, .. } => {
                bits::write(data, 0, 16, facility.into());
                bits::write(data, 16, 16, number.into());
                data[4..6].copy_from_slice(&check);
            }
        }
        let fits = !matches!(self, Self::Door { facility: 0x4000.., .. });
        fits && Self::read(data) == *self
    }
}

/// Behind each eight bits from the third on is a zero, and nothing counts them.
fn write_radio_key(code: &mut Code, bytes: impl IntoIterator<Item = u8>) {
    code.set(0, 11, 0b011_1111_1110);
    for (at, byte) in bytes.into_iter().enumerate() {
        code.set(11 + 9 * at, 8, byte.into());
    }
}

/// The plain ones send 64 bits, and the others 96.
pub(super) fn close_radio_key(data: &Bytes, code: &mut Code) {
    let (length, facility, number, check) = match RadioKey::read(data) {
        RadioKey::Plain { number } => {
            let [a, b, c, d] = number.to_be_bytes();
            return write_radio_key(code, [0, 0, a, b, c, d]);
        }
        RadioKey::Door { length: RadioKeyLength::Bits26, facility, number, check } => (26, facility, number, check),
        RadioKey::Door { length: RadioKeyLength::Bits32, facility, number, check } => (32, facility, number, check),
    };
    let both = u64::from(facility) << 16 | u64::from(number);
    let half = (length - 2) / 2;
    let door = even_parity(both >> half) << (length - 1) | both << 1 | odd_parity(both & ((1 << half) - 1));
    let [a, b, c, d] = (door as u32).to_be_bytes();
    write_radio_key(code, [0x40 | length, 0, a, b, c, d, check[0], check[1]]);
}

pub(super) fn open_radio_key(code: &Code, data: &mut Bytes) -> bool {
    let byte = |at: usize| code.byte(11 + 9 * at);
    // The number of the bit that comes after each group, of those that every card of this length has.
    let is_framed = |groups: usize| (1..=groups).all(|group| !code.is_set(1 + 9 * group));
    let door = u32::from_be_bytes([byte(2), byte(3), byte(4), byte(5)]);
    match (code.get(13, 6), code.get(11, 2)) {
        (0, 0) => {
            bits::write(data, 16, 32, door.into());
            is_framed(6)
        }
        (length @ (26 | 32), 1) => {
            let facility = door >> 17 & if length == 26 { 0xFF } else { 0x3FFF };
            bits::write(data, 0, 16, facility.into());
            bits::write(data, 16, 16, (door >> 1 & 0xFFFF).into());
            data[4..6].copy_from_slice(&[byte(6), byte(7)]);
            is_framed(10)
        }
        _ => false,
    }
}

/// The digits are printed on the card, four bits for each.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Noralsy {
    /// Seven digits.
    pub digits: u32,
    /// The last two digits of the year it was made in.
    pub year: u8,
}

impl Noralsy {
    pub(super) fn read(data: &Bytes) -> Self {
        let digits = bits::read(data, 32, 12) << 16 | bits::read(data, 56, 16);
        Self { digits: digits as u32, year: bits::read(data, 44, 8) as u8 }
    }

    /// Two bits of the start differ between cards, and four before the last digits may be a mark. Nobody knows what they
    /// say, so these are what most cards have, as Proxmark3 does it in `client/src/cmdlfnoralsy.c`.
    pub(super) fn write(&self, data: &mut Bytes) -> bool {
        bits::write(data, 0, 32, 0xBB02_14FF);
        bits::write(data, 32, 12, (self.digits >> 16).into());
        bits::write(data, 44, 8, self.year.into());
        bits::write(data, 56, 16, (self.digits & 0xFFFF).into());
        data[9] = first_sum(data) << 4;
        data[9] |= second_sum(data);
        self.digits >> 28 == 0
    }

    /// The first cards are of the last century.
    pub fn is_before_2000(&self) -> bool {
        self.year > 0x60
    }

    pub(super) fn check(data: &Bytes) -> Check {
        Check { found: data[9].into(), right: (first_sum(data) << 4 | second_sum(data)).into() }
    }
}

fn digits_of(data: &[u8]) -> impl Iterator<Item = u8> {
    data.iter().flat_map(|byte| [byte >> 4, byte & 0xF])
}

fn first_sum(data: &Bytes) -> u8 {
    digits_of(&data[4..9]).fold(0, |sum, digit| sum ^ digit)
}

fn second_sum(data: &Bytes) -> u8 {
    digits_of(data).take(19).fold(0, |sum, digit| sum ^ digit)
}

pub(super) fn open_noralsy(code: &Code, data: &mut Bytes) -> bool {
    open_whole(code, data);
    let Check { found, right } = Noralsy::check(data);
    // The sums of nothing may add up too, and nothing is what the zeros of an InstaFob say when its number ends as this
    // card starts. Upstream takes those for a Noralsy. One with the start that they are known to have never sums up to zero.
    let is_blank = data[4..].iter().all(|byte| *byte == 0);
    found == right && !is_blank
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct InstaFob {
    /// The same in every fob, so upstream always sends it as [`MARK`](Self::MARK), whatever a file says.
    pub mark: u32,
    pub number: u32,
}

impl InstaFob {
    pub const MARK: u32 = 0x0010_7060;

    pub(super) fn read(data: &Bytes) -> Self {
        Self { mark: bits::read(data, 0, 32) as u32, number: bits::read(data, 32, 32) as u32 }
    }

    pub(super) fn write(&self, data: &mut Bytes) {
        bits::write(data, 0, 32, self.mark.into());
        bits::write(data, 32, 32, self.number.into());
    }
}

pub(super) fn close_instafob(data: &Bytes, code: &mut Code) {
    code.set(0, 32, InstaFob::MARK.into());
    code.set(32, 32, bits::read(data, 32, 32));
}

pub(super) fn open_instafob(code: &Code, data: &mut Bytes) -> bool {
    bits::write(data, 0, 64, code.get(0, 64));
    true
}
