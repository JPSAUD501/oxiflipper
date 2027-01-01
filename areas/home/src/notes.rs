// SPDX-License-Identifier: GPL-3.0-only

//! The screens of home that say one thing. What each says is here as data, and what their keys do is where the screens are.

use oxiflipper_design::Icon;
use oxiflipper_ui::Sign;

use crate::words::*;

pub type Note = oxiflipper_ui::Note<Word>;

const WARNING: Sign = Sign::Icon(Icon::Warning);

pub static CLOCK: Note =
    Note::new("clock", Sign::Icon(Icon::Clock), Word::CLOCK, NOTHING_MORE, NOTHING_MORE).ok(ALARMS);
pub static NOT_SET: Note =
    Note::new("clock", Sign::Icon(Icon::Clock), Word::CLOCK, Word::NOT_SET, NOTHING_MORE).ok(SET_IT);

const fn problem(heading: Word, body: Word) -> Note {
    Note::of_thing("problem", WARNING, heading, body)
}

pub static TOO_MANY_OPEN: Note = problem(TOO_MANY, GO_BACK_A_FEW);
pub static NOT_HERE: Note = problem(DOES_NOT_OPEN, NOT_MADE);
