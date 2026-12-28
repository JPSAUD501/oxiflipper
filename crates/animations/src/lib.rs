// SPDX-License-Identifier: GPL-3.0-only

//! Plays the animations of the dolphin. More than one area shows them, so what they share is here:
//!
//! - [`Play`] says what is to play, as a value that the work of an area has in it.
//! - [`play`] does it: it picks an animation, reads its pictures ahead and knows when each is due.
//! - [`Act`] is what the screen has of it: the picture that shows, and what the dolphin says. It hears of both in a
//!   [`Piece`] at a time, and of the next [`Picture`], which is only there while something plays.
//! - [`Ours`] is the dolphin of the firmware, for when nothing plays.
//!
//! What the files say and which animation may play is in `oxiflipper-packs`.

#![no_std]
#![forbid(unsafe_code)]

mod act;
mod camera;
mod ours;
mod play;

use oxiflipper_design::Text;
use oxiflipper_packs::{Bubble, Conditions, Entry, Form, LONGEST_PACK_NAME, Pace, Size, Stood};
use oxiflipper_stays::Stays;

pub use act::{Act, Picture, balloon, balloon_size};
pub use ours::{Does, Hour, Ours, Says, Thing, World};
pub use play::{Bench, Tools, play};

/// The name of an animation, which is its folder.
pub type Name = Text<{ Entry::LONGEST_NAME }>;

/// What is to play. With any other one the same work goes on, so none of its numbers starts it again.
#[derive(Clone, Debug, Stays)]
pub struct Play {
    /// The folder of the theme, and empty for the original.
    pub theme: Text<{ LONGEST_PACK_NAME }>,
    /// How the display is held. An animation without pictures for that plays with those that it has.
    pub form: Form,
    pub pace: Pace,
    pub conditions: Conditions,
    /// It goes up with each key, because each one plays the active part.
    pub pressed: u16,
    /// It goes up each time that the person wants to see another animation.
    pub others: u16,
    /// Where it stood when something else opened. It only counts at the start, so it makes no other value.
    pub goes_on: Option<Paused>,
}

impl PartialEq for Play {
    fn eq(&self, other: &Self) -> bool {
        let Self { theme, form, pace, conditions, pressed, others, goes_on: _ } = self;
        let numbers = (*pressed, *others) == (other.pressed, other.others);
        (theme, form, pace, conditions) == (&other.theme, &other.form, &other.pace, &other.conditions) && numbers
    }
}

impl Eq for Play {}

/// An animation that stands still while something else is open.
#[derive(Clone, PartialEq, Eq, Debug, Stays)]
pub struct Paused {
    pub name: Name,
    pub stood: Stood,
}

/// What [`play`] tells, for [`Act::hear`].
#[derive(Clone, PartialEq, Eq, Debug, Stays)]
pub enum Piece {
    /// This one plays from now on.
    Begins(Name),
    /// None can be read, so the dolphin of the firmware shows.
    Stands,
    /// How large the next picture is, how one holds the display for it, and whether it stays as it is on a dark display.
    /// Its dots come after this.
    Size { size: Size, form: Form, stays: bool },
    /// A part of the next picture, as a [`Drawing`](oxiflipper_design::Drawing) has it. `at` is counted in parts.
    Dots { at: u8, dots: [u8; Self::DOTS] },
    /// What the dolphin says next.
    Bubble(Option<Bubble>),
    /// It is time: this shows from now on.
    Shows {
        /// The next picture takes the place of the one that shows, which becomes the next one.
        is_other: bool,
        /// Whether the bubble is there.
        speaks: bool,
        stood: Stood,
    },
}

impl Piece {
    /// Four of them are a picture of the whole display.
    pub const DOTS: usize = Size::MOST_BYTES / 4;
}
