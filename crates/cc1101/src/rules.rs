// SPDX-License-Identifier: GPL-3.0-only

//! Where a person may send. Nothing here says so on its own authority: the bands are the ones of a
//! [`Region`](crate::Region), and the person can widen them in a file of their card, at their own risk.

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
    /// The most that may be sent, in dBm. Whatever the preset says, the chip gets levels that stay within it, and a module
    /// with an amplifier gets weaker ones. The chip has no level above the 12 that every band of ours has.
    pub power: i8,
    /// How much of an hour, in percent. A 0 is a file that does not say it. [`Airtime`](crate::Airtime) counts.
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
    /// The device was on the air for its share of the hour. In so many minutes some of it is free again.
    TimeUp {
        minutes: u8,
    },
}

impl Rules<'_> {
    /// Of the place alone. [`Airtime::allows`](crate::Airtime::allows) asks for the time too.
    pub fn check(&self, frequency: Frequency) -> Result<(), Refusal> {
        self.band(frequency.hertz()).map(drop)
    }

    /// The band that lets it, or `None` when the person ignores them. The first counts, as it does upstream.
    pub(crate) fn band(&self, hertz: u32) -> Result<Option<&Band>, Refusal> {
        let usual = matches!(hertz, 299_999_755..=350_000_335 | 386_999_938..=467_750_000 | 778_999_847..=928_000_000);
        if self.range == Range::Usual && !usual {
            return Err(Refusal::OutsideUsualRange);
        }
        match self.place {
            Place::Ignored => Ok(None),
            Place::Unknown => Err(Refusal::UnknownPlace),
            Place::Bands(bands) => bands.iter().find(|band| band.holds(hertz)).map(Some).ok_or(Refusal::OutsideBands),
        }
    }
}
