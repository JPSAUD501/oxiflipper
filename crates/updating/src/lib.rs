// SPDX-License-Identifier: GPL-3.0-only

//! What the updater shows while there is no firmware to show anything: which step runs, one bar for the whole update, and
//! what to do when it fails.
//!
//! It draws the pieces of `crates/design` itself, without a [`View`](oxiflipper_design::View), which would bring all of
//! the others along: the updater runs from RAM, and shares it with its work.

#![no_std]
#![forbid(unsafe_code)]

mod words;

use oxiflipper_design::{Align, Area, Canvas, Frame, Icon, Journey, LINE, Line, Moment, Turn, Weight};
use oxiflipper_ui::{Choice, Language, options::Value};
use oxiflipper_update::{Part, Problem, Reason, Step};

pub use words::{reason, step};

/// Beside the end of the last update: who asked for it, from where, and how they read. The updater does not know.
pub const ASKED: &str = "update/.asked";
/// So much of the way to a new version is done when the device restarts, in percent. The updater goes on from there.
pub const COPIED: u8 = 60;
/// The hardware that this is for, and nothing else.
const TARGET: u32 = 7;

const LANGUAGE: &str = "Language: ";
const HELD: &str = "Held: ";

/// How a person reads, and holds the device.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Reader {
    pub language: Language,
    pub turn: Turn,
}

/// Another firmware leaves no word of it.
impl Default for Reader {
    fn default() -> Self {
        Self { language: Language::English, turn: Turn::Landscape }
    }
}

impl Reader {
    /// The two lines of [`ASKED`] that are for the updater.
    pub fn lines(self) -> Line {
        Line::from_format(format_args!("{LANGUAGE}{}\n{HELD}{}\n", self.language.key(), Choice::key(self.turn)))
    }

    /// From the text of [`ASKED`].
    pub fn read(asked: &str) -> Self {
        let value = |key| asked.lines().find_map(|line| line.strip_prefix(key));
        let old = Self::default();
        Self {
            language: value(LANGUAGE).and_then(Language::read).unwrap_or(old.language),
            turn: value(HELD).and_then(Turn::read).unwrap_or(old.turn),
        }
    }
}

/// The place of a bar that stood at `begin` when the updater began, now that this much of its work is done. All of them
/// are in percent.
pub fn further(begin: u8, done: u8) -> u8 {
    let left = 100_u16.saturating_sub(begin.into());
    begin + (left * u16::from(done.min(100)) / 100) as u8
}

#[derive(Clone, Copy)]
pub enum Shows<'a> {
    /// The step that runs, and where the bar is, in percent of the whole update.
    Going(Step, u8),
    Installed,
    /// The firmware is there, and its files for the card are not.
    WithoutFiles(&'a Problem),
    /// The version of before starts again.
    Kept(&'a Problem),
    /// There is no firmware, and the updater waits for the person.
    Waits(&'a Problem),
}

impl Shows<'_> {
    /// `age` is in milliseconds, and moves the sea.
    pub fn draw(self, frame: &mut Frame, reader: Reader, age: u32) {
        let Reader { language, turn } = reader;
        let canvas = &mut Canvas::new(frame, turn, Moment { age, ..Moment::default() });
        let (problem, heading, next) = match self {
            Self::Going(step, done) => {
                let (heading, body) = (words::doing(step).of(language), words::LEAVE.of(language));
                return Journey { heading, body, percent: done }.draw(canvas);
            }
            Self::Installed => {
                let (heading, body) = (words::INSTALLED.of(language), words::STARTING.of(language));
                return Journey { heading, body, percent: 100 }.draw(canvas);
            }
            Self::WithoutFiles(problem) => (problem, words::INSTALLED, words::NO_FILES),
            Self::Kept(problem) => (problem, words::NOT_INSTALLED, words::STILL_HERE),
            Self::Waits(problem) => (problem, words::NO_FIRMWARE, what_to_do(problem)),
        };
        // Which file of the package it was changes nothing in what to do, and its name is wider than portrait.
        let part = problem.part.filter(|part| matches!(part, Part::Pointer));
        let reason = words::reason(&Problem { part, ..*problem }, TARGET, language);
        draw_problem(canvas, heading.of(language), [reason.as_str(), next.of(language)]);
    }
}

/// How the person gets a firmware again. Whatever it is, the updater goes on when the card is put in or OK is pressed.
const fn what_to_do(problem: &Problem) -> oxiflipper_ui::Both {
    match problem.reason {
        Reason::CardRead | Reason::CardWrite => words::CARD_AGAIN,
        Reason::NotWritten | Reason::NotEqual | Reason::ChipOptions | Reason::Unknown => words::PRESS_OK,
        Reason::NoRoom(_) => words::MAKE_ROOM,
        _ => words::COPY_AGAIN,
    }
}

fn draw_problem(canvas: &mut Canvas<'_>, heading: &str, words: [&str; 2]) {
    /// Between two lines that say different things.
    const AIR: i32 = 3;
    let portrait = canvas.is_portrait();
    let align = if portrait { Align::Center } else { Align::Left };
    let mut area = canvas.area().inset(2, 1);
    if portrait {
        let x = (canvas.width() - 2 * Icon::SIZE) / 2;
        canvas.draw_large(Icon::Warning.drawing(), x, area.y);
        area.take_top(2 * Icon::SIZE + AIR);
    } else {
        canvas.draw(Icon::Warning.drawing(), area.x, area.y);
    }
    let beside = if portrait { 0 } else { Icon::SIZE + AIR };
    let place = Area { x: area.x + beside, width: area.width - beside, ..area };
    let taken = canvas.write_lines(heading, place, align, Weight::Bold);
    area.take_top(taken * LINE + if portrait { AIR } else { 1 });
    for text in words {
        let taken = canvas.write_lines(text, area, align, Weight::Regular);
        area.take_top(taken * LINE + if portrait { AIR } else { 0 });
    }
}

/// Each picture with made-up things in it.
pub fn scenes(give: &mut dyn FnMut(&'static str, Shows<'_>)) {
    for (name, step, done) in [
        ("package", Step::Package, 60),
        ("check", Step::Check, 65),
        ("save", Step::Save, 68),
        ("write", Step::Write, 78),
        ("compare", Step::Compare, 84),
        ("files", Step::Files, 92),
        ("clean", Step::Clean, 97),
    ] {
        give(name, Shows::Going(step, done));
    }
    give("installed", Shows::Installed);
    let no_files = Step::Files.problem(Reason::Damaged).with(Part::Resources);
    give("without-files", Shows::WithoutFiles(&no_files));
    let damaged = Step::Check.problem(Reason::Damaged).with(Part::Resources);
    give("kept", Shows::Kept(&damaged));
    give("kept-pointer", Shows::Kept(&Step::Package.problem(Reason::NotWhole).with(Part::Pointer)));
    give("waits-package", Shows::Waits(&Step::Check.problem(Reason::NotWhole).with(Part::Resources)));
    give("waits-card", Shows::Waits(&Step::Package.problem(Reason::CardRead)));
    give("waits-room", Shows::Waits(&Step::Save.problem(Reason::NoRoom(0)).with(Part::Backup)));
    give("waits-chip", Shows::Waits(&Step::Write.problem(Reason::NotWritten)));
}
