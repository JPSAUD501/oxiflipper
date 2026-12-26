// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Reached, Signal};
use oxiflipper_kit::{Ask, Bytes, Through};

use crate::wire::{Bad, Crosses, Reader, Writer, crosses_as};

/// What an app says after each [`Called`](crate::Called): what it did, how it goes on, and its whole screen. So the firmware
/// draws that screen as often as it likes, also while the app is at work or hangs.
#[derive(Clone, Copy, Debug)]
pub struct Said<'a> {
    pub did: Did<'a>,
    pub is_playing: bool,
    pub keeps_light: bool,
    pub wakes: Option<u32>,
    /// How far into its page the person is. The firmware goes on from there as it draws, and says where that led with the
    /// next [`Called`](crate::Called).
    pub reached: Option<Reached>,
    /// For [`show`](crate::show).
    pub view: &'a [u8],
}

/// A [`Change`](oxiflipper_kit::Change), with words that are not a part of the firmware.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Did<'a> {
    Stay,
    Progress,
    Moved,
    Felt,
    Keys,
    Says(Signal),
    Opened,
    Returned,
    /// The answer will not do, and why.
    Refused(&'a str),
    Ask(Wish<'a>),
    /// The same as [`Did::Closed`], and this is to open next, as a [`Next`](oxiflipper_kit::Next).
    Open {
        file: &'a str,
        comes_back: bool,
    },
    /// There is nothing to go back to, and it has already saved what it had to.
    Closed,
}

impl Did<'_> {
    /// Whether it is over.
    pub const fn has_closed(&self) -> bool {
        matches!(self, Self::Closed | Self::Open { .. })
    }
}

/// An [`Ask`](oxiflipper_kit::Ask), the same way.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Wish<'a> {
    Text { title: &'a str, longest: u16, text: &'a str },
    Optional { title: &'a str, longest: u16, text: &'a str },
    Exact { title: &'a str, longest: u16, text: &'a str },
    Secret { title: &'a str, longest: u16 },
    Name { title: &'a str, ends: &'a str, name: &'a str, own: Option<&'a str> },
    File { title: &'a str, ends: &'a str, empty: &'a str },
    Browse { title: &'a str, ends: Ends<'a>, empty: &'a str, top: &'a str, at: Option<&'a str> },
    Several { title: &'a str, ends: Ends<'a>, empty: &'a str, top: &'a str, most: u8 },
    Hex { title: &'a str, least: u16, most: u16, bytes: &'a [u8] },
    Number { title: &'a str, least: i32, most: i32, number: i32, unit: &'a str },
    Date { title: &'a str, date: [u16; 3] },
    Time { title: &'a str, time: [u8; 2] },
    Type { title: &'a str, through: Through, count: u32 },
}

impl Wish<'_> {
    /// Whether a person can answer it. The keyboards count on that.
    fn has_answer(&self) -> bool {
        match *self {
            Self::Hex { least, most, bytes, .. } => {
                let most = usize::from(most);
                (1..=most).contains(&least.into()) && most <= Bytes::MOST && bytes.len() <= most
            }
            Self::Number { least, most, .. } => least <= most,
            Self::Text { longest, .. }
            | Self::Exact { longest, .. }
            | Self::Secret { longest, .. }
            | Self::Optional { longest, .. } => (1..=Ask::LONGEST).contains(&longest.into()),
            Self::Several { most, .. } => (1..=Ask::FILES).contains(&most.into()),
            Self::Name { .. }
            | Self::File { .. }
            | Self::Browse { .. }
            | Self::Type { .. }
            | Self::Date { .. }
            | Self::Time { .. } => true,
        }
    }
}

/// How the files end that a list is for, and none is for every file.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Ends<'a> {
    all: [&'a str; Ask::ENDS],
    count: usize,
}

impl<'a> Ends<'a> {
    /// None is that there are more than [`Ask::ENDS`].
    pub fn new(ends: &[&'a str]) -> Option<Self> {
        let mut new = Self { count: ends.len(), ..Self::default() };
        new.all.get_mut(..ends.len())?.copy_from_slice(ends);
        Some(new)
    }

    pub fn as_slice(&self) -> &[&'a str] {
        &self.all[..self.count]
    }
}

impl<'a> Crosses<'a> for Ends<'a> {
    fn write(&self, to: &mut Writer<'_>) {
        to.many(self.as_slice(), Ask::ENDS);
    }

    fn read(from: &mut Reader<'a>) -> Result<Self, Bad> {
        let mut all = [""; Ask::ENDS];
        let count = from.many(&mut all)?.len();
        Ok(Self { all, count })
    }
}

impl<'a> Said<'a> {
    pub fn read(bytes: &'a [u8]) -> Result<Self, Bad> {
        let from = &mut Reader::new(bytes);
        let did = from.take()?;
        if let Did::Ask(wish) = &did
            && !wish.has_answer()
        {
            return Err(Bad);
        }
        Ok(Self {
            did,
            is_playing: from.take()?,
            keeps_light: from.take()?,
            wakes: from.take()?,
            reached: from.take()?,
            view: from.rest(),
        })
    }
}

crosses_as!(Did<'a> {
    0 => Stay,
    1 => Progress,
    2 => Moved,
    3 => Felt,
    4 => Keys,
    5 => Says(signal),
    6 => Opened,
    7 => Returned,
    8 => Refused(why),
    9 => Ask(wish),
    10 => Open { file, comes_back },
    11 => Closed,
});

crosses_as!(Wish<'a> {
    0 => Text { title, longest, text },
    1 => Optional { title, longest, text },
    2 => Exact { title, longest, text },
    3 => Secret { title, longest },
    4 => Name { title, ends, name, own },
    5 => File { title, ends, empty },
    6 => Browse { title, ends, empty, top, at },
    7 => Several { title, ends, empty, top, most },
    8 => Hex { title, least, most, bytes },
    9 => Number { title, least, most, number, unit },
    10 => Date { title, date },
    11 => Time { title, time },
    12 => Type { title, through, count },
});

crosses_as!(Through { 0 => Cable, 1 => Bluetooth });

crosses_as!(Signal {
    0 => Done,
    1 => Failed,
    2 => Working,
    3 => Sending,
    4 => Attention,
    5 => Waiting,
    6 => Alarm,
    7 => ByteOut,
    8 => ByteIn,
    9 => ByteBroken,
    10 => DoneQuietly,
    11 => DoneInLight,
});
