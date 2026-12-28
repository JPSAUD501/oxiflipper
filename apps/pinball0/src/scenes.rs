// SPDX-License-Identifier: GPL-3.0-only

//! The ways to each screen, for the pictures in docs/screens/apps.

use oxiflipper_design::Key;
use oxiflipper_kit::{Card, Scene, Step};

const LEFT: Step = Step::Press(Key::Left);
const DOWN: Step = Step::Press(Key::Down);
const UP: Step = Step::Press(Key::Up);
const OK: Step = Step::Press(Key::Ok);
const BACK: Step = Step::Press(Key::Back);
/// Whoever does not touch a key loses the ball of the third table in this time.
const LOSE: Step = Step::Wait(5_000);

const EMPTY: Card = Card::In(&[]);
/// The most that can be on the card, so that the longest numbers are seen to fit.
const PLAYED: Card = Card::In(&[
    (".best/ours/reef.txt", "Filetype: Oxiflipper Pinball0 Best\nVersion: 1\nPoints: 4294967295\n"),
    (".best/ours/whirlpool.txt", "Filetype: Oxiflipper Pinball0 Best\nVersion: 1\nPoints: 116550\n"),
]);
const TESTS: Card =
    Card::In(&[(".pinball0.conf", "Filetype: Pinball0 Settings File\nVersion: 1\nVibrate: 1\nDebug: 1\n")]);

const GOOD: &str = "{\"balls\": [{\"position\": [300, 100]}]}";
const TOO_LONG: &str = match core::str::from_utf8(&[b' '; 8192]) {
    Ok(spaces) => spaces,
    Err(_) => "",
};
const TOO_MANY_BALLS: &str = "{\"balls\": [\n{\"position\": [9, 9]} {\"position\": [9, 9]} {\"position\": [9, 9]} {\"position\": [9, 9]} \
     {\"position\": [9, 9]} {\"position\": [9, 9]} {\"position\": [9, 9]} {\"position\": [9, 9]} \
     {\"position\": [9, 9]} {\"position\": [9, 9]} {\"position\": [9, 9]} {\"position\": [9, 9]} \
     {\"position\": [9, 9]} {\"position\": [9, 9]} {\"position\": [9, 9]} {\"position\": [9, 9]} \
     {\"position\": [9, 9]} {\"position\": [9, 9]} {\"position\": [9, 9]} {\"position\": [9, 9]} \
     {\"position\": [9, 9]} {\"position\": [9, 9]} {\"position\": [9, 9]} {\"position\": [9, 9]} \
     {\"position\": [9, 9]} {\"position\": [9, 9]} {\"position\": [9, 9]} {\"position\": [9, 9]} \
     {\"position\": [9, 9]} {\"position\": [9, 9]} {\"position\": [9, 9]} {\"position\": [9, 9]} \
     {\"position\": [9, 9]}]}";

const FROM_CARD: &[Step] = &[DOWN, DOWN, DOWN, DOWN, DOWN, OK, OK];

/// One file on the card, and that one is chosen.
const fn chosen(name: &'static str, card: &'static [(&'static str, &'static str)]) -> Scene {
    Scene { name, card: Card::In(card), steps: FROM_CARD }
}

