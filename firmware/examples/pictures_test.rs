// SPDX-License-Identifier: GPL-3.0-only

//! Counts what each kind of screen takes to draw, with what a person mostly finds in it and with the hardest texts that
//! we know, in every way to hold the device. scripts/pictures-test/run.py runs it in the emulator.

#![no_std]
#![no_main]

use core::hint::black_box;

use cortex_m::{asm, peripheral::DWT};
use defmt_rtt as _;
use oxiflipper_design::{Alphabet, Canvas, Fact, Frame, Keyboard, Moment, Reached, Scroll, Text, Turn, Typewriter};
use panic_probe as _;

#[path = "../src/clock.rs"]
#[expect(dead_code, reason = "it has no date to put back")]
mod clock;
#[path = "trial/kinds.rs"]
mod kinds;
#[expect(dead_code, reason = "it keeps no picture")]
#[path = "trial/report.rs"]
mod report;
#[expect(dead_code, reason = "only who writes the flash looks at one that it does not take")]
#[path = "../src/semaphore.rs"]
mod semaphore;

use kinds::{Draw, Given, KINDS};
use report::Findings;

/// The longest that a picture may keep everything else waiting, in milliseconds.
const MOST: u32 = 8;
/// The kinds that take longer than that with the hardest texts, and how long they may. Two of them spell each letter that
/// the display does not have, two draw hundreds of letters with accents, one over the other, and one measures a text of
/// several kinds of letters to its end. The shapes are ten, each as large as the picture.
const HARD: [(&str, u32); 6] = [
    ("pad", 13),
    ("value", 15),
    ("details that OK writes", 18),
    ("page that OK runs", 18),
    ("words in shapes", 18),
    ("shapes", 13),
];
/// An app has room for this much text on a screen, and a few bytes for what is around it.
const LONGEST: usize = 3780;
const MOST_FACTS: usize = 48;

/// Each is said again and again until there is no more room.
const PARTS: &[&str] = &[
    "\n",
    "\t",
    " ",
    "a",
    "i",
    "W",
    "8",
    "-",
    ".a",
    "a ",
    "a-",
    "a\n",
    "a b\n",
    "ã",
    "ã ",
    "Ж",
    "京",
    "京 ",
    "京\n",
    "…",
    "🐬",
    "🐬-",
    "word ",
    "a_word-that goes.on ",
    "abcdefghijklmnopqrstuvwxyz ",
];
const ORDINARY: [&str; 4] = ["Garage gate", "433.92", "Hold it close to the back", "Details"];
const ORDINARY_FACTS: &[Fact<'static>] = &[
    Fact::new("Protocol", "Princeton"),
    Fact { sideways: true, ..Fact::new("Speed", "Automatic") },
    Fact::new("Key", "00 00 00 00 00 95 D5 D4"),
    Fact::new("Bits", "24"),
];
const ORDINARY_PAGE: &str = "REM Opens a page\nDELAY 500\nGUI r\nDELAY 200\nSTRING https://example.com\nENTER\n";

/// The most beats that any of them took, and what it was with.
#[derive(Default)]
struct Longest {
    beats: u32,
    with: (usize, usize, usize),
}

struct Keys {
    keyboard: Keyboard,
    typewriter: Typewriter,
}

