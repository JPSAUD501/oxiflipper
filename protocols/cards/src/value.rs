// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_stays::Stays;

use core::fmt;

/// An amount in the smallest unit of its currency.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Money {
    pub amount: i32,
    pub currency: Currency,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Currency {
    AustralianDollar,
    Euro,
    HongKongDollar,
    Shekel,
    Won,
    Yen,
    Yuan,
    UsDollar,
}

impl Currency {
    /// The three letters of ISO 4217.
    pub const fn code(self) -> &'static str {
        match self {
            Self::AustralianDollar => "AUD",
            Self::Euro => "EUR",
            Self::HongKongDollar => "HKD",
            Self::Shekel => "ILS",
            Self::Won => "KRW",
            Self::Yen => "JPY",
            Self::Yuan => "CNY",
            Self::UsDollar => "USD",
        }
    }

    /// How many digits come after the point.
    pub const fn decimals(self) -> u8 {
        match self {
            Self::Won | Self::Yen => 0,
            _ => 2,
        }
    }

    pub(crate) const fn of(self, amount: i32) -> Money {
        Money { amount, currency: self }
    }
}

/// The number that is printed on a card, in the groups in which it is printed.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Number {
    digits: [u8; Self::MOST],
    /// How many digits each has. Those after the last one have none.
    groups: [u8; Self::GROUPS],
}

impl Number {
    pub const MOST: usize = 20;
    const GROUPS: usize = 6;

    /// The last digits of a number, as many as there are in the groups.
    pub(crate) fn new(mut number: u64, groups: &'static [u8]) -> Self {
        let groups = Self::groups(groups);
        let count = groups.into_iter().map(usize::from).sum::<usize>();
        let mut digits = [0; Self::MOST];
        for digit in digits[..count].iter_mut().rev() {
            *digit = (number % 10) as u8;
            number /= 10;
        }
        Self { digits, groups }
    }

    /// From bytes with two digits each. None is when one is not a digit.
    pub(crate) fn of_decimal(bytes: &[u8], groups: &'static [u8]) -> Option<Self> {
        let mut digits = [0; Self::MOST];
        for (at, digit) in digits.iter_mut().take(bytes.len() * 2).enumerate() {
            *digit = bytes[at / 2] >> (if at % 2 == 0 { 4 } else { 0 }) & 0x0F;
        }
        digits.iter().all(|digit| *digit < 10).then_some(Self { digits, groups: Self::groups(groups) })
    }

    fn groups(groups: &'static [u8]) -> [u8; Self::GROUPS] {
        core::array::from_fn(|at| groups.get(at).copied().unwrap_or(0))
    }

    pub fn digits(&self) -> &[u8] {
        &self.digits[..self.groups.into_iter().map(usize::from).sum()]
    }

    /// Without spaces, for whoever wants to look it up.
    pub fn plain(&self) -> impl fmt::Display {
        struct Plain<'a>(&'a [u8]);
        impl fmt::Display for Plain<'_> {
            fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
                self.0.iter().try_for_each(|digit| write!(out, "{digit}"))
            }
        }
        Plain(self.digits())
    }
}

impl fmt::Display for Number {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut left = self.digits();
        for (at, group) in self.groups.into_iter().filter(|group| *group > 0).enumerate() {
            if at > 0 {
                out.write_str(" ")?;
            }
            let (now, rest) = left.split_at(group.into());
            now.iter().try_for_each(|digit| write!(out, "{digit}"))?;
            left = rest;
        }
        Ok(())
    }
}
