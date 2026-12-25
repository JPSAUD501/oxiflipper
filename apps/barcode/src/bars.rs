// SPDX-License-Identifier: GPL-3.0-only

//! From the data to the bars. The tables are those of Momentum's app, which reads the last three from the card.

use oxiflipper_design::Line;

/// In the order of Momentum's app.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    UpcA,
    Ean8,
    Ean13,
    Code39,
    Code128,
    Code128C,
    Codabar,
}

/// Why the data makes no code of this kind.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Wrong {
    /// It has a letter that the kind does not have, too many of them or too few.
    Data,
    /// The last digit is worked out from the others, and it should be this one.
    CheckDigit(u8),
}

/// As many dots as the display is long.
pub const ROOM: usize = 128;

/// The dots across the bars.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Bars {
    /// From the lowest bit. Those past [`ROOM`] are only counted.
    dots: u128,
    width: usize,
}

const UPC_LEFT: [u16; 10] =
    [0b0001101, 0b0011001, 0b0010011, 0b0111101, 0b0100011, 0b0110001, 0b0101111, 0b0111011, 0b0110111, 0b0001011];
/// Which of the six digits on the left are the other way round. It says the first of the 13.
const EAN_FIRST: [u8; 10] =
    [0b000000, 0b001011, 0b001101, 0b001110, 0b010011, 0b011001, 0b011100, 0b010101, 0b010110, 0b011010];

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
const START_B: usize = 104;
const START_C: usize = 105;

impl Kind {
    pub const ALL: [Self; 7] =
        [Self::UpcA, Self::Ean8, Self::Ean13, Self::Code39, Self::Code128, Self::Code128C, Self::Codabar];

    /// The same in every language, and in the files.
    pub const fn name(self) -> &'static str {
        match self {
            Self::UpcA => "UPC-A",
            Self::Ean8 => "EAN-8",
            Self::Ean13 => "EAN-13",
            Self::Code39 => "CODE-39",
            Self::Code128 => "CODE-128",
            Self::Code128C => "CODE-128C",
            Self::Codabar => "Codabar",
        }
    }

    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.name() == name)
    }

    /// The data as the code has it: with its check digit, and in capitals where there are no others.
    pub fn complete(self, data: &str) -> Result<Line, Wrong> {
        let digits = match self {
            Self::UpcA => 11,
            Self::Ean8 => 7,
            Self::Ean13 => 12,
            // A star begins the code and another one ends it. As in Momentum, a file may have them or leave them out.
            Self::Code39 => {
                let data = data.strip_prefix('*').unwrap_or(data);
                let data = data.strip_suffix('*').unwrap_or(data);
                return spell(data, |letter| letter != b'*' && has(&CODE_39, letter));
            }
            Self::Code128 => {
                let is_all = !data.is_empty() && data.bytes().all(|letter| matches!(letter, b' '..=b'~'));
                return if is_all { Ok(line(data)) } else { Err(Wrong::Data) };
            }
            Self::Code128C => {
                let is_pairs = !data.is_empty() && data.len().is_multiple_of(2);
                let is_all = is_pairs && data.bytes().all(|digit| digit.is_ascii_digit());
                return if is_all { Ok(line(data)) } else { Err(Wrong::Data) };
            }
            Self::Codabar => {
                let text = spell(data, |letter| has(&CODABAR, letter))?;
                let (ends, middle) = (|letter: char| matches!(letter, 'A'..='D'), text.as_str());
                let inside = middle.strip_prefix(ends).and_then(|rest| rest.strip_suffix(ends));
                return if inside.is_some_and(|inside| !inside.contains(ends)) { Ok(text) } else { Err(Wrong::Data) };
            }
        };
        if !data.bytes().all(|digit| digit.is_ascii_digit()) || !(digits..=digits + 1).contains(&data.len()) {
            return Err(Wrong::Data);
        }
        let (given, last) = data.split_at(digits);
        // From the last one back, every other digit counts three times.
        let sum =
            given.bytes().rev().zip([3, 1].into_iter().cycle()).map(|(digit, times)| u32::from(digit - b'0') * times);
        let check = (10 - sum.sum::<u32>() % 10) % 10;
        let whole = Line::from_format(format_args!("{given}{check}"));
        if last.is_empty() || whole.as_str() == data { Ok(whole) } else { Err(Wrong::CheckDigit(check as u8)) }
    }
}

