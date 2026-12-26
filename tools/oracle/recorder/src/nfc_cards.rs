// SPDX-License-Identifier: GPL-3.0-only

//! Made-up cards of the protocols that Momentum only reads. They say as much as its readers ask, and no more.

use oxiflipper_oracle::{Answer, Heard};

/// What a card answers to a command, without what the frames around it add.
type Commands = Box<dyn FnMut(&[u8]) -> Option<Vec<u8>>>;

/// A command, and the parts of its answer. An answer can have more than one, and the reader asks for each of the others.
pub type Answers = &'static [(&'static str, &'static [&'static str])];

const UID: [u8; 7] = [0x04, 0x11, 0x22, 0x33, 0x44, 0x55, 0x80];
const VERSION: &str = "04112233445580001122334401 21";

fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02X}")).collect()
}

/// Spaces are only there to be read.
fn from_hex(text: &str) -> Vec<u8> {
    let digits: Vec<u8> = text.chars().filter_map(|c| c.to_digit(16)).map(|digit| digit as u8).collect();
    digits.chunks(2).map(|pair| pair[0] << 4 | pair[1]).collect()
}

fn with_crc(mut bytes: Vec<u8>, start: u16, end: u16) -> String {
    let crc = bytes.iter().fold(start, |crc, byte| {
        (0..8).fold(crc ^ u16::from(*byte), |crc, _| if crc & 1 == 1 { crc >> 1 ^ 0x8408 } else { crc >> 1 })
    });
    bytes.extend((crc ^ end).to_le_bytes());
    to_hex(&bytes)
}

pub fn frame_a(bytes: Vec<u8>) -> String {
    with_crc(bytes, 0x6363, 0)
}

fn frame_b(bytes: Vec<u8>) -> String {
    with_crc(bytes, 0xFFFF, 0xFFFF)
}

/// A card of ISO14443-4, of type A or B.
pub struct Card {
    commands: Commands,
    frame: fn(Vec<u8>) -> String,
    last: Answer,
}

impl Card {
    pub fn a(commands: impl FnMut(&[u8]) -> Option<Vec<u8>> + 'static) -> Self {
        Self { commands: Box::new(commands), frame: frame_a, last: Answer::Silence }
    }

    pub fn b() -> Self {
        Self { frame: frame_b, ..Self::a(|_| None) }
    }

    pub fn hears(&mut self, heard: &Heard<'_>) -> Answer {
        let [a, b, c, d, e, f, g] = UID;
        match heard.frame {
            "26/7" | "52/7" => return Answer::Frame("4403".into()),
            "9320" => return Answer::Frame(to_hex(&[0x88, a, b, c, 0x88 ^ a ^ b ^ c])),
            "9520" => return Answer::Frame(to_hex(&[d, e, f, g, d ^ e ^ f ^ g])),
            _ => {}
        }
        let frame = from_hex(heard.frame);
        let Some(end) = frame.len().checked_sub(2) else { return Answer::Silence };
        let answer = match &frame[..end] {
            // The reader did not understand, and asks for the last one again.
            [head] if head & 0xF6 == 0xB2 => return self.last.clone(),
            [0x93, 0x70, ..] => Some(vec![0x04]),
            [0x95, 0x70, ..] => Some(vec![0x20]),
            [0xE0, _] => Some(from_hex("06 75 77 81 02 80")),
            [0x05, 0x00, _] => Some(from_hex("50 11223344 01020304 007185")),
            [0x1D, ..] => Some(vec![0x00]),
            [0xC2] => Some(vec![0xC2]),
            // A block has a number, which is 0 or 1, and its answer has the same one.
            [head, command @ ..] if head & 0xE2 == 0x02 => {
                (self.commands)(command).map(|answer| [vec![*head], answer].concat())
            }
            _ => None,
        };
        self.last = answer.map_or(Answer::Silence, |answer| Answer::Frame((self.frame)(answer)));
        self.last.clone()
    }
}

/// A chip of NXP with its own commands: a DESFire, a MIFARE Plus or an NTAG 4xx.
///
/// `outside` is what it answers before an application is chosen, and `inside` after that. The status goes before the
/// answer, or after it when the command is wrapped as one of ISO7816.
pub fn native(outside: Answers, inside: Answers) -> impl FnMut(&[u8]) -> Option<Vec<u8>> {
    const DONE: u8 = 0x00;
    const NOT_KNOWN: u8 = 0x1C;
    const MORE: u8 = 0xAF;

    let mut chosen = outside;
    let mut parts: &[&str] = &[];
    move |command| {
        let (wrapped, command) = match command {
            [0x90, command, 0, 0, 0] => (true, vec![*command]),
            [0x90, command, 0, 0, _, data @ .., 0] => (true, [&[*command], data].concat()),
            command => (false, command.to_vec()),
        };
        if command[0] == 0x5A {
            chosen = inside;
        }
        if command != [MORE] {
            parts = chosen.iter().find(|(name, _)| from_hex(name) == command).map_or(&[], |(_, parts)| parts);
        }
        let (status, answer) = match parts {
            [] => (NOT_KNOWN, ""),
            [last] => (DONE, *last),
            [part, ..] => (MORE, *part),
        };
        parts = parts.get(1..).unwrap_or(&[]);
        let answer = from_hex(answer);
        Some(if wrapped { [answer, vec![0x91, status]].concat() } else { [vec![status], answer].concat() })
    }
}

