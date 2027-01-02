// SPDX-License-Identifier: GPL-3.0-only

//! What comes of the hardware, as it crosses.

use oxiflipper_kit::{App, Ending, News, Part, Refusal, Right, hid::Lamps, signal::Pulse};

use crate::{
    air::AirNews,
    computer::ComputerNews,
    hardware::{Item, ROW, Rest, Row},
    inside::has,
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
    /// Whether what is at the other end sleeps.
    Asleep(Part, bool),
    /// At most [`ROW`] of them.
    Bytes(Part, u8, &'a [u8]),
    Broken(Part, u8),
    /// A channel takes more again.
    Room(Part, u8),
    Lamps(Lamps),
    Typed(char),
    Field(Part, Option<u32>),
    /// At most as many as one [`Row`] has.
    Pulses(Part, Row<'a, Pulse>),
    Silence(Part),
    Served(Part),
    /// It has an [`AirNews`].
    Air(Rest<'a>),
    /// It has a [`NfcNews`].
    Nfc(Rest<'a>),
    /// It has a [`PinNews`].
    Pins(Rest<'a>),
    /// It has a [`ComputerNews`].
    Computer(Rest<'a>),
}

crosses_as!(Told<'a> {
    0 => Ended(part, ending),
    1 => Lost(part, refusal),
    2 => Connected(part, is_there),
    3 => Asleep(part, is_asleep),
    4 => Bytes(part, channel, bytes),
    5 => Broken(part, channel),
    6 => Room(part, channel),
    7 => Lamps(lamps),
    8 => Typed(letter),
    9 => Field(part, field),
    10 => Pulses(part, pulses),
    11 => Silence(part),
    12 => Served(part),
    13 => Air(news),
    14 => Nfc(news),
    15 => Pins(news),
    16 => Computer(news),
});

/// Whether it hears pulses that no protocol made.
const fn hears_pulses<A: App>() -> bool {
    has::<A>(Part::Infrared) || has::<A>(Part::SubGhz) || has::<A>(Part::Rfid) || has::<A>(Part::ContactKey)
}

/// Writes the news that only one part of the hardware has. False is that it is not from there, or is longer than one row.
pub type PutOwn = fn(News<'_>, &mut Writer<'_>) -> bool;

/// Writes what an app is told. False is that it does not cross, or is longer than one row. What only one part has to tell
/// is `own`, so that who has a driver has only the code for what that tells.
pub fn put_news(news: &News<'_>, own: PutOwn, to: &mut Writer<'_>) -> bool {
    to.put(match *news {
        News::Ended(part, ending) => Told::Ended(part, ending),
        News::Lost(part, refusal) => Told::Lost(part, refusal),
        News::Connected(part, is_there) => Told::Connected(part, is_there),
        News::Lamps(lamps) => Told::Lamps(lamps),
        News::Bytes(part, channel, bytes) if bytes.len() <= ROW => Told::Bytes(part, channel, bytes),
        News::Broken(part, channel) => Told::Broken(part, channel),
        News::Field(part, field) => Told::Field(part, field),
        News::Pulses(part, pulses) => match Row::new(pulses) {
            Some(pulses) => Told::Pulses(part, pulses),
            None => return false,
        },
        News::Silence(part) => Told::Silence(part),
        News::Served(part) => Told::Served(part),
        News::Asleep(part, is_asleep) => Told::Asleep(part, is_asleep),
        News::Room(part, channel) => Told::Room(part, channel),
        News::Typed(letter) => Told::Typed(letter),
        news => return own(news, to),
    });
    true
}

macro_rules! own {
    ($($put:ident $News:ident $Group:ident)+) => {$(
        pub fn $put(news: News<'_>, to: &mut Writer<'_>) -> bool {
            let Some(news) = $News::of(news) else { return false };
            to.put(Told::$Group(Rest::FOLLOWS));
            to.put(news);
            true
        }
    )+};
}

own! {
    put_air_news AirNews Air
    put_nfc_news NfcNews Nfc
    put_pin_news PinNews Pins
    put_computer_news ComputerNews Computer
}

/// For a part that has nothing of its own to tell.
pub fn put_no_news(_: News<'_>, _: &mut Writer<'_>) -> bool {
    false
}

/// The same for one that comes from nowhere but the hardware, for whoever has no use for the code of all others.
pub fn put_end(part: Part, end: Result<Ending, Refusal>, to: &mut Writer<'_>) {
    match end {
        Ok(ending) => to.put(Told::Ended(part, ending)),
        Err(refusal) => to.put(Told::Lost(part, refusal)),
    }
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
            Self::Field(part, field) => hear(News::Field(part, field)),
            Self::Pulses(part, pulses) if const { hears_pulses::<A>() } => {
                hear(News::Pulses(part, pulses.copy_to(&mut [Pulse::low(0); Pulse::MOST])))
            }
            Self::Silence(part) => hear(News::Silence(part)),
            Self::Served(part) => hear(News::Served(part)),
            Self::Asleep(part, is_asleep) => hear(News::Asleep(part, is_asleep)),
            Self::Room(part, channel) => hear(News::Room(part, channel)),
            Self::Typed(letter) => hear(News::Typed(letter)),
            Self::Air(news) if const { has::<A>(Part::Infrared) || has::<A>(Part::SubGhz) } => {
                return news.open::<AirNews<'_>>()?.tell(hear);
            }
            Self::Nfc(news) if const { has::<A>(Part::Nfc) } => news.open::<NfcNews<'_>>()?.tell(hear),
            Self::Pins(news) if const { A::RIGHTS.has(Right::Pins) } => news.open::<PinNews<'_>>()?.tell(hear),
            Self::Computer(news) if const { A::RIGHTS.and(ComputerNews::RIGHTS).bits() != 0 || A::IS_LED } => {
                return Ok(news.open::<ComputerNews<'_>>()?.tell::<A, _>(hear));
            }
            Self::Computer(_) | Self::Pulses(..) | Self::Air(_) | Self::Nfc(_) | Self::Pins(_) => {
                return Ok(None);
            }
        }))
    }
}

/// The one [`Told`] that takes no right, with the same number. An app that uses no hardware only reads this one, and so nothing of the
/// others is in its program.
pub(crate) enum Letter {
    Typed(char),
}

crosses_as!(Letter { 8 => Typed(letter) });
