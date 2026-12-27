// SPDX-License-Identifier: GPL-3.0-only

//! Games to open the app with, so that a picture is a step away from them.

use oxiflipper_design::Key;
use oxiflipper_kit::{Card, Scene, Step};

macro_rules! game {
    ($level:literal, $person:literal, $health:literal, $time:literal, $($more:literal),*) => {
        concat!(
            "Filetype: Oxiflipper DOOM Game\nVersion: 1\nLevel: ", $level, "\nPerson: ", $person, "\nHealth: ", $health,
            "\nTime: ", $time, "\n", $($more),*
        )
    };
}

const OK: Step = Step::Press(Key::Ok);
const UP: Step = Step::Press(Key::Up);
const BACK: Step = Step::Press(Key::Back);

const TIMES: (&str, &str) = ("best.txt", "Filetype: Oxiflipper DOOM Best\nVersion: 1\nTimes: 95 140 260\n");

/// A foe is two cells ahead, and another one is behind it.
pub const HALL: Card = Card::In(&[
    TIMES,
    (
        "game.txt",
        game!(
            "3",
            "1074790 1277952 32768",
            "64",
            "1900 7400",
            "Keys: 1\nItems: 1\nDoors: 512\n",
            "Seen: 0\nSeen: 0\nSeen: 0\nSeen: 0\nSeen: 0\nSeen: 0\nSeen: 0\nSeen: 0\n",
            "Seen: 0\nSeen: 0\nSeen: 0\nSeen: 0\nSeen: 0\nSeen: 0\nSeen: 0\nSeen: 0\n",
            "Seen: 523264\nSeen: 523264\nSeen: 1047552\nSeen: 523264\nSeen: 523264\nSeen: 0\n"
        ),
    ),
]);
/// In front of a door that takes a key, with none.
const LOCK: Card = Card::In(&[("game.txt", game!("1", "229376 313590 16384", "100", "300 300", ""))]);
/// A key in front of them, and a foe in the back.
const KEY: Card = Card::In(&[("game.txt", game!("1", "609484 950272 31200", "100", "900 900", ""))]);
/// A foe has the person within reach.
pub const REACHED: Card = Card::In(&[TIMES, ("game.txt", game!("3", "992870 1277952 32768", "28", "1900 7400", ""))]);
/// Half a step from the way out.
pub const EXIT: Card =
    Card::In(&[TIMES, ("game.txt", game!("1", "229376 641270 16384", "70", "2100 2100", "Items: 1\n"))]);
pub const LAST: Card = Card::In(&[TIMES, ("game.txt", game!("3", "950272 1689846 16384", "45", "6900 14300", ""))]);

pub const SCENES: &[Scene] = &[
    Scene { name: "before a game", card: Card::In(&[]), steps: &[] },
    Scene { name: "with a game to go on with", card: HALL, steps: &[] },
    Scene { name: "as it begins", card: Card::In(&[]), steps: &[OK] },
    Scene { name: "a foe in a hall", card: HALL, steps: &[OK] },
    Scene { name: "a ball that comes", card: HALL, steps: &[OK, Step::Wait(1_150)] },
    Scene { name: "a shot", card: HALL, steps: &[OK, Step::Wait(120), Step::Hold(Key::Ok)] },
    Scene { name: "a foe down, and one that comes", card: HALL, steps: &[OK, OK, OK, OK, OK] },
    Scene { name: "a key", card: KEY, steps: &[OK] },
    Scene { name: "a door that is locked", card: LOCK, steps: &[OK, UP] },
    Scene { name: "hurt", card: REACHED, steps: &[OK, Step::Wait(140)] },
    Scene { name: "paused", card: HALL, steps: &[OK, BACK] },
    Scene { name: "dead", card: REACHED, steps: &[OK, Step::Wait(8_000)] },
    Scene { name: "a level done", card: EXIT, steps: &[OK, UP] },
    Scene { name: "the last level done", card: LAST, steps: &[OK, UP] },
    Scene { name: "paused, with no card", card: Card::Out, steps: &[OK, BACK, UP] },
];
