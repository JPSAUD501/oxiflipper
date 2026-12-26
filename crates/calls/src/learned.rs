// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::{ContactKey, Ending, News, Part, Refusal, Try, ibutton::Chip, rfid::Card, signal::Pulse};

use crate::{
    TooMuch,
    many::Many,
    uses::TRAIN,
    wire::{crosses_as, crosses_whole},
};

/// How many bytes the longest of them takes, which are pulses.
pub const LONGEST_NEWS: usize = 4 * TRAIN + 4;

/// The [`News`] that cross. Those of a part that does not cross yet are not here.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Learned<'a> {
    Ended(Part, Ending),
    Lost(Part, Refusal),
    Progress(Part, u8),
    /// At most [`TRAIN`] of them.
    Pulses(Part, Many<'a, Pulse>),
    Silence(Part),
    Gone(Part),
    Field(Part, Option<u32>),
    Tag(Card),
    ContactKey(ContactKey),
    Broken(Part, u8),
    Tried(Part, Try),
    Served(Part),
    Told(Told<'a>),
}

/// See [`News::Told`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Told<'a> {
    pub code: u8,
    pub bytes: &'a [u8],
}

impl<'a> Learned<'a> {
    /// None for news that do not cross.
    pub const fn of(news: &News<'a>) -> Option<Self> {
        Some(match *news {
            News::Ended(part, ending) => Self::Ended(part, ending),
            News::Lost(part, refusal) => Self::Lost(part, refusal),
            News::Progress(part, percent) => Self::Progress(part, percent),
            News::Pulses(part, pulses) => Self::Pulses(part, Many::new(pulses)),
            News::Silence(part) => Self::Silence(part),
            News::Gone(part) => Self::Gone(part),
            News::Field(part, frequency) => Self::Field(part, frequency),
            News::Tag(card) => Self::Tag(*card),
            News::ContactKey(key) => Self::ContactKey(key),
            News::Broken(part, channel) => Self::Broken(part, channel),
            News::Tried(part, how) => Self::Tried(part, how),
            News::Served(part) => Self::Served(part),
            News::Told(code, bytes) => Self::Told(Told { code, bytes }),
            _ => return None,
        })
    }
}

/// What came with some news, out of the desk, because the app may ask for something while it hears of them.
pub(crate) struct Room {
    pulses: [Pulse; TRAIN],
    bytes: [u8; Chip::TAKES],
    card: Option<Card>,
}

impl Room {
    pub const fn new() -> Self {
        Self { pulses: [Pulse::low(0); TRAIN], bytes: [0; Chip::TAKES], card: None }
    }

    pub fn news(&mut self, learned: Learned<'_>) -> Result<News<'_>, TooMuch> {
        Ok(match learned {
            Learned::Ended(part, ending) => News::Ended(part, ending),
            Learned::Lost(part, refusal) => News::Lost(part, refusal),
            Learned::Progress(part, percent) => News::Progress(part, percent),
            Learned::Pulses(part, pulses) => News::Pulses(part, pulses.collect(&mut self.pulses).ok_or(TooMuch)?),
            Learned::Silence(part) => News::Silence(part),
            Learned::Gone(part) => News::Gone(part),
            Learned::Field(part, frequency) => News::Field(part, frequency),
            Learned::Tag(card) => News::Tag(self.card.insert(card)),
            Learned::ContactKey(key) => News::ContactKey(key),
            Learned::Broken(part, channel) => News::Broken(part, channel),
            Learned::Tried(part, how) => News::Tried(part, how),
            Learned::Served(part) => News::Served(part),
            Learned::Told(Told { code, bytes }) => {
                let place = self.bytes.get_mut(..bytes.len()).ok_or(TooMuch)?;
                place.copy_from_slice(bytes);
                News::Told(code, place)
            }
        })
    }
}

crosses_as!(Learned<'a> {
    0 => Ended(part, ending),
    1 => Lost(part, refusal),
    2 => Progress(part, percent),
    3 => Pulses(part, pulses),
    4 => Silence(part),
    5 => Gone(part),
    6 => Field(part, frequency),
    7 => Tag(card),
    8 => ContactKey(key),
    9 => Broken(part, channel),
    10 => Tried(part, how),
    11 => Served(part),
    12 => Told(told),
});

crosses_whole!(Told<'a> { code, bytes });

crosses_as!(Ending { 0 => Whole, 1 => Stopped, 2 => Refused(refusal) });

crosses_as!(Try { 0 => Nothing, 1 => Other, 2 => Refused, 3 => Part, 4 => Slow });
