// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Reached, Signal};
use oxiflipper_kit::{Ask, Bytes, Through};

use crate::wire::{Bad, Crosses, Reader, Writer, crosses_as, crosses_whole};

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

/// An [`Ask`](oxiflipper_kit::Ask), the same way. All of them have one form, so that one way leads through it, and what a
/// question has no use for is empty.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Wish<'a> {
    pub kind: Asks,
    pub title: &'a str,
    /// A text or a name that is there to be changed, or the unit of a number. Of files it is the folder that the person
    /// cannot leave upwards, and that of the app is empty.
    pub text: &'a str,
    /// What to say when there is no file.
    pub empty: &'a str,
    /// The endings of the files, or the one of a name.
    pub ends: Ends<'a>,
    /// The file that has the name now, or that the list opens on.
    pub at: Option<&'a str>,
    pub bytes: &'a [u8],
    /// The least and the most, of letters, of bytes, of files or of a number, and the number that is there or the strokes.
    /// Of a day it is the year, the month and the day, and of a time the hour and the minute.
    pub numbers: [i32; 3],
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Asks {
    Text,
    Optional,
    Exact,
    Secret,
    Name,
    /// One file, or up to so many.
    File,
    Files,
    Hex,
    Number,
    Date,
    Time,
    Type(Through),
}

impl<'a> Wish<'a> {
    pub const fn new(kind: Asks, title: &'a str) -> Self {
        let ends = Ends { all: [""; _], count: 0 };
        Self { kind, title, text: "", empty: "", ends, at: None, bytes: &[], numbers: [0; 3] }
    }

    /// Whether a person can answer it. The keyboards count on that.
    fn has_answer(&self) -> bool {
        let [least, most, _] = self.numbers;
        let limit = match self.kind {
            Asks::Number => return least <= most,
            Asks::Text | Asks::Optional | Asks::Exact | Asks::Secret => Ask::LONGEST,
            Asks::Hex => Bytes::MOST,
            Asks::Files => Ask::FILES,
            Asks::Name | Asks::File | Asks::Date | Asks::Time | Asks::Type(_) => return true,
        };
        1 <= least && least <= most && most <= limit as i32 && self.bytes.len() <= most as usize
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

crosses_whole!(Wish<'a> { kind, title, text, empty, ends, at, bytes, numbers });

crosses_as!(Asks {
    0 => Text,
    1 => Optional,
    2 => Exact,
    3 => Secret,
    4 => Name,
    5 => File,
    6 => Files,
    7 => Hex,
    8 => Number,
    9 => Date,
    10 => Time,
    11 => Type(through),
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
