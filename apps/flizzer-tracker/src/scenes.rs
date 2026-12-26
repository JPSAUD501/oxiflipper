// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::Key;
use oxiflipper_kit::{Card, Scene, Step};

const DOWN: Step = Step::Press(Key::Down);
const UP: Step = Step::Press(Key::Up);
const LEFT: Step = Step::Press(Key::Left);
const RIGHT: Step = Step::Press(Key::Right);
const OK: Step = Step::Press(Key::Ok);
const BACK: Step = Step::Press(Key::Back);
const HOLD: Step = Step::Hold(Key::Ok);

/// Every number in it is under 0x80, so the file is a text too: one row with one note, and one instrument.
macro_rules! tiny {
    () => {
        "FZT!SONG\x01TINY\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\x01\0\x06\x32\x01\0\0\0\0\0\x01\x30\x0f\0\0\x01\
         PLUCK\0\0\0\0\0\0\0\0\0\x02\0\0\x10\0\x30\0\0\x04\x28\0\0\x7f\x7f\0\x01"
    };
}

const EMPTY: Card = Card::In(&[]);
const TINY: Card = Card::In(&[("Tiny.fzt", tiny!())]);
/// The same, and then the name of its file, which is none.
const KEPT: Card = Card::In(&[("unsaved.song", concat!(tiny!(), "\0"))]);
/// It says that it has 127 patterns with 256 rows.
const LARGE: Card =
    Card::In(&[("Opera.fzt", "FZT!SONG\x01OPERA\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\x01\x06\x32\x01\0\0\0\0\0\x7f")]);
const OTHER: Card = Card::In(&[("Notes.fzt", "This is a text")]);

const fn scene(name: &'static str, steps: &'static [Step]) -> Scene {
    Scene { name, card: EMPTY, steps }
}

const fn with(card: Card, name: &'static str, steps: &'static [Step]) -> Scene {
    Scene { name, card, steps }
}