impl Longest {
    fn count(&mut self, draw: Draw, keys: &Keys, with: (usize, usize, usize), words: [&str; 4], facts: &[Fact<'_>]) {
        for (turn, age) in Turn::ALL.into_iter().flat_map(|turn| [0, 1_000, u32::MAX].map(|age| (turn, age))) {
            let scroll = &scroll(with.2);
            let given = Given { words, facts, scroll, keyboard: &keys.keyboard, typewriter: &keys.typewriter };
            let mut frame = Frame::new();
            let moment = Moment { now: age, age, ..Moment::default() };
            let before = DWT::cycle_count();
            draw(&mut Canvas::new(black_box(&mut frame), turn, moment), &given);
            let beats = DWT::cycle_count().wrapping_sub(before);
            black_box(&frame);
            if beats > self.beats {
                *self = Self { beats, with };
            }
        }
    }
}

#[cortex_m_rt::entry]
fn main() -> ! {
    let mut core = defmt::unwrap!(cortex_m::Peripherals::take());
    core.DCB.enable_trace();
    core.DWT.enable_cycle_counter();
    clock::start();
    let mut found = Findings;
    let mut room = [0; LONGEST];
    let keys = &Keys {
        typewriter: Typewriter::new("ç", |_| true),
        keyboard: defmt::unwrap!(Keyboard::new(Alphabet::Name, 64).with_text("Garage")),
    };
    for (name, draw) in KINDS {
        let is_read = name.starts_with("page") || name.starts_with("details");
        let mut ordinary = Longest::default();
        let words = if name.starts_with("page") { ["demo.txt", ORDINARY_PAGE, "", ""] } else { ORDINARY };
        ordinary.count(*draw, keys, (0, 0, 0), words, ORDINARY_FACTS);

        let mut hardest = Longest::default();
        for (part, at) in PARTS.iter().zip(0..) {
            let text = fill(&mut room, part);
            let facts = facts(text);
            let ways = if is_read { WAYS } else { 1 };
            for (place, way) in (0..PLACES).flat_map(|place| (0..ways).map(move |way| (place, way))) {
                let (words, facts) = match place {
                    0..4 => (core::array::from_fn(|at| if at == place { text } else { "a" }), ORDINARY_FACTS),
                    4 => (split(text), ORDINARY_FACTS),
                    5 => (["a"; 4], &facts[1..]),
                    _ => (["a"; 4], &facts[..1]),
                };
                hardest.count(*draw, keys, (at, place, way), words, facts);
            }
        }
        let Longest { beats, with: (at, place, way) } = hardest;
        let told = Text::<56>::from_format(format_args!(
            "{name}: {}, {} us ({at} {place} {way})",
            ordinary.beats / 64,
            beats / 64
        ));
        let most = HARD.iter().find(|(hard, _)| hard == name).map_or(MOST, |(_, most)| *most);
        // None at all is a counter that stands still.
        found.is(told.as_str(), (1..=most * 64_000).contains(&beats));
    }
    found.end();
    loop {
        asm::wfi();
    }
}

/// Where all of a text is: in one of the four places for words, in all four, in many facts, or in one.
const PLACES: usize = 7;
/// How a person comes to a place in a text between two pictures.
const WAYS: usize = 5;

fn scroll(way: usize) -> Scroll {
    let (scroll, pages) = match way {
        0 => (Scroll::down(1), 0),
        1 => (Scroll::down(100), 2),
        2 => (Scroll::down(i32::MAX), 0),
        3 => (Scroll::at(LONGEST / 2), -2),
        _ => (Scroll::end(), -2),
    };
    scroll.reach(Reached { pages, ..scroll.reached() });
    scroll
}

fn fill<'a>(room: &'a mut [u8; LONGEST], part: &str) -> &'a str {
    let end = LONGEST / part.len() * part.len();
    room.chunks_exact_mut(part.len()).for_each(|place| place.copy_from_slice(part.as_bytes()));
    defmt::unwrap!(core::str::from_utf8(&room[..end]).ok())
}

fn split<const COUNT: usize>(text: &str) -> [&str; COUNT] {
    let at = |part: usize| text.floor_char_boundary(text.len() * part / COUNT);
    core::array::from_fn(|part| &text[at(part)..at(part + 1)])
}

/// All of it in one value, and then in many names and values.
fn facts(text: &str) -> [Fact<'_>; 1 + MOST_FACTS] {
    let parts = split::<{ 2 * MOST_FACTS }>(text);
    core::array::from_fn(|at| match at {
        0 => Fact { sideways: true, ..Fact::new("n", text) },
        at => Fact::new(parts[2 * at - 2], parts[2 * at - 1]),
    })
}
