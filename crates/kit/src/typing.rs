// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_hid::{Key, Media, Modifiers};

/// How the device gets to the computer or the phone that it types on.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Through {
    Cable,
    Bluetooth,
}

/// One thing that is typed. The key goes down and comes up again.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Stroke {
    /// The key that gives this letter with the layout that the person chose for their computer. A line ends with `\n`.
    /// A letter that the layout does not have is left out and counted: see [`Typed::left_out`].
    Letter(char),
    /// A key by its place, with others that are down meanwhile: Ctrl and V.
    Key(Modifiers, Key),
    Media(Media),
    /// Nothing for this long, in milliseconds.
    Rest(u16),
}

/// How many [`Stroke`]s an app is asked for at once.
pub const STROKES: usize = 32;

/// What came of an [`Ask::Type`](crate::Ask::Type).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Typed {
    pub end: End,
    /// How many strokes are behind it, with those that were left out. An app that goes on later begins with this one.
    pub count: u32,
    /// How many letters the layout does not have. The text on the computer is not the whole one.
    pub left_out: u32,
}

/// Why nothing more is typed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum End {
    /// All of it was typed.
    Whole,
    /// The person went back, or opened the panel, or the device was locked.
    Stopped,
    /// The computer went away, or for two minutes there was none.
    Lost,
    /// The person did not give the app the right to it, or no key that says so began it.
    NotAllowed,
}
