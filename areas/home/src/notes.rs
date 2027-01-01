// SPDX-License-Identifier: GPL-3.0-only

//! The screens of home that say one thing. What each says is here as data, and what their keys do is where the screens are.

use oxiflipper_design::{Act, Icon};
use oxiflipper_ui::Sign;

use crate::words::*;

pub type Note = oxiflipper_ui::Note<Word>;

const WARNING: Sign = Sign::Icon(Icon::Warning);
const FLOATS: Sign = Sign::Act(Act::Floats);

pub static CLOCK: Note =
    Note::new("clock", Sign::Icon(Icon::Clock), Word::CLOCK, NOTHING_MORE, NOTHING_MORE).ok(ALARMS);
pub static NOT_SET: Note =
    Note::new("clock", Sign::Icon(Icon::Clock), Word::CLOCK, Word::NOT_SET, NOTHING_MORE).ok(SET_IT);

const fn problem(heading: Word, body: Word) -> Note {
    Note::of_thing("problem", WARNING, heading, body)
}

pub static TOO_MANY_OPEN: Note = problem(TOO_MANY, GO_BACK_A_FEW);
pub static NOT_HERE: Note = problem(DOES_NOT_OPEN, NOT_MADE);

/// The pages of the first start after the lists. With a display that lies down the keys are in the place of the picture.
pub static HELLOS: Note = Note::new("start.hello", FLOATS, OXIFLIPPER, HELLO, WHAT_IT_IS).ok(NEXT).back(SKIP);
pub static SIX_KEYS: Note = Note::new("start.arrows", Sign::Dolphin, KEYS, ARROWS_MOVE, OK_OPENS).ok(NEXT).back(SKIP);
/// Where the person learns to hold Back, OK is what goes past it.
pub static HOLDS_BACK: Note = Note::new("start.back", Sign::Icon(Icon::Lock), WHEREVER, HOLD_BACK, FROM_THERE).ok(SKIP);

const fn all_set(name: &'static str, act: Act, body: Word) -> Note {
    Note::new(name, Sign::Act(act), OXIFLIPPER, ALL_SET, body)
}

pub static SAME_AS_EVER: Note = all_set("start.kept", Act::Cheers, SAME_PASSCODE).ok(START);
pub static ALL_CAME_ALONG: Note = all_set("start.kept", Act::Cheers, CAME_ALONG).ok(START);
/// On the others both keys do the same.
pub static FIRST_THING: Note = all_set("start.nothing", Act::Floats, FIRST_CARD).ok(READ).back(LATER);
pub static WITHOUT_CARD: Note = all_set("start.card", Act::Misses, SAVES_ON_CARD).ok(GO_ON);
pub static READY: Note = all_set("start.ready", Act::Floats, NOTHING_MORE).ok(START);