/// The three times Up and the OK at the start of most of them open the example, and its list is at the start again.
pub const ALL: &[Scene] = &[
    scene("as it opens", &[]),
    scene("the end of the first list", &[UP]),
    scene("a new song", &[DOWN, OK]),
    scene("the patterns of the example", &[UP, UP, UP, OK, DOWN, OK]),
    scene("a volume that changes", &[UP, UP, UP, OK, DOWN, OK, RIGHT, RIGHT, RIGHT, OK, UP]),
    scene(
        "an effect of the last channel but one",
        &[UP, UP, UP, OK, DOWN, OK, LEFT, LEFT, LEFT, LEFT, LEFT, LEFT, LEFT, LEFT],
    ),
    scene("the song plays", &[UP, UP, UP, OK, OK, Step::Wait(3_000)]),
    scene("only one channel is heard", &[UP, UP, UP, OK, OK, RIGHT, RIGHT, DOWN]),
    scene("what to do with a step", &[UP, UP, UP, OK, DOWN, OK, OK, HOLD]),
    scene("the effects", &[UP, UP, UP, OK, DOWN, OK, OK, HOLD, DOWN, DOWN, DOWN, OK, DOWN, DOWN, DOWN]),
    scene("before a pattern is cleared", &[UP, UP, UP, OK, DOWN, OK, OK, HOLD, UP, OK]),
    scene("the order", &[UP, UP, UP, OK, DOWN, DOWN, OK]),
    scene("a position", &[UP, UP, UP, OK, DOWN, DOWN, OK, OK]),
    scene("where the loop is", &[UP, UP, UP, OK, DOWN, DOWN, OK, OK, UP, UP, UP]),
    scene("a loop that is too short", &[DOWN, DOWN, OK, OK, UP, OK]),
    scene("the instruments", &[UP, UP, UP, OK, DOWN, DOWN, DOWN, OK]),
    scene("an instrument", &[UP, UP, UP, OK, DOWN, DOWN, DOWN, OK, OK]),
    scene("the end of an instrument", &[UP, UP, UP, OK, DOWN, DOWN, DOWN, OK, OK, UP]),
    scene("its waves", &[UP, UP, UP, OK, DOWN, DOWN, DOWN, OK, OK, DOWN, DOWN, OK, DOWN, DOWN]),
    scene("its envelope", &[UP, UP, UP, OK, DOWN, DOWN, DOWN, OK, OK, DOWN, DOWN, DOWN, OK, DOWN]),
    scene("its pitch", &[UP, UP, UP, OK, DOWN, DOWN, DOWN, OK, OK, DOWN, DOWN, DOWN, DOWN, OK, DOWN, DOWN, LEFT]),
    scene(
        "its filter",
        &[UP, UP, UP, OK, DOWN, DOWN, DOWN, OK, DOWN, OK, DOWN, DOWN, DOWN, DOWN, DOWN, OK, DOWN, DOWN, LEFT, LEFT],
    ),
    scene(
        "its ring modulation and its sync",
        &[UP, UP, UP, OK, DOWN, DOWN, DOWN, OK, OK, UP, UP, UP, UP, UP, UP, OK, DOWN, DOWN, LEFT],
    ),
    scene("its vibrato", &[UP, UP, UP, OK, DOWN, DOWN, DOWN, OK, OK, UP, UP, UP, UP, UP, OK, DOWN]),
    scene("its pulse", &[UP, UP, UP, OK, DOWN, DOWN, DOWN, OK, OK, UP, UP, UP, UP, OK, DOWN]),
    scene(
        "its program",
        &[UP, UP, UP, OK, DOWN, DOWN, DOWN, OK, DOWN, DOWN, OK, UP, UP, UP, OK, DOWN, DOWN, DOWN, DOWN],
    ),
    scene(
        "a step of its program",
        &[UP, UP, UP, OK, DOWN, DOWN, DOWN, OK, DOWN, DOWN, OK, UP, UP, UP, OK, DOWN, DOWN, DOWN, DOWN, OK, DOWN],
    ),
    scene(
        "the effects that only a program has",
        &[UP, UP, UP, OK, DOWN, DOWN, DOWN, OK, DOWN, DOWN, OK, UP, UP, UP, OK, DOWN, DOWN, DOWN, OK, OK, UP, UP],
    ),
    scene("the song", &[UP, UP, UP, OK, DOWN, DOWN, DOWN, DOWN, OK, DOWN]),
    scene("the room that is used", &[UP, UP, UP, OK, DOWN, DOWN, DOWN, DOWN, OK, UP]),
    scene("rows with notes in them", &[UP, UP, UP, OK, DOWN, DOWN, DOWN, DOWN, OK, DOWN, DOWN, DOWN, LEFT, LEFT]),
    scene(
        "before changes are lost",
        &[UP, UP, UP, OK, DOWN, DOWN, DOWN, DOWN, OK, DOWN, RIGHT, BACK, DOWN, DOWN, DOWN, OK, DOWN],
    ),
    scene("the pin", &[UP, UP, OK]),
    scene("how it works", &[UP, OK]),
    scene("a name for the file", &[DOWN, DOWN, DOWN, DOWN, DOWN, DOWN, OK]),
    scene("saved", &[UP, UP, UP, OK, DOWN, DOWN, DOWN, DOWN, DOWN, DOWN, OK, Step::Type("Joy")]),
    with(TINY, "a song of a file", &[DOWN, DOWN, DOWN, DOWN, DOWN, OK, OK]),
    with(TINY, "a song with one row", &[DOWN, DOWN, DOWN, DOWN, DOWN, OK, OK, DOWN, OK, RIGHT, RIGHT]),
    with(KEPT, "a song that was not saved", &[]),
    with(LARGE, "a song that is too large", &[DOWN, DOWN, DOWN, DOWN, DOWN, OK, OK]),
    with(OTHER, "a file of another kind", &[DOWN, DOWN, DOWN, DOWN, DOWN, OK, OK]),
    scene("no songs yet", &[DOWN, DOWN, DOWN, DOWN, DOWN, OK]),
    with(Card::Out, "no card", &[DOWN, DOWN, DOWN, DOWN, DOWN, DOWN, OK, Step::Type("Joy")]),
];
