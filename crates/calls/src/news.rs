// SPDX-License-Identifier: GPL-3.0-only

//! What comes of the hardware, as it crosses.

use oxiflipper_kit::{App, Ending, News, Part, Refusal, Right, hid::Lamps};

use crate::{
    hardware::{ROW, Rest},
    nfc::NfcNews,
    wire::{Bad, Writer, crosses_as},
    wires::PinNews,
};

/// The [`News`] for [`App::news`]. They go right after an [`Event::News`](crate::Event::News).
///
/// Those that only one part of the hardware has are behind it, so an app without a right to that part has nothing of them
/// in its program.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Told<'a> {
    Ended(Part, Ending),
    Lost(Part, Refusal),
    Connected(Part, bool),
    Lamps(Lamps),
    /// At most [`ROW`] of them.
    Bytes(Part, u8, &'a [u8]),
    Broken(Part, u8),
    Progress(Part, u8),
    Gone(Part),
    Field(Part, Option<u32>),
    /// It has a [`NfcNews`].
    Nfc(Rest<'a>),
    /// It has a [`PinNews`].
    Pins(Rest<'a>),
}

crosses_as!(Told<'a> {
    0 => Ended(part, ending),
    1 => Lost(part, refusal),
    2 => Connected(part, is_there),
    3 => Lamps(lamps),
    4 => Bytes(part, channel, bytes),
    5 => Broken(part, channel),
    6 => Progress(part, percent),
    7 => Gone(part),
    8 => Field(part, field),
    9 => Nfc(news),
    10 => Pins(news),
});

/// Writes what an app is told. False is that it does not cross, or is longer than one row.
pub fn put_news(news: &News<'_>, to: &mut Writer<'_>) -> bool {
    to.put(match *news {
        News::Ended(part, ending) => Told::Ended(part, ending),
        News::Lost(part, refusal) => Told::Lost(part, refusal),
        News::Connected(part, is_there) => Told::Connected(part, is_there),
        News::Lamps(lamps) => Told::Lamps(lamps),
        News::Bytes(part, channel, bytes) if bytes.len() <= ROW => Told::Bytes(part, channel, bytes),
        News::Broken(part, channel) => Told::Broken(part, channel),
        News::Progress(part, percent) => Told::Progress(part, percent),
        News::Gone(part) => Told::Gone(part),
        News::Field(part, field) => Told::Field(part, field),
        news => {
            if let Some(news) = NfcNews::of(news) {
                to.put(Told::Nfc(Rest::FOLLOWS));
                to.put(news);
                return true;
            }
            if let Some(news) = PinNews::of(news) {
                to.put(Told::Pins(Rest::FOLLOWS));
                to.put(news);
                return true;
            }
            return false;
        }
    });
    true
}

impl<'a> Told<'a> {
    /// Gives it as the app hears it. None is that it is about something that the app has no right to.
    pub(crate) fn tell<A: App, T>(self, hear: impl FnOnce(News<'_>) -> T) -> Result<Option<T>, Bad> {
        Ok(Some(match self {
            Self::Ended(part, ending) => hear(News::Ended(part, ending)),
            Self::Lost(part, refusal) => hear(News::Lost(part, refusal)),
            Self::Connected(part, is_there) => hear(News::Connected(part, is_there)),
            Self::Lamps(lamps) => hear(News::Lamps(lamps)),
            Self::Bytes(part, channel, bytes) => hear(News::Bytes(part, channel, bytes)),
            Self::Broken(part, channel) => hear(News::Broken(part, channel)),
            Self::Progress(part, percent) => hear(News::Progress(part, percent)),
            Self::Gone(part) => hear(News::Gone(part)),
            Self::Field(part, field) => hear(News::Field(part, field)),
            Self::Nfc(news) if const { A::RIGHTS.has(Right::Card) } => news.open::<NfcNews<'_>>()?.tell(hear),
            Self::Pins(news) if const { A::RIGHTS.has(Right::Pins) } => news.open::<PinNews<'_>>()?.tell(hear),
            Self::Nfc(_) | Self::Pins(_) => return Ok(None),
        }))
    }
}
