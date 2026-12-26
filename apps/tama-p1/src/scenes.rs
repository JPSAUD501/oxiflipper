// SPDX-License-Identifier: GPL-3.0-only

//! The screens for the pictures. The program here is one of ours that does nothing, and the creature is one of ours
//! too: what belongs to the toy is not in this repository.

use oxiflipper_design::Key;
use oxiflipper_kit::{Card, Scene, Step};

const ROM_LENGTH: usize = 12_288;

/// Two words of a program that is otherwise zero, from the first address on. Every byte is a letter too, because the
/// files of a scene are texts.
const fn program(at: usize, words: [[u8; 2]; 2]) -> [u8; ROM_LENGTH] {
    let mut bytes = [0; ROM_LENGTH];
    let mut index = 0;
    while index < 4 {
        bytes[2 * at + index] = words[index / 2][index % 2];
        index += 1;
    }
    bytes
}

const fn text(bytes: &'static [u8]) -> &'static str {
    match str::from_utf8(bytes) {
        Ok(text) => text,
        Err(_) => panic!("a scene has only letters"),
    }
}

/// It jumps to where it is, for ever.
const STILL: &str = text(&program(0x200, [[0, 1], [0, 0]]));
/// It jumps to the page 18, which is not there.
const LOST: &str = text(&program(0x100, [[0x0E, 0x58], [0, 0]]));
const EMPTY: &str = text(&[0; ROM_LENGTH]);

/// A pet that stands at the start of the program, with the display on.
const PET: &str = text(&pet());

const fn pet() -> [u8; 821] {
    let mut bytes = [0; 821];
    let start = *b"TLST\x02\x00\x01";
    let mut at = 0;
    while at < start.len() {
        bytes[at] = start[at];
        at += 1;
    }
    // The page of the next jump, the keys' comparison, and the buzzer that is off.
    bytes[13] = 1;
    bytes[693 + 0x41] = 0xF;
    bytes[693 + 0x54] = 0xF;
    bytes
}

const CREATURE: [&[u8; 32]; 16] = [
    b"................................",
    b"................................",
    b"...............##...............",
    b"............########............",
    b"...........#........#...........",
    b"..........#..........#..........",
    b".........#..##....##..#.........",
    b".........#..##....##..#.........",
    b"........##............##........",
    b".......#.#....####....#.#.......",
    b".......#.#.....##.....#.#.......",
    b"........##............##........",
    b"..........#..........#..........",
    b"...........##########...........",
    b"...........###....###...........",
    b"................................",
];
/// The creature, with the first icon and the last one, and with all of them.
const SEEN: &str = text(&seen(CREATURE, 0x81));
const WITH_ALL: &str = text(&seen(CREATURE, 0xFF));

const fn seen(rows: [&[u8; 32]; 16], icons: u8) -> [u8; 164] {
    let mut bytes = [0; 164];
    let mut row = 0;
    while row < 16 {
        let mut column = 0;
        while column < 32 {
            let wire = match column {
                0..=7 => column,
                8..=15 => column + 1,
                16..=23 => 52 - column,
                _ => 51 - column,
            };
            if rows[row][column] == b'#' {
                bytes[4 + digit(wire, row)] |= 1 << (row % 4);
            }
            column += 1;
        }
        row += 1;
    }
    bytes[4 + digit(8, 0)] |= icons & 0xF;
    bytes[4 + digit(28, 12)] |= icons >> 4;
    bytes
}

/// Where the display's memory has this row of a wire.
const fn digit(wire: usize, row: usize) -> usize {
    row / 8 * 0x50 + 2 * wire + row % 8 / 4
}

macro_rules! with_screen {
    ($screen:literal, $seen:ident) => {
        Card::In(&[
            ("rom.bin", STILL),
            ("save.bin", PET),
            ("seen.bin", $seen),
            ("settings.txt", concat!("Filetype: Oxiflipper Tamagotchi Settings\nVersion: 1\nScreen: ", $screen, "\n")),
        ])
    };
}

const ALIVE: Card = with_screen!("Big", SEEN);
const TURNED: Card = with_screen!("Turned left", SEEN);

const UP: Step = Step::Press(Key::Up);
const DOWN: Step = Step::Press(Key::Down);
const OK: Step = Step::Press(Key::Ok);
const BACK: Step = Step::Press(Key::Back);

pub const ALL: &[Scene] = &[
    Scene { name: "the pet", card: ALIVE, steps: &[] },
    Scene { name: "small, with every icon", card: with_screen!("Small", WITH_ALL), steps: &[] },
    Scene { name: "full", card: with_screen!("Full", SEEN), steps: &[] },
    Scene { name: "turned to the left", card: TURNED, steps: &[] },
    Scene { name: "turned to the right", card: with_screen!("Turned right", SEEN), steps: &[] },
    Scene { name: "paused", card: ALIVE, steps: &[BACK] },
    Scene { name: "faster", card: ALIVE, steps: &[BACK, DOWN, OK] },
    Scene { name: "on another screen", card: TURNED, steps: &[BACK, DOWN, DOWN] },
    Scene { name: "saved", card: ALIVE, steps: &[BACK, UP, UP, UP, OK] },
    Scene { name: "the end of the list", card: ALIVE, steps: &[BACK, UP] },
    Scene { name: "the keys", card: ALIVE, steps: &[BACK, UP, UP, OK] },
    Scene { name: "the keys, turned", card: TURNED, steps: &[BACK, UP, UP, OK] },
    Scene { name: "a new egg", card: ALIVE, steps: &[BACK, UP, OK] },
    Scene { name: "paused, with no card", card: ALIVE, steps: &[Step::PullCard, BACK, UP, UP, UP] },
    Scene { name: "leaving with no card", card: ALIVE, steps: &[Step::PullCard, BACK, BACK] },
    Scene { name: "a saved pet that is none", card: Card::In(&[("rom.bin", STILL), ("save.bin", "TLST")]), steps: &[] },
    Scene { name: "a program that stops", card: Card::In(&[("rom.bin", LOST)]), steps: &[] },
    Scene { name: "no program", card: Card::In(&[]), steps: &[] },
    Scene { name: "no program to choose", card: Card::In(&[]), steps: &[OK] },
    Scene {
        name: "a program to choose",
        card: Card::In(&[("rom.bin", "no"), ("toy.bin", STILL)]),
        steps: &[OK, OK, OK],
    },
    Scene { name: "a file of another size", card: Card::In(&[("rom.bin", "no")]), steps: &[] },
    Scene { name: "a file that is no program", card: Card::In(&[("rom.bin", EMPTY)]), steps: &[] },
    Scene { name: "no card", card: Card::Out, steps: &[] },
];
