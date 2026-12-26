// SPDX-License-Identifier: GPL-3.0-only

//! What stands for each letter. Momentum's app has it in files on the card, where a person can change it or add to it.
//! What such a file says wins over what is here, and what it does not say is as it is here.

use oxiflipper_design::Line;
use oxiflipper_kit::Files;

use crate::bars::Kind;

/// Where Momentum unpacks the files of its app.
const FOLDER: &str = "/ext/apps_assets/barcode_app/";
const NO_VALUE: u8 = u8::MAX;

pub struct Table {
    /// Of a letter, or in CODE-128 of a value. None of them is all clear, so 0 is that there is none.
    bits: [u16; 128],
    /// Of a letter in CODE-128.
    values: [u8; 128],
}

impl Table {
    pub fn of(kind: Kind) -> Self {
        let mut table = Self { bits: [0; 128], values: [NO_VALUE; 128] };
        match kind {
            Kind::Code39 => CODE_39.iter().for_each(|(letter, bits)| table.bits[usize::from(*letter)] = *bits),
            Kind::Codabar => CODABAR.iter().for_each(|(letter, bits)| table.bits[usize::from(*letter)] = *bits),
            Kind::Code128 | Kind::Code128C => {
                table.bits[..CODE_128.len()].copy_from_slice(&CODE_128);
                table.values[usize::from(b' ')..=usize::from(b'~')].iter_mut().zip(0..).for_each(|(to, at)| *to = at);
            }
            Kind::UpcA | Kind::Ean8 | Kind::Ean13 => {}
        }
        table
    }

    /// With what the card says of this kind. When there is no file, or the app may not read it, it is as [`Table::of`].
    pub fn on_card(kind: Kind, files: &mut dyn Files) -> Self {
        let mut table = Self::of(kind);
        let (name, width) = match kind {
            Kind::Code39 => ("code39", 9),
            Kind::Codabar => ("codabar", 7),
            Kind::Code128 => ("code128", 11),
            Kind::Code128C => ("code128c", 11),
            Kind::UpcA | Kind::Ean8 | Kind::Ean13 => return table,
        };
        let file = Line::from_format(format_args!("{FOLDER}{name}_encodings.txt"));
        let (mut line, mut length, mut from) = ([0; 32], 0, 0);
        loop {
            let mut piece = [0; 128];
            let count = files.read(file.as_str(), from, &mut piece).unwrap_or(0);
            for byte in piece[..count].iter().copied().chain((count == 0).then_some(b'\n')) {
                if byte == b'\n' {
                    table.take(kind, width, str::from_utf8(&line[..length]).unwrap_or(""));
                    length = 0;
                } else if let Some(place) = line.get_mut(length) {
                    *place = byte;
                    length += 1;
                }
            }
            if count == 0 {
                return table;
            }
            from += count as u32;
        }
    }

    /// `A: 100001001`. In CODE-128 there is first `A: 033`, and then `033: 10100011000`.
    fn take(&mut self, kind: Kind, width: usize, line: &str) {
        // The letter can be a colon or a space.
        let Some((key, value)) = line.trim_end_matches('\r').rsplit_once(": ") else { return };
        let letter = match key.as_bytes() {
            [letter] => Some(usize::from(*letter)),
            // A line that starts with it is not for the program.
            b"H#" => Some(usize::from(b'#')),
            _ => None,
        };
        if kind == Kind::Code128
            && let Some(letter) = letter
        {
            if let (Some(to), Ok(value @ ..=102)) = (self.values.get_mut(letter), value.parse()) {
                *to = value;
            }
            return;
        }
        let place = if matches!(kind, Kind::Code128 | Kind::Code128C) { key.parse().ok() } else { letter };
        let bits = u16::from_str_radix(value, 2).ok().filter(|_| value.len() == width);
        if let Some((to, bits)) = place.and_then(|place| self.bits.get_mut(place)).zip(bits) {
            *to = bits;
        }
    }

    pub fn bits(&self, place: usize) -> Option<u16> {
        self.bits.get(place).copied().filter(|bits| *bits != 0)
    }

    pub fn value(&self, letter: u8) -> Option<usize> {
        self.values.get(usize::from(letter)).filter(|value| **value != NO_VALUE).map(|value| usize::from(*value))
    }
}

