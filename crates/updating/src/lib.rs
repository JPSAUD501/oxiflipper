// SPDX-License-Identifier: GPL-3.0-only

//! What the updater shows while there is no firmware to show anything: which step runs, one bar for the whole update, and
//! what to do when it fails.
//!
//! It draws the pieces of `crates/design` itself, without a [`View`](oxiflipper_design::View), which would bring all of
//! the others along: the updater runs from RAM, and shares it with its work.

#![no_std]
#![forbid(unsafe_code)]

mod words;

use oxiflipper_design::{Align, Area, Canvas, Drawing, Frame, Icon, Journey, LINE, Line, Moment, ROW, Turn, Weight};
use oxiflipper_ui::{
    Both, Choice, Language, Settings, Stays,
    words::{TURN_OFF, card, common::TRY_AGAIN},
};
use oxiflipper_update::{Part, Problem, Reason, Step};

pub use words::{reason, step};

/// Beside the end of the last update: who asked for it, from where, and how they read. The updater does not know.
pub const ASKED: &str = "update/.asked";
/// So much of the way to a new version is done when the device restarts, in percent. The updater goes on from there.
pub const COPIED: u8 = 60;

const LANGUAGE: &str = "Language: ";
const HELD: &str = "Held: ";

/// How a person reads, and holds the device.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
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
    /// Whoever begins an update keeps this, because the updater cannot ask again.
    pub fn of(settings: &Settings) -> Self {
        Self { language: settings.language, turn: settings.turn }
    }

    /// The two lines of [`ASKED`] that are for the updater.
    pub fn lines(self) -> Line {
        Line::from_format(format_args!("{LANGUAGE}{}\n{HELD}{}\n", self.language.key(), Choice::key(self.turn)))
    }

    /// From the text of [`ASKED`]. It looks at bytes, because the updater has no other use for what looks at letters.
    pub fn read(asked: &[u8]) -> Self {
        fn value<C: Choice>(asked: &[u8], key: &str) -> Option<C> {
            let mut lines = asked.split(|byte| *byte == b'\n');
            let value = lines.find_map(|line| line.strip_prefix(key.as_bytes()))?;
            C::ALL.iter().copied().find(|choice| choice.key().as_bytes() == value)
        }
        let old = Self::default();
        Self { language: value(asked, LANGUAGE).unwrap_or(old.language), turn: value(asked, HELD).unwrap_or(old.turn) }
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
    /// The same, because the card is not there. It goes on by itself when it is.
    NoCard,
}

impl Shows<'_> {
    /// `age` is in milliseconds, and moves the sea.
    pub fn draw(self, frame: &mut Frame, reader: Reader, age: u32) {
        let Reader { language, turn } = reader;
        let canvas = &mut Canvas::new(frame, turn, Moment { age, ..Moment::default() });
        let (heading, words) = match self {
            Self::Going(step, done) => {
                let (heading, body) = (words::doing(step).of(language), words::LEAVE.of(language));
                return Journey { heading, body, percent: done }.draw(canvas);
            }
            Self::Installed => {
                let (heading, body) = (words::INSTALLED.of(language), words::STARTING.of(language));
                return Journey { heading, body, percent: 100 }.draw(canvas);
            }
            Self::WithoutFiles(problem) => (words::INSTALLED, [Some(words::cause(problem)), Some(words::NO_FILES)]),
            Self::Kept(problem) => (words::NOT_INSTALLED, [Some(words::cause(problem)), Some(words::STILL_HERE)]),
            Self::Waits(problem) => (words::NO_FIRMWARE, [Some(words::cause(problem)), what_to_do(problem)]),
            Self::NoCard => (card::GONE, [Some(card::PUT_BACK), None]),
        };
        let keys: &[_] = match self {
            Self::Waits(_) => &[(Icon::BACK, TURN_OFF), (Icon::PRESS, TRY_AGAIN)],
            Self::NoCard => &[(Icon::BACK, TURN_OFF)],
            // It goes on by itself, and sooner with any key.
            _ => &[],
        };
        let area = draw_keys(canvas, keys, language);
        draw_problem(canvas, area, heading.of(language), words.map(|words| words.map(|words| words.of(language))));
    }
}

/// How the person gets a firmware again, when OK alone does not bring it. Whatever it is, the updater goes on when the
/// card is put in or OK is pressed.
const fn what_to_do(problem: &Problem) -> Option<Both> {
    match problem.reason {
        Reason::CardRead | Reason::CardWrite => Some(words::CARD_AGAIN),
        Reason::NotWritten | Reason::NotEqual | Reason::ChipOptions | Reason::Unknown => None,
        Reason::NoRoom(_) => Some(words::MAKE_ROOM),
        _ => Some(words::COPY_AGAIN),
    }
}

/// What the keys do, as the foot of any other screen says it. Gives what is left over it.
fn draw_keys(canvas: &mut Canvas<'_>, keys: &[(Drawing<'_>, Both)], language: Language) -> Area {
    /// From the mark of a key to what it does.
    const MARK: i32 = 11;
    let mut area = canvas.area();
    if keys.is_empty() {
        return area;
    }
    let portrait = canvas.is_portrait();
    let rows = if portrait { keys.len() as i32 } else { 1 };
    let foot = area.take_bottom(1 + rows * ROW);
    canvas.rule(foot.y);
    for (at, (mark, words)) in (0..).zip(keys) {
        let words = words.of(language);
        let wide = MARK + Weight::Regular.width(words);
        let (x, y) = match (portrait, at) {
            (true, _) => ((foot.width - wide) / 2, foot.y + 2 + at * ROW),
            (false, 0) => (2, foot.y + 2),
            (false, _) => (foot.width - wide - 2, foot.y + 2),
        };
        // The dot of OK is smaller than the arrow, and in the middle of its row.
        canvas.draw(mark, x + Icon::BACK.width() - mark.width(), y + (Icon::BACK.height() - mark.height()) / 2);
        canvas.write(words, x + MARK, y, Align::Left, Weight::Regular);
    }
    area
}

fn draw_problem(canvas: &mut Canvas<'_>, area: Area, heading: &str, words: [Option<&str>; 2]) {
    /// Between two things that say something different.
    const AIR: i32 = 2;
    let portrait = canvas.is_portrait();
    let (align, air) = if portrait { (Align::Center, AIR) } else { (Align::Left, 0) };
    let mut area = area.inset(2, 0);
    let mut place = area;
    if portrait {
        canvas.draw_large(Icon::Warning.drawing(), (canvas.width() - 2 * Icon::SIZE) / 2, area.y);
        area.take_top(2 * Icon::SIZE + AIR);
        place = area;
    } else {
        canvas.draw(Icon::Warning.drawing(), area.x, area.y);
        place.take_left(Icon::SIZE + AIR + 1);
    }
    let mut taken = canvas.write_lines(heading, place, align, Weight::Bold);
    for text in words.into_iter().flatten() {
        area.take_top(taken * LINE + air);
        taken = canvas.write_lines(text, area, align, Weight::Regular);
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
    give("no-card", Shows::NoCard);
}