fn line(text: &str) -> Line {
    Line::from_format(format_args!("{text}"))
}

fn has(table: &[(u8, u16)], letter: u8) -> bool {
    table.iter().any(|(other, _)| *other == letter)
}

/// In capitals, when every letter is one of these.
fn spell(data: &str, is_there: impl Fn(u8) -> bool) -> Result<Line, Wrong> {
    let mut text = Line::default();
    let is_all = data
        .chars()
        .map(|letter| letter.to_ascii_uppercase())
        .all(|letter| u8::try_from(letter).is_ok_and(&is_there) && text.push(letter));
    if is_all && !data.is_empty() { Ok(text) } else { Err(Wrong::Data) }
}

impl Bars {
    /// `data` is as [`Kind::complete`] gives it.
    pub fn new(kind: Kind, data: &str) -> Self {
        let mut bars = Self { dots: 0, width: 0 };
        let digits = || data.bytes().map(|digit| usize::from(digit.saturating_sub(b'0')) % 10);
        match kind {
            // It is an EAN-13 that starts with 0.
            Kind::UpcA => bars.add_ean(0, digits(), 6),
            Kind::Ean13 => bars.add_ean(EAN_FIRST[digits().next().unwrap_or(0)], digits().skip(1), 6),
            Kind::Ean8 => bars.add_ean(0, digits(), 4),
            Kind::Code39 => {
                let all = core::iter::once(b'*').chain(data.bytes()).chain(core::iter::once(b'*'));
                bars.add_wide(&CODE_39, 9, all);
            }
            Kind::Codabar => bars.add_wide(&CODABAR, 7, data.bytes()),
            Kind::Code128 => bars.add_128(START_B, data.bytes().map(|letter| usize::from(letter.saturating_sub(b' ')))),
            Kind::Code128C => {
                let pair =
                    |pair: &[u8]| pair.iter().fold(0, |sum, digit| 10 * sum + usize::from(digit.saturating_sub(b'0')));
                bars.add_128(START_C, data.as_bytes().chunks(2).map(pair));
            }
        }
        bars
    }

    pub const fn width(&self) -> usize {
        self.width
    }

    pub const fn is_dark(&self, at: usize) -> bool {
        at < ROOM && self.dots >> at & 1 == 1
    }

    fn add(&mut self, is_dark: bool, count: usize) {
        for _ in 0..count {
            if self.width < ROOM {
                self.dots |= u128::from(is_dark) << self.width;
            }
            self.width += 1;
        }
    }

    /// From the highest bit.
    fn add_bits(&mut self, bits: u16, count: usize) {
        (0..count).rev().for_each(|bit| self.add(bits >> bit & 1 == 1, 1));
    }

    fn add_ean(&mut self, turned: u8, digits: impl Iterator<Item = usize>, half: usize) {
        self.add_bits(0b101, 3);
        for (at, digit) in digits.enumerate() {
            if at == half {
                self.add_bits(0b01010, 5);
            }
            let left = UPC_LEFT[digit];
            // On the right dark is clear, and one that is turned is that from its end.
            let right = !left & 0x7f;
            let is_turned = at < half && turned >> (half - 1 - at) & 1 == 1;
            let bits = if is_turned {
                (right << 9).reverse_bits()
            } else if at < half {
                left
            } else {
                right
            };
            self.add_bits(bits, 7);
        }
        self.add_bits(0b101, 3);
    }

    fn add_wide(&mut self, table: &[(u8, u16)], count: usize, letters: impl Iterator<Item = u8>) {
        for letter in letters {
            if self.width > 0 {
                self.add(false, 1);
            }
            let widths = table.iter().find(|(other, _)| *other == letter).map_or(0, |(_, widths)| *widths);
            for at in 0..count {
                let is_wide = widths >> (count - 1 - at) & 1 == 1;
                self.add(at % 2 == 0, if is_wide { 3 } else { 1 });
            }
        }
    }

    fn add_128(&mut self, start: usize, values: impl Iterator<Item = usize>) {
        let mut sum = start;
        self.add_bits(CODE_128[start], 11);
        for (value, at) in values.zip(1..) {
            sum += value * at;
            self.add_bits(CODE_128[value % 103], 11);
        }
        self.add_bits(CODE_128[sum % 103], 11);
        self.add_bits(0b1100011101011, 13);
    }
}