/// Bars and spaces by turns, and a 1 for a wide one.
const CODE_39: [(u8, u16); 44] = [
    (b'0', 0b000110100),
    (b'1', 0b100100001),
    (b'2', 0b001100001),
    (b'3', 0b101100000),
    (b'4', 0b000110001),
    (b'5', 0b100110000),
    (b'6', 0b001110000),
    (b'7', 0b000100101),
    (b'8', 0b100100100),
    (b'9', 0b001100100),
    (b'A', 0b100001001),
    (b'B', 0b001001001),
    (b'C', 0b101001000),
    (b'D', 0b000011001),
    (b'E', 0b100011000),
    (b'F', 0b001011000),
    (b'G', 0b000001101),
    (b'H', 0b100001100),
    (b'I', 0b001001100),
    (b'J', 0b000011100),
    (b'K', 0b100000011),
    (b'L', 0b001000011),
    (b'M', 0b101000010),
    (b'N', 0b000010011),
    (b'O', 0b100010010),
    (b'P', 0b001010010),
    (b'Q', 0b000000111),
    (b'R', 0b100000110),
    (b'S', 0b001000110),
    (b'T', 0b000010110),
    (b'U', 0b110000001),
    (b'V', 0b011000001),
    (b'W', 0b111000000),
    (b'X', 0b010010001),
    (b'Y', 0b110010000),
    (b'Z', 0b011010000),
    (b'-', 0b010000101),
    (b'.', 0b110000100),
    (b' ', 0b011000100),
    (b'*', 0b010010100),
    (b'$', 0b010101000),
    (b'/', 0b010100010),
    (b'+', 0b010001010),
    (b'%', 0b000101010),
];

/// The same. The last four are for both ends.
const CODABAR: [(u8, u16); 20] = [
    (b'0', 0b0000011),
    (b'1', 0b0000110),
    (b'2', 0b0001001),
    (b'3', 0b1100000),
    (b'4', 0b0010010),
    (b'5', 0b1000010),
    (b'6', 0b0100001),
    (b'7', 0b0100100),
    (b'8', 0b0110000),
    (b'9', 0b1001000),
    (b'-', 0b0001100),
    (b'$', 0b0011000),
    (b':', 0b1000101),
    (b'/', 0b1010001),
    (b'.', 0b1010100),
    (b'+', 0b0010101),
    (b'A', 0b0011010),
    (b'B', 0b0101001),
    (b'C', 0b0001011),
    (b'D', 0b0001110),
];

const CODE_128: [u16; 106] = [
    0b11011001100,
    0b11001101100,
    0b11001100110,
    0b10010011000,
    0b10010001100,
    0b10001001100,
    0b10011001000,
    0b10011000100,
    0b10001100100,
    0b11001001000,
    0b11001000100,
    0b11000100100,
    0b10110011100,
    0b10011011100,
    0b10011001110,
    0b10111001100,
    0b10011101100,
    0b10011100110,
    0b11001110010,
    0b11001011100,
    0b11001001110,
    0b11011100100,
    0b11001110100,
    0b11101101110,
    0b11101001100,
    0b11100101100,
    0b11100100110,
    0b11101100100,
    0b11100110100,
    0b11100110010,
    0b11011011000,
    0b11011000110,
    0b11000110110,
    0b10100011000,
    0b10001011000,
    0b10001000110,
    0b10110001000,
    0b10001101000,
    0b10001100010,
    0b11010001000,
    0b11000101000,
    0b11000100010,
    0b10110111000,
    0b10110001110,
    0b10001101110,
    0b10111011000,
    0b10111000110,
    0b10001110110,
    0b11101110110,
    0b11010001110,
    0b11000101110,
    0b11011101000,
    0b11011100010,
    0b11011101110,
    0b11101011000,
    0b11101000110,
    0b11100010110,
    0b11101101000,
    0b11101100010,
    0b11100011010,
    0b11101111010,
    0b11001000010,
    0b11110001010,
    0b10100110000,
    0b10100001100,
    0b10010110000,
    0b10010000110,
    0b10000101100,
    0b10000100110,
    0b10110010000,
    0b10110000100,
    0b10011010000,
    0b10011000010,
    0b10000110100,
    0b10000110010,
    0b11000010010,
    0b11001010000,
    0b11110111010,
    0b11000010100,
    0b10001111010,
    0b10100111100,
    0b10010111100,
    0b10010011110,
    0b10111100100,
    0b10011110100,
    0b10011110010,
    0b11110100100,
    0b11110010100,
    0b11110010010,
    0b11011011110,
    0b11011110110,
    0b11110110110,
    0b10101111000,
    0b10100011110,
    0b10001011110,
    0b10111101000,
    0b10111100010,
    0b11110101000,
    0b11110100010,
    0b10111011110,
    0b10111101110,
    0b11101011110,
    0b11110101110,
    0b11010000100,
    0b11010010000,
    0b11010011100,
];
