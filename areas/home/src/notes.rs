// SPDX-License-Identifier: GPL-3.0-only

//! The screens of home that say one thing. What each says is here as data, and what their keys do is where the screens are.

use oxiflipper_design::{Act, Icon};
use oxiflipper_ui::{Remark, Sign};

use crate::words::*;

pub type Note = oxiflipper_ui::Note<Word>;

const WARNING: Sign = Sign::Icon(Icon::Warning);
const FLOATS: Sign = Sign::Act(Act::Floats);

pub static CLOCK: Note =
    Note::new("clock", Sign::Icon(Icon::Clock), Word::CLOCK, NOTHING_MORE, NOTHING_MORE).ok(ALARMS);
pub static NOT_SET: Note =
    Note::new("clock", Sign::Icon(Icon::Clock), Word::CLOCK, Word::NOT_SET, NOTHING_MORE).ok(SET_IT);

/// The portrait and the name are those of the person, and the level in the place of the heading.
pub static PASSPORT: Note = Note::of_thing("passport", Sign::Dolphin, NEW_LEVEL, LAST_LEVEL).ok(GROWTH).more(SETTINGS);
pub static GOES_UP: Note = PASSPORT.ok(GO_UP);

const fn problem(heading: Word, body: Word) -> Note {
    Note::of_thing("problem", WARNING, heading, body)
}

pub static TOO_MANY_OPEN: Note = problem(TOO_MANY, GO_BACK_A_FEW);
pub static NOT_HERE: Note = problem(DOES_NOT_OPEN, NOT_MADE);
pub static IS_BUSY: Note = problem(NOT_SAVED, STILL_SAVING).ok(TRY_AGAIN);
pub static HAS_CHANGED: Note = problem(NOT_SAVED, LIST_CHANGED).ok(TRY_AGAIN);
pub static MENU_IS_FULL: Note = problem(MENU_FULL, TAKE_ONE_OUT).ok(CHOOSE);
pub static FAVORITES_ARE_FULL: Note = problem(FAVORITES_FULL, TAKE_ONE_OUT).ok(CHOOSE);
pub static IS_TOO_LONG: Note = problem(OVER_200, SHORTEN_IT);

pub static GONE: Note = Note::of_thing("gone", WARNING, NOT_THERE, MOVED).commits(REMOVE);
/// The folder where it was is there to look in.
pub static MOVED_AWAY: Note = GONE.right(FILES);
pub static IS_REMOVED: Note = Note::of_thing("removed", Sign::Icon(Icon::Check), REMOVED, ONLY_THE_ROW).ok(UNDO);
pub static NO_RECORD: Remark<Word> = Remark { sign: WARNING, heading: NOT_THERE, body: MOVED };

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

pub static UPDATED: Note = Note::of_thing("news.updated", Sign::Dolphin, ALL_SET, AS_IT_WAS);
pub static WITHOUT_FILES: Note = Note::of_thing("news.files", WARNING, FILES_MISSING, NEW_BUT);
pub static WITHOUT_SETTINGS: Note = Note::of_thing("news.settings", WARNING, CHECK_SETTINGS, SETTINGS_LOST);
pub static UPDATE_FAILED: Note = Note::of_thing("news.failed", WARNING, NOT_UPDATED, SAME_AS_BEFORE);
