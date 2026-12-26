// SPDX-License-Identifier: GPL-3.0-only

//! Opal, of Sydney. The layout is from Momentum's `opal.c`, by Michael Farrell.

use oxiflipper_desfire::Memory;

use super::{Id, file};
use crate::{Currency, Date, Moment, Money, Number, Time};

pub const APPLICATION: Id = [0x31, 0x45, 0x53];
/// All that anybody can read is in this one.
pub const FILE: u8 = 0x07;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Opal {
    pub number: Number,
    pub balance: Money,
    pub mode: Mode,
    pub usage: Usage,
    /// When the card was last used, in the time of Sydney. None is a time that there is not.
    pub last_use: Option<Moment>,
    /// Paid journeys since Monday. After some of them the rest of the week costs less.
    pub weekly_journeys: u8,
    pub transaction: u16,
    pub tops_up_itself: bool,
    pub is_blocked: bool,
    /// Nobody knows how it is computed.
    pub checksum: u16,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    /// Trains and metro.
    Rail,
    /// Ferries and trams.
    FerryOrLightRail,
    Bus,
    ManlyFerry,
    Other(u8),
}

/// What happened last.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Usage {
    New,
    On(On),
    Off(Off),
    /// The card was refused.
    Rejected,
    Other(u8),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum On {
    NewJourney,
    TransferFromSameMode,
    TransferFromOtherMode,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Off {
    DistanceFare,
    FlatFare,
    /// Nobody held the card up at the end, so the system did it later.
    Automatic,
    /// The card was only held up at the end.
    WithoutStart,
    /// It was held up again at the same place.
    Reversal,
}

impl Opal {
    pub fn new(memory: &Memory<'_>) -> Option<Self> {
        let bytes: [u8; 16] = file(memory, APPLICATION, FILE)?.try_into().ok()?;
        let mut left = u128::from_le_bytes(bytes);
        // The lowest bits come first.
        let mut take = |count: u32| {
            let value = left & ((1 << count) - 1);
            left >>= count;
            value as u32
        };
        let serial = take(32);
        let check = take(4);
        let is_blocked = take(1) != 0;
        let transaction = take(16) as u16;
        let balance = (take(21) << 11).cast_signed() >> 11;
        let days = take(15);
        let minutes = take(11) as u16;
        let mode = take(3) as u8;
        let usage = take(4) as u8;
        let tops_up_itself = take(1) != 0;
        let weekly_journeys = take(4) as u8;
        let checksum = take(16) as u16;

        // The ferry to Manly says a new journey and both transfers in its own way.
        let (mode, usage) = match usage {
            4..=6 => (Mode::ManlyFerry, usage - 3),
            _ => (Mode::of(mode), usage),
        };
        let date = Date::start_of(1980).plus(days as i32);
        (check < 10).then_some(Self {
            number: Number::new(
                308_522 * 10_000_000_000 + u64::from(serial % 1_000_000_000) * 10 + u64::from(check),
                &[4, 4, 4, 4],
            ),
            balance: Currency::AustralianDollar.of(balance),
            mode,
            usage: Usage::of(usage),
            last_use: Time::of_minutes(minutes).map(|time| Moment { date, time }),
            weekly_journeys,
            transaction,
            tops_up_itself,
            is_blocked,
            checksum,
        })
    }
}

impl Mode {
    fn of(code: u8) -> Self {
        match code {
            0 => Self::Rail,
            1 => Self::FerryOrLightRail,
            2 => Self::Bus,
            // Momentum takes the 4 that it uses inside for the Manly ferry for one that comes from a card.
            _ => Self::Other(code),
        }
    }
}

impl Usage {
    fn of(code: u8) -> Self {
        match code {
            0 => Self::New,
            1 => Self::On(On::NewJourney),
            2 => Self::On(On::TransferFromSameMode),
            3 => Self::On(On::TransferFromOtherMode),
            7 => Self::Off(Off::DistanceFare),
            8 => Self::Off(Off::FlatFare),
            9 => Self::Off(Off::Automatic),
            10 => Self::Off(Off::WithoutStart),
            11 => Self::Off(Off::Reversal),
            12 => Self::Rejected,
            _ => Self::Other(code),
        }
    }
}
