// SPDX-License-Identifier: GPL-3.0-only

//! What readers send to the box that opens the door: a number of bits, whose meaning is up to whoever ordered the cards.

use crate::code::{even_parity, odd_parity};

/// The bits that a card has for the door. Bit 0 is the first one.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Wiegand {
    length: u8,
    bits: u64,
}

/// What most formats have. The numbers are the ones that are printed on the card.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Numbers {
    /// The site that the card is for. Some formats do not have it.
    pub facility: Option<u32>,
    pub number: u64,
}

/// The formats that many makers share. Two of them have the same length, so a card can fit both.
///
/// Read in Proxmark3, `client/src/wiegand_formats.c`. Upstream knows the first one only.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Format {
    /// 26 bits: 8 for the site and 16 for the card.
    H10301,
    /// 34 bits: 16 and 16.
    H10306,
    /// 35 bits: 12 and 20.
    Corporate1000,
    /// 37 bits: 16 and 19.
    H10304,
    /// 37 bits, and all of them are the number of the card.
    H10302,
}

/// Where a field is, and how many bits it has.
type Field = (u32, u32);

impl Wiegand {
    /// None when the number has more bits than the length says.
    pub const fn new(length: u8, bits: u64) -> Option<Self> {
        if length < 64 && bits >> length == 0 { Some(Self { length, bits }) } else { None }
    }

    pub const fn length(&self) -> u8 {
        self.length
    }

    /// As one number, the last bit being the lowest.
    pub const fn bits(&self) -> u64 {
        self.bits
    }

    const fn get(&self, (from, count): Field) -> u64 {
        self.bits >> (self.length as u32 - from - count) & ((1 << count) - 1)
    }

    /// Reads fields that a maker has in a format of its own.
    pub(crate) const fn numbers(&self, facility: Field, number: Field) -> Numbers {
        Numbers { facility: Some(self.get(facility) as u32), number: self.get(number) }
    }

    /// The first bit makes the ones of the first half even, and the last bit those of the second half odd. When the
    /// number of bits between them is odd, both halves have the one in the middle.
    const fn halves(&self) -> u64 {
        let last = self.length as u32 - 1;
        let half = (last - 1).div_ceil(2);
        even_parity(self.get((1, half))) << last | odd_parity(self.get((last - half, half)))
    }

    pub(crate) const fn has_halves(&self) -> bool {
        self.bits & (1 << (self.length - 1) | 1) == self.halves()
    }

    /// The formats that these bits fit, parity and all.
    pub fn formats(self) -> impl Iterator<Item = (Format, Numbers)> {
        Format::ALL.into_iter().filter_map(move |format| Some((format, format.read(&self)?)))
    }
}

impl Format {
    pub const ALL: [Self; 5] = [Self::H10301, Self::H10306, Self::Corporate1000, Self::H10304, Self::H10302];

    pub const fn length(self) -> u8 {
        self.layout().0
    }

    const fn layout(self) -> (u8, Option<Field>, Field) {
        match self {
            Self::H10301 => (26, Some((1, 8)), (9, 16)),
            Self::H10306 => (34, Some((1, 16)), (17, 16)),
            Self::Corporate1000 => (35, Some((2, 12)), (14, 20)),
            Self::H10304 => (37, Some((1, 16)), (17, 19)),
            Self::H10302 => (37, None, (1, 35)),
        }
    }

    /// None when the length is another one, or a parity is wrong.
    pub fn read(self, wiegand: &Wiegand) -> Option<Numbers> {
        let (length, facility, number) = self.layout();
        if wiegand.length != length {
            return None;
        }
        let numbers =
            Numbers { facility: facility.map(|field| wiegand.get(field) as u32), number: wiegand.get(number) };
        (self.write(numbers) == Some(*wiegand)).then_some(numbers)
    }

    /// None when a number does not fit, or there is a site where the format has no place for it.
    pub fn write(self, numbers: Numbers) -> Option<Wiegand> {
        let (length, facility, number) = self.layout();
        let put = |(from, count): Field, value: u64| {
            (value >> count == 0).then_some(value << (u32::from(length) - from - count))
        };
        let site = match (facility, numbers.facility) {
            (Some(field), Some(value)) => put(field, value.into())?,
            (None, None) => 0,
            _ => return None,
        };
        let mut wiegand = Wiegand { length, bits: site | put(number, numbers.number)? };
        if self == Self::Corporate1000 {
            // Two of every three bits, from both ends, and then all of them.
            wiegand.bits |= even_parity(wiegand.bits & 0x1_B6DB_6DB6) << 33;
            wiegand.bits |= odd_parity(wiegand.bits & 0x3_6DB6_DB6C);
            wiegand.bits |= odd_parity(wiegand.bits) << 34;
        } else {
            wiegand.bits |= wiegand.halves();
        }
        Some(wiegand)
    }
}
