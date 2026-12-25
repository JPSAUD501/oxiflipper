// SPDX-License-Identifier: GPL-3.0-only

//! Where a person may send. Nothing here says so on its own authority: the bands are the ones that upstream has for each
//! country, and the person can widen them in a file of their card, at their own risk.

use crate::Frequency;

/// What the person's device and settings allow. The chip asks for them each time it would send, so there is no way to
/// send without an answer.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Rules<'r> {
    pub range: Range,
    pub place: Place<'r>,
}

/// How far from the usual bands the hardware may be taken.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Range {
    #[default]
    Usual,
    /// Wherever the chip can be tuned: `use_ext_range_at_own_risk`.
    Extended,
}

/// Whose rules the device follows.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Place<'r> {
    /// Nobody told it where it is, so it sends nowhere.
    Unknown,
    Bands(&'r [Band]),
    /// The person took the matter into their own hands: `ignore_default_tx_region`.
    Ignored,
}

/// Where a country lets a device send, both ends included.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Band {
    pub from: u32,
    pub to: u32,
    /// The most that may be sent, in dBm. The chip has no level above it.
    pub power: u8,
    /// How much of the time, in percent. Upstream writes in its log when it is exceeded, and goes on.
    pub duty: u8,
}

impl Band {
    pub const fn holds(&self, hertz: u32) -> bool {
        self.from <= hertz && hertz <= self.to
    }
}

/// Why something is not sent.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Refusal {
    OutsideUsualRange,
    UnknownPlace,
    OutsideBands,
}

const fn band(from: u32, to: u32) -> Band {
    Band { from, to, power: 12, duty: 50 }
}

const UNMARKED: &[Band] = &[band(0, 1_000_000_000)];
const EUROPE: &[Band] = &[band(433_050_000, 434_790_000), band(868_150_000, 868_550_000)];
const AMERICA: &[Band] =
    &[band(304_100_000, 321_950_000), band(433_050_000, 434_790_000), band(915_000_000, 928_000_000)];
const JAPAN: &[Band] = &[band(312_000_000, 315_250_000), band(920_500_000, 923_500_000)];

impl Place<'static> {
    /// From the number that the factory wrote. The ones from 4 up are sold everywhere and learn their country later, from
    /// the phone. A device without the number has a 0, and upstream lets it send in any band.
    pub const fn sold(region: u8) -> Self {
        match region {
            0 => Self::Bands(UNMARKED),
            1 => Self::Bands(EUROPE),
            2 => Self::Bands(AMERICA),
            3 => Self::Bands(JAPAN),
            _ => Self::Unknown,
        }
    }
}

impl Rules<'_> {
    pub fn check(&self, frequency: Frequency) -> Result<(), Refusal> {
        self.allow(frequency.hertz())
    }

    pub(crate) fn allow(&self, hertz: u32) -> Result<(), Refusal> {
        let usual = matches!(hertz, 299_999_755..=350_000_335 | 386_999_938..=467_750_000 | 778_999_847..=928_000_000);
        if self.range == Range::Usual && !usual {
            return Err(Refusal::OutsideUsualRange);
        }
        match self.place {
            Place::Ignored => Ok(()),
            Place::Unknown => Err(Refusal::UnknownPlace),
            Place::Bands(bands) if bands.iter().any(|band| band.holds(hertz)) => Ok(()),
            Place::Bands(_) => Err(Refusal::OutsideBands),
        }
    }
}
