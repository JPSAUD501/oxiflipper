// SPDX-License-Identifier: GPL-3.0-only

//! From the data to the bars.

use oxiflipper_design::Line;

use crate::table::Table;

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
    pub fn complete(self, data: &str, table: &Table) -> Result<Line, Wrong> {
        let digits = match self {
            Self::UpcA => 11,
            Self::Ean8 => 7,
            Self::Ean13 => 12,
            // A star begins the code and another one ends it. As in Momentum, a file may have them or leave them out.
            Self::Code39 => {
                let data = data.strip_prefix('*').unwrap_or(data);
                let data = data.strip_suffix('*').unwrap_or(data);
                return spell(data, |letter| letter != b'*' && table.bits(letter.into()).is_some());
            }
            Self::Code128 => {
                let is_all = !data.is_empty() && data.bytes().all(|letter| table.value(letter).is_some());
                return if is_all { Ok(line(data)) } else { Err(Wrong::Data) };
            }
            Self::Code128C => {
                let is_pairs = !data.is_empty() && data.len().is_multiple_of(2);
                let is_all = is_pairs && data.bytes().all(|digit| digit.is_ascii_digit());
                return if is_all { Ok(line(data)) } else { Err(Wrong::Data) };
            }
            Self::Codabar => {
                let text = spell(data, |letter| table.bits(letter.into()).is_some())?;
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
    /// `data` is as [`Kind::complete`] gives it, with the same table.
    pub fn new(kind: Kind, data: &str, table: &Table) -> Self {
        let mut bars = Self { dots: 0, width: 0 };
        let digits = || data.bytes().map(|digit| usize::from(digit.saturating_sub(b'0')) % 10);
        match kind {
            // It is an EAN-13 that starts with 0.
            Kind::UpcA => bars.add_ean(0, digits(), 6),
            Kind::Ean13 => bars.add_ean(EAN_FIRST[digits().next().unwrap_or(0)], digits().skip(1), 6),
            Kind::Ean8 => bars.add_ean(0, digits(), 4),
            Kind::Code39 => {
                let all = core::iter::once(b'*').chain(data.bytes()).chain(core::iter::once(b'*'));
                bars.add_wide(table, 9, all);
            }
            Kind::Codabar => bars.add_wide(table, 7, data.bytes()),
            Kind::Code128 => bars.add_128(table, START_B, data.bytes().filter_map(|letter| table.value(letter))),
            Kind::Code128C => {
                let pair =
                    |pair: &[u8]| pair.iter().fold(0, |sum, digit| 10 * sum + usize::from(digit.saturating_sub(b'0')));
                bars.add_128(table, START_C, data.as_bytes().chunks(2).map(pair));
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

    fn add_wide(&mut self, table: &Table, count: usize, letters: impl Iterator<Item = u8>) {
        for letter in letters {
            if self.width > 0 {
                self.add(false, 1);
            }
            let widths = table.bits(letter.into()).unwrap_or(0);
            for at in 0..count {
                let is_wide = widths >> (count - 1 - at) & 1 == 1;
                self.add(at % 2 == 0, if is_wide { 3 } else { 1 });
            }
        }
    }

    fn add_128(&mut self, table: &Table, start: usize, values: impl Iterator<Item = usize>) {
        let mut sum = start;
        let mut add = |value| self.add_bits(table.bits(value).unwrap_or(0), 11);
        add(start);
        for (value, at) in values.zip(1..) {
            sum += value * at;
            add(value);
        }
        add(sum % 103);
        self.add_bits(0b1100011101011, 13);
    }
}
