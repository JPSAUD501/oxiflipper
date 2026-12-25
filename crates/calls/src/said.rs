// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Reached, Signal};

use crate::wire::{Bad, Reader, crosses_as};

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
    Ask(Wish<'a>),
    /// There is nothing to go back to, and it has already saved what it had to.
    Closed,
}

/// An [`Ask`](oxiflipper_kit::Ask), the same way.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Wish<'a> {
    Text { title: &'a str, longest: u16, text: &'a str },
    Name { title: &'a str, ends: &'a str, name: &'a str, own: Option<&'a str> },
    File { title: &'a str, ends: &'a str, empty: &'a str },
}

impl<'a> Said<'a> {
    pub fn read(bytes: &'a [u8]) -> Result<Self, Bad> {
        let from = &mut Reader::new(bytes);
        Ok(Self {
            did: from.take()?,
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
    8 => Ask(wish),
    9 => Closed,
});

crosses_as!(Wish<'a> {
    0 => Text { title, longest, text },
    1 => Name { title, ends, name, own },
    2 => File { title, ends, empty },
});

crosses_as!(Signal { 0 => Done, 1 => Failed, 2 => Working, 3 => Sending, 4 => Attention });