pub const DESFIRE: Answers = &[
    ("60", &["04010101001805", "04010101041805", VERSION]),
    ("6E", &["001D00"]),
    ("45", &["0F01"]),
    ("64 00", &["10"]),
    ("6A", &["010203"]),
];

/// The application of [`DESFIRE`]. A file of each kind, one that needs a key, and one that comes in two parts.
pub const DESFIRE_APPLICATION: Answers = &[
    ("5A 010203", &[""]),
    ("45", &["0B02"]),
    ("64 00", &["10"]),
    ("64 01", &["11"]),
    ("6F", &["01 02 03 04 05"]),
    ("F5 01", &["00 00 00E0 080000"]),
    ("F5 02", &["01 03 1234 040000"]),
    ("F5 03", &["02 00 00E0 00000000 E8030000 05000000 01"]),
    ("F5 04", &["03 00 00E0 040000 030000 020000"]),
    ("F5 05", &["00 00 00E0 200000"]),
    ("BD 01 000000 080000", &["0102030405060708"]),
    ("6C 03", &["2A000000"]),
    ("BB 04 000000 040000", &["11121314"]),
    ("BD 05 000000 200000", &["000102030405060708090A0B0C0D0E0F1011121314151617", "18191A1B1C1D1E1F"]),
];

pub const NTAG_424: Answers =
    &[("60", &["04040230001105", "04040201021105", "04 11 22 33 44 55 80 00 11 22 33 44 01 21"])];

pub const PLUS: Answers = &[("60", &["04 02 01 11 00 16 04", "04 02 01 01 01 16 04", VERSION])];

/// A bank card that nobody has: its number is made of zeros.
pub fn bank(command: &[u8]) -> Option<Vec<u8>> {
    const NOT_FOUND: &str = "6A82";
    let answer = match command {
        // Which applications does it have?
        [0x00, 0xA4, 0x04, 0x00, 0x0E, ..] => {
            "6F 1E 84 0E 325041592E5359532E4444463031 A5 0C BF0C 09 61 07 4F 05 A000000003 9000"
        }
        [0x00, 0xA4, 0x04, 0x00, 0x05, ..] => {
            "6F 2C 84 05 A000000003 A5 23 50 07 4D414445205550 87 01 01 9F38 0C 9F6604 9F0206 9F3704 9F1A02 5F2D 02 \
             7074 BF0C 05 9F4D 02 0B02 9000"
        }
        [0x80, 0xA8, ..] => "77 0A 82 02 2000 94 04 10010200 9000",
        [0x00, 0xB2, 0x01, 0x14, ..] => "70 0F 5F20 0C 4E4F424F44592F41 5420414C 9000",
        [0x00, 0xB2, 0x02, 0x14, ..] => "70 1A 5A 08 0000000000000000 5F24 03 301231 5F28 02 0076 5F25 03 250101 9000",
        [0x00, 0xB2, 0x01, 0x5C, ..] => "000000001050 0076 0986 261225 0001 9000",
        [0x00, 0xB2, 0x02, 0x5C, ..] => "000000000199 0076 0986 261224 0002 9000",
        // How the lines of the log are made.
        [0x80, 0xCA, 0x9F, 0x4F, ..] => "9F4F 0E 9F0206 9F1A02 5F2A02 9A03 9F3602 9000",
        [0x80, 0xCA, 0x9F, 0x13, ..] => "9F13 02 0007 9000",
        [0x80, 0xCA, 0x9F, 0x17, ..] => "9F17 01 03 9000",
        _ => NOT_FOUND,
    };
    Some(from_hex(answer))
}

/// A ticket with 16 blocks and no protection.
pub fn st25tb(heard: &Heard<'_>) -> Answer {
    let frame = from_hex(heard.frame);
    let answer = match frame.as_slice() {
        [0x06, 0x00, ..] | [0x0E, 0x5A, ..] => vec![0x5A],
        // The UID says what chip it is, and comes from the end to the start.
        [0x0B, ..] => from_hex("66554433 2211 02D0"),
        [0x08, 0xFF, ..] => vec![0xFF; 4],
        [0x08, block, ..] if *block < 16 => vec![*block, 1, 2, 3],
        _ => return Answer::Silence,
    };
    Answer::Frame(frame_b(answer))
}

/// A FeliCa Lite-S whose blocks are all zeros, but for the one that says what may be done with the others.
pub fn felica(heard: &Heard<'_>) -> Answer {
    const ID: &str = "01FE 010203040506";
    let frame = from_hex(heard.frame);
    let answer = match frame.as_slice() {
        [_, 0x00, ..] => format!("12 01 {ID} 00F1000000014300"),
        // One block, from the service that reads without a key.
        [0x10, 0x06, .., 0x80, 0x88, _, _] => {
            format!("1D 07 {ID} 0000 01 FFFFFF01070000000000000000000000")
        }
        [0x10, 0x06, .., 0x80, 0xA0, _, _] => format!("0C 07 {ID} 01B1"),
        [0x10, 0x06, ..] => format!("1D 07 {ID} 0000 01 00000000000000000000000000000000"),
        _ => return Answer::Silence,
    };
    let mut answer = from_hex(&answer);
    let crc = answer.iter().fold(0_u16, |crc, byte| {
        let step = |crc: u16| if crc & 0x8000 == 0 { crc << 1 } else { crc << 1 ^ 0x1021 };
        (0..8).fold(crc ^ u16::from(*byte) << 8, |crc, _| step(crc))
    });
    answer.extend(crc.to_be_bytes());
    Answer::Frame(to_hex(&answer))
}