pub const SCENES: &[Scene] = &[
    Scene { name: "as it opens", card: EMPTY, steps: &[] },
    Scene { name: "a ball waits for OK", card: EMPTY, steps: &[OK] },
    Scene { name: "in the middle of a game", card: EMPTY, steps: &[OK, OK, Step::Wait(1_000)] },
    Scene { name: "a table with letters", card: EMPTY, steps: &[DOWN, OK, OK, Step::Wait(800)] },
    Scene { name: "a table with turbos", card: EMPTY, steps: &[DOWN, DOWN, OK, OK] },
    Scene { name: "a table with portals", card: EMPTY, steps: &[DOWN, DOWN, DOWN, OK, OK, Step::Wait(1_000)] },
    Scene { name: "a table with one ball", card: EMPTY, steps: &[DOWN, DOWN, DOWN, DOWN, OK] },
    Scene {
        name: "one more push would be a tilt",
        card: EMPTY,
        steps: &[OK, OK, Step::Wait(500), UP, Step::Wait(500), UP, Step::Wait(500)],
    },
    Scene {
        name: "tilt",
        card: EMPTY,
        steps: &[OK, OK, Step::Wait(500), UP, Step::Wait(500), UP, Step::Wait(500), UP],
    },
    Scene { name: "paused", card: PLAYED, steps: &[OK, OK, Step::Wait(2_000), BACK] },
    Scene { name: "the best that is too long for its row", card: PLAYED, steps: &[OK, OK, BACK, DOWN, DOWN, DOWN] },
    Scene { name: "over", card: PLAYED, steps: &[DOWN, DOWN, OK, OK, LOSE, OK, LOSE, OK, LOSE] },
    Scene {
        name: "over, with a best that is not on the card",
        card: EMPTY,
        steps: &[DOWN, DOWN, OK, OK, Step::PullCard, LOSE, OK, LOSE, OK, LOSE, UP],
    },
    Scene { name: "a game that is paused in the list", card: EMPTY, steps: &[OK, OK, BACK, BACK] },
    Scene { name: "another table would end it", card: EMPTY, steps: &[OK, OK, BACK, BACK, DOWN, DOWN, OK] },
    Scene { name: "settings", card: EMPTY, steps: &[UP, UP, OK] },
    Scene {
        name: "a setting that is not on the card",
        card: Card::Out,
        steps: &[UP, UP, OK, DOWN, DOWN, DOWN, OK, DOWN],
    },
    Scene { name: "the test tables", card: TESTS, steps: &[UP, UP, UP, UP] },
    Scene { name: "a ball that is moved by hand", card: TESTS, steps: &[UP, UP, UP, UP, UP, UP, OK, LEFT] },
    Scene { name: "how to play", card: EMPTY, steps: &[UP, OK] },
    Scene { name: "no table on the card", card: EMPTY, steps: &[DOWN, DOWN, DOWN, DOWN, DOWN, OK] },
    Scene {
        name: "tables on the card",
        card: Card::In(&[
            ("tables/01_The table with a rather long name.json", GOOD),
            ("tables/02_Garden.json", GOOD),
            ("tables/notes.txt", ""),
        ]),
        steps: FROM_CARD,
    },
    chosen("not all of the table", &[("01_The table with a rather long name.json", LEFT_OUT)]),
    chosen("not JSON", &[("02_Garden.json", "{\n  \"balls\": [\n")]),
    chosen("a number that is too large", &[("02_Garden.json", "{\n  \"balls\": [{\"position\": [99999999, 1]}]}")]),
    chosen("a table that is too large", &[("02_Garden.json", TOO_LONG)]),
    chosen("no ball", &[("02_Garden.json", "{}")]),
    chosen("too many balls", &[("02_Garden.json", TOO_MANY_BALLS)]),
    chosen("nobody waits for a signal", &[("02_Garden.json", NOBODY_WAITS)]),
    chosen("nobody sends a signal", &[("02_Garden.json", NOBODY_SENDS)]),
    Scene {
        name: "the card went away",
        card: Card::In(&[("02_Garden.json", GOOD)]),
        steps: &[DOWN, DOWN, DOWN, DOWN, DOWN, OK, Step::PullCard, OK],
    },
];

const LEFT_OUT: &str = "{\"balls\": [{\"position\": [300, 100]}],\n\"rails\": [{\"start\": [0, 300]}]}";
const NOBODY_WAITS: &str =
    "{\"balls\": [{\"position\": [300, 100]}], \"bumpers\": [{\"position\": [9, 9], \"signal\": {\"tx\": 12}}]}";
const NOBODY_SENDS: &str =
    "{\"balls\": [{\"position\": [300, 100]}], \"bumpers\": [{\"position\": [9, 9], \"signal\": {\"rx\": 12}}]}";
