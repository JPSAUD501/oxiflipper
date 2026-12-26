// SPDX-License-Identifier: GPL-3.0-only

use core::fmt::Write as _;

use oxiflipper_design::Line;

/// What the digits of a whole number stand for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Base {
    Decimal,
    Hexadecimal,
    Binary,
}

impl Base {
    pub const ALL: [Self; 3] = [Self::Decimal, Self::Hexadecimal, Self::Binary];

    pub const fn radix(self) -> u8 {
        match self {
            Self::Decimal => 10,
            Self::Hexadecimal => 16,
            Self::Binary => 2,
        }
    }

    /// The same three letters in both languages.
    pub const fn short(self) -> &'static str {
        match self {
            Self::Decimal => "DEC",
            Self::Hexadecimal => "HEX",
            Self::Binary => "BIN",
        }
    }

    /// A binary number is in groups of four, each of them a digit of the hexadecimal one.
    pub fn text(self, value: u64) -> Line {
        let mut text = Line::default();
        // It cannot be full: 64 digits and 15 spaces are less than a line.
        let _ = match self {
            Self::Decimal => write!(text, "{value}"),
            Self::Hexadecimal => write!(text, "{value:X}"),
            Self::Binary => (0..value.max(1).ilog2() / 4 + 1).rev().try_for_each(|group| {
                let bits = value >> (4 * group) & 0xf;
                let is_first = text.as_str().is_empty();
                if is_first { write!(text, "{bits:b}") } else { write!(text, " {bits:04b}") }
            }),
        };
        text
    }

    /// The number with one more digit at its end. None when it is no digit of this base, or when that is too much for
    /// this many bits.
    pub fn push(self, value: u64, digit: u8, bits: u32) -> Option<u64> {
        let radix = self.radix();
        let next = value.checked_mul(radix.into())?.checked_add(digit.into())?;
        (digit < radix && next <= u64::MAX >> (64 - bits)).then_some(next)
    }

    /// The number without its last digit.
    pub const fn pop(self, value: u64) -> u64 {
        value / self.radix() as u64
    }

    /// The number that a text says.
    pub fn read(self, text: &str, bits: u32) -> Option<u64> {
        let value = u64::from_str_radix(text, self.radix().into()).ok()?;
        (value <= u64::MAX >> (64 - bits)).then_some(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_binary_number_is_in_groups_of_four() {
        for (value, text) in [
            (0, "0"),
            (1, "1"),
            (5, "101"),
            (15, "1111"),
            (16, "1 0000"),
            (0x1_0F, "1 0000 1111"),
            (u64::MAX, ["1111"; 16].join(" ").as_str()),
        ] {
            assert_eq!(Base::Binary.text(value).as_str(), text);
        }
    }

    #[test]
    fn a_number_ends_at_its_bits() {
        let (max, last) = (u64::MAX / 10, 5);
        assert_eq!(Base::Decimal.push(max, last, 64), Some(u64::MAX));
        assert_eq!(Base::Decimal.push(max, last + 1, 64), None);
        assert_eq!(Base::Hexadecimal.push(0xfff_ffff, 15, 32), Some(0xffff_ffff));
        assert_eq!(Base::Hexadecimal.push(0x1000_0000, 0, 32), None);
        assert_eq!(Base::Binary.push(1, 2, 64), None);
    }
}
