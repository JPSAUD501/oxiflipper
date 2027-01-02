// SPDX-License-Identifier: GPL-3.0-only

//! Counts what each kind of screen takes to draw, with what a person mostly finds in it and with the hardest texts that
//! we know, in every way to hold the device, in our letters and in those of a theme. scripts/pictures-test/run.py runs it in the emulator.

#![no_std]
#![no_main]

use core::{cell::UnsafeCell, hint::black_box};

use cortex_m::{asm, peripheral::DWT};
use defmt_rtt as _;
use oxiflipper_design::{
    Alphabet, Canvas, Fact, Frame, Icon, Keyboard, Moment, Reached, Scroll, Text, Turn, Typewriter, Weight,
    theme::{self, Face, Form, Theme},
};
use panic_probe as _;

#[allow(dead_code, unused_macros, reason = "only for the cage")]
#[path = "../src/arena.rs"]
mod arena;
// With the handlers of short calls, or it would be quicker than the firmware.
#[allow(dead_code, reason = "no app runs")]
#[path = "../src/cage.rs"]
mod cage;
#[path = "../src/clock.rs"]
#[expect(dead_code, reason = "it has no date to put back")]
mod clock;
#[path = "trial/kinds.rs"]
mod kinds;
// It copies and clears as the firmware does.
#[path = "../rescue/src/memory.rs"]
mod memory;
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
/// the display does not have, two draw hundreds of letters with accents, one over the other, one lays out 48 names and
/// values, one measures a text of several kinds of letters to its end, and one has four long texts. The shapes are ten,
/// each as large as the picture.
const HARD: [(&str, u32); 9] = [
    ("journey", 9),
    ("pad", 13),
    ("value", 15),
    ("details", 12),
    ("details that OK writes", 21),
    ("page that OK runs", 18),
    ("words in shapes", 15),
    ("shapes", 12),
    // Only with a theme that has no letter of ours for a part of the text.
    ("lock", 9),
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
    /// Its place in [`Themes`], after ours.
    theme: usize,
}

/// The most that a theme can ask for: every letter takes as much room as ours, so all of them are written, and has all of its
/// dots. In the second one a letter is missing that comes late in a text, so what was measured is written in ours.
struct Themes([Theme<'static>; 2]);

struct Keys {
    keyboard: Keyboard,
    typewriter: Typewriter,
}

impl Longest {
    fn count(
        &mut self,
        draw: Draw,
        (keys, themes): (&Keys, &Themes),
        with: (usize, usize, usize),
        words: [&str; 4],
        facts: &[Fact<'_>],
    ) {
        let turns = Turn::ALL.into_iter().flat_map(|turn| [0, 1_000, u32::MAX].map(|age| (turn, age)));
        for ((turn, age), theme) in turns.flat_map(|turn| (0..=themes.0.len()).map(move |theme| (turn, theme))) {
            let worn = theme.checked_sub(1).map(|theme| &themes.0[theme]);
            let scroll = &scroll(with.2);
            let given = Given { words, facts, scroll, keyboard: &keys.keyboard, typewriter: &keys.typewriter };
            let mut frame = Frame::new();
            let moment = Moment { now: age, age, ..Moment::default() };
            let before = DWT::cycle_count();
            draw(&mut Canvas::new(black_box(&mut frame), turn, moment).in_theme(worn), &given);
            let beats = DWT::cycle_count().wrapping_sub(before);
            black_box(&frame);
            if beats > self.beats {
                *self = Self { beats, with, theme };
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
    let themes = &Themes(["", "z"].map(theme_without));
    let given = (keys, themes);
    for (name, draw) in KINDS {
        let is_read = name.starts_with("page") || name.starts_with("details");
        let mut ordinary = Longest::default();
        let words = if name.starts_with("page") { ["demo.txt", ORDINARY_PAGE, "", ""] } else { ORDINARY };
        ordinary.count(*draw, given, (0, 0, 0), words, ORDINARY_FACTS);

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
                hardest.count(*draw, given, (at, place, way), words, facts);
            }
        }
        let Longest { beats, with: (at, place, way), theme } = hardest;
        let told = Text::<56>::from_format(format_args!(
            "{name}: {}, {} us ({at} {place} {way} {theme})",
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

fn theme_without(letter: &str) -> Theme<'static> {
    const ICONS: usize = Icon::ALL.len() * Theme::ICON;
    // It is made once for each of the two, and they stay.
    static ROOMS: [Room; 2] = [const { Room(UnsafeCell::new([[0; _]; _])) }; 2];
    static ICON_DOTS: [u8; ICONS] = [0xFF; ICONS];
    let room = &ROOMS[usize::from(!letter.is_empty())];
    // SAFETY: nothing else runs, and `main` asks once for each.
    let rooms = unsafe { &mut *room.0.get() };
    let faces = [(Face::Regular, Weight::Regular), (Face::Bold, Weight::Bold), (Face::Numerals, Weight::Bold)];
    faces.into_iter().zip(rooms).fold(Theme::new(u64::MAX, &ICON_DOTS), |theme, ((face, weight), bytes)| {
        let rows = (1 << (face.foot() + 1)) - 1;
        let (form, first, last) = (Form::of(rows), theme::Alphabet::FIRST, u8::MAX);
        bytes[..4].copy_from_slice(&theme::Alphabet::start(rows, first, last));
        let mut end = theme::Alphabet::head(first, last);
        bytes[4..][..2].copy_from_slice(&theme::Alphabet::place(end as u16, form));
        for (code, at) in (first..=last).zip(1..) {
            let own = char::from(code);
            let both = Text::<8>::from_format(format_args!("{own}{own}"));
            let one = Text::<4>::from_format(format_args!("{own}"));
            let width = (weight.width(both.as_str()) - weight.width(one.as_str())) as usize;
            if one.as_str() != letter {
                let columns = &mut bytes[end..][..form.bytes() * width.min(theme::Alphabet::WIDEST)];
                let column = form.column(rows);
                columns.chunks_exact_mut(form.bytes()).for_each(|dots| dots.copy_from_slice(&column[..form.bytes()]));
                end += columns.len();
            }
            bytes[4 + 2 * at..][..2].copy_from_slice(&theme::Alphabet::place(end as u16, form));
        }
        theme.with(face, defmt::unwrap!(theme::Alphabet::of(bytes)))
    })
}

struct Room(UnsafeCell<[[u8; 4 * 1024]; 3]>);

// SAFETY: this program has one thread and no interrupts.
unsafe impl Sync for Room {}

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
