// SPDX-License-Identifier: GPL-3.0-only

//! The cards of 125 kHz and the keys that are held to a reader, as they cross.

use oxiflipper_kit::{
    ContactKey, KeyRole, Lasts, News,
    rfid::{
        self, Demodulation, Protocol, em4305,
        t5577::{self, Block, Page},
    },
    signal::{Carrier, Pulse},
};

use crate::{
    hardware::{Item, Row},
    wire::{Bad, Crosses, Reader, Writer, crosses_as, crosses_whole},
};

/// What an app asks of the cards of 125 kHz: each is a call of [`Rfid`](oxiflipper_kit::Rfid). The answers have nothing
/// more. It goes right after a [`Request::Rfid`](crate::Request::Rfid).
///
/// Where there are more pulses than one [`Row`] has, they come in pieces, and all but the last have `goes_on`. Nothing goes
/// out before the last one is there. A piece of something else, or none, ends what the ones before it began.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RfidUse<'a> {
    Read,
    Be(rfid::Card),
    Write(rfid::Card),
    WriteT5577 { image: t5577::Image, old: t5577::Password, new: t5577::Password },
    WatchField,
    HoldField(u32),
    SendPulses { pulses: Row<'a, Pulse>, lasts: Lasts, goes_on: bool },
    ReadOnly(Demodulation),
    Record { file: &'a str, field: Carrier },
    Play { file: &'a str, lasts: Lasts },
    Listen(Carrier),
    Ask { field: Carrier, pulses: Row<'a, Pulse>, goes_on: bool },
    BePulses { pulses: Row<'a, Pulse>, lasts: Lasts, goes_on: bool },
    WriteEm4305(em4305::Image),
    WriteBlocks { blocks: Row<'a, Block>, password: t5577::Password },
    LockBlock { block: Block, password: t5577::Password },
}

/// The same for [`ContactKeys`](oxiflipper_kit::ContactKeys), after a [`Request::ContactKey`](crate::Request::ContactKey).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum KeyUse<'a> {
    Read,
    Save(&'a str),
    Be(KeyRole<'a>),
    Write(KeyRole<'a>),
}

/// The [`News`] that only these have. They go right after a [`Told::Cards`](crate::Told::Cards).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CardNews {
    Tag(rfid::Card),
    ContactKey(ContactKey),
}

impl CardNews {
    /// None is that it is about something else.
    pub const fn of(news: News<'_>) -> Option<Self> {
        match news {
            News::Tag(card) => Some(Self::Tag(*card)),
            News::ContactKey(key) => Some(Self::ContactKey(key)),
            _ => None,
        }
    }

    /// Gives it as an app hears it.
    #[inline(never)]
    pub(crate) fn tell<T>(self, hear: impl FnOnce(News<'_>) -> T) -> T {
        match self {
            Self::Tag(card) => hear(News::Tag(&card)),
            Self::ContactKey(key) => hear(News::ContactKey(key)),
        }
    }
}

crosses_as!(RfidUse<'a> {
    0 => Read,
    1 => ReadOnly(how),
    2 => Listen(field),
    3 => WatchField,
    4 => Record { file, field },
    5 => Be(card),
    6 => BePulses { pulses, lasts, goes_on },
    7 => Play { file, lasts },
    8 => HoldField(frequency),
    9 => SendPulses { pulses, lasts, goes_on },
    10 => Ask { field, pulses, goes_on },
    11 => Write(card),
    12 => WriteT5577 { image, old, new },
    13 => WriteBlocks { blocks, password },
    14 => LockBlock { block, password },
    15 => WriteEm4305(image),
});

crosses_as!(KeyUse<'a> { 0 => Read, 1 => Save(file), 2 => Be(role), 3 => Write(role) });

crosses_as!(CardNews { 0 => Tag(card), 1 => ContactKey(key) });

crosses_as!(ContactKey { 0 => Dallas(number), 1 => Cyfral(number), 2 => Metakom(number) });

crosses_as!(KeyRole<'a> { 0 => Key(key), 1 => File(file) });

crosses_as!(Demodulation { 0 => Ask, 1 => Psk });

crosses_as!(Page { 0 => First, 1 => Second });

crosses_whole!(Block { page, at, data });

impl Item for Block {
    const SIZE: usize = 1 + 1 + 4;
}

/// Under the name that it has in a file, which never changes.
impl<'a> Crosses<'a> for rfid::Card {
    fn write(&self, to: &mut Writer<'_>) {
        to.put(self.protocol().name());
        to.put(self.data());
    }

    fn read(from: &mut Reader<'a>) -> Result<Self, Bad> {
        let protocol = Protocol::named(from.take()?).ok_or(Bad)?;
        Self::new(protocol, from.take()?).ok_or(Bad)
    }
}

/// Neither chip has more of them, with the one that says how to send.
const WORDS: usize = 10;

fn put_words(words: &[u32], to: &mut Writer<'_>) {
    match Row::new(words) {
        Some(words) => to.put(words),
        None => to.refuse(),
    }
}

fn read_words<'w>(from: &mut Reader<'_>, into: &'w mut [u32; WORDS]) -> Result<&'w [u32], Bad> {
    let words = from.take::<Row<'_, u32>>()?;
    if words.len() > into.len() { Err(Bad) } else { Ok(words.copy_to(into)) }
}

impl Crosses<'_> for t5577::Image {
    fn write(&self, to: &mut Writer<'_>) {
        put_words(self.blocks(), to);
    }

    fn read(from: &mut Reader<'_>) -> Result<Self, Bad> {
        Self::of_blocks(read_words(from, &mut [0; WORDS])?).ok_or(Bad)
    }
}

impl Crosses<'_> for em4305::Image {
    fn write(&self, to: &mut Writer<'_>) {
        // The one that says how to send is the last.
        let mut words = [0; WORDS];
        let count = words.iter_mut().zip(self.words()).map(|(place, (_, word))| *place = word).count();
        put_words(&words[..count], to);
    }

    fn read(from: &mut Reader<'_>) -> Result<Self, Bad> {
        let mut words = [0; WORDS];
        let (config, data) = read_words(from, &mut words)?.split_last().ok_or(Bad)?;
        Self::of_words(*config, data).ok_or(Bad)
    }
}
