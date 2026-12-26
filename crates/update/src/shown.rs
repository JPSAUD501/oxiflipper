// SPDX-License-Identifier: GPL-3.0-only

//! What the display says while no firmware runs. It goes on from the picture that the area had as it restarted the
//! device.

use oxiflipper_design::{Align, Canvas, Frame, Icon, Journey, LINE, Moment, ROW, Turn, Weight, wrap};
use oxiflipper_kit::{Both, Language};
use oxiflipper_rescue::{Digits, Text, finish};
use oxiflipper_storage::{Blocks, Storage};

use crate::{Problem, Reason, Step};

/// Who asked for an update, from where, and how that person has the device. The firmware writes it, because nobody else
/// knows, and reads it when the update is over.
pub const ASKED: &str = "update/.asked";

/// How far all of it is when the firmware has read the package, from 0 to 100. The updater does the rest.
pub const COPIED: u8 = 60;

/// How a person has the device. One that comes from another firmware did not say.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Viewer {
    pub language: Language,
    pub turn: Turn,
}

impl Viewer {
    pub const UNKNOWN: Self = Self { language: Language::English, turn: Turn::Landscape };

    /// As [`ASKED`] has it, a line for each.
    pub const fn lines(self) -> [&'static str; 2] {
        [language_line(self.language), turn_line(self.turn)]
    }

    /// The card has to be mounted.
    pub fn read<B: Blocks>(files: &mut Storage<B>) -> Self {
        let (mut viewer, mut text) = (Self::UNKNOWN, [0; 512]);
        let Ok(mut file) = finish(files.open(ASKED)) else { return viewer };
        let count = finish(files.read(&mut file, 0, &mut text)).unwrap_or(0);
        for line in text[..count].split(|byte| *byte == b'\n') {
            for language in [Language::English, Language::Portuguese] {
                if line == language_line(language).as_bytes() {
                    viewer.language = language;
                }
            }
            for turn in Turn::ALL {
                if line == turn_line(turn).as_bytes() {
                    viewer.turn = turn;
                }
            }
        }
        viewer
    }
}

const fn language_line(language: Language) -> &'static str {
    match language {
        Language::English => "Language: en",
        Language::Portuguese => "Language: pt-BR",
    }
}

const fn turn_line(turn: Turn) -> &'static str {
    match turn {
        Turn::Landscape => "Held: landscape",
        Turn::LeftHanded => "Held: left",
        Turn::Portrait => "Held: portrait",
    }
}

/// From the mark of a key to what it does.
const MARK: i32 = 11;

/// What there is to say.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Shown {
    /// So much of 100 is done.
    Going(u8),
    /// The firmware is not whole, and what it is made from is not there.
    NoCard,
    /// The firmware is not whole, and this is why.
    Failed(Problem),
}

const TITLE: Both<&str> = Both { english: "Update", portuguese: "Atualização" };
const INSTALLING: Both<&str> = Both { english: "Installing", portuguese: "Instalando" };
const NOT_OFF: Both<&str> = Both { english: "Do not turn it off", portuguese: "Não desligue" };
const GONE: Both<&str> = Both { english: "SD card taken out", portuguese: "Cartão SD retirado" };
const PUT_BACK: Both<&str> = Both { english: "Put it back to go on", portuguese: "Coloque de volta para continuar" };
const NOT_INSTALLED: Both<&str> = Both { english: "Not installed", portuguese: "Não instalou" };
const COPY_AGAIN: Both<&str> = Both { english: "Copy the package again", portuguese: "Copie o pacote de novo" };
const OTHER_CARD: Both<&str> = Both { english: "Try another SD card", portuguese: "Tente outro cartão SD" };
const ONCE_MORE: Both<&str> = Both { english: "The memory did not take it", portuguese: "A memória não aceitou" };
/// Of [`Problem::code`], to look for help with.
const CODE: Both<&str> = Both { english: "Code", portuguese: "Código" };
const TRY_AGAIN: Both<&str> = Both { english: "Try again", portuguese: "Repetir" };
const TURN_OFF: Both<&str> = Both { english: "Turn off", portuguese: "Desligar" };

impl Shown {
    /// `percent` is how far this step is.
    pub fn going(step: Step, percent: u8) -> Self {
        // The erasing and writing takes the most, and then the files.
        let (from, to) = match step {
            Step::Save => (62, 64),
            Step::Write => (64, 80),
            Step::Compare => (80, 84),
            Step::Clean => (92, 92),
            Step::Files => (84, 100),
            _ => (COPIED, 62),
        };
        Self::Going(from + (u16::from(to - from) * u16::from(percent.min(100)) / 100) as u8)
    }

    /// Nothing tells the time here, so the dolphin goes a step further with each percent.
    fn age(&self) -> u32 {
        const STEP: u32 = 80;
        if let Self::Going(percent) = self { STEP * u32::from(*percent) } else { 0 }
    }

    pub fn draw(&self, viewer: Viewer, frame: &mut Frame) {
        let say = |words: Both<&'static str>| *words.of(viewer.language);
        *frame = Frame::new();
        let mut canvas = Canvas::new(frame, viewer.turn, Moment { age: self.age(), ..Moment::default() });
        canvas.write(say(TITLE), 2, 1, Align::Left, Weight::Bold);
        canvas.rule(11);
        let mut area = canvas.area();
        area.take_top(12);
        let mut code = Text::<16>::EMPTY;
        let (heading, body, again) = match self {
            Self::Going(percent) => {
                let journey = Journey { heading: say(INSTALLING), body: say(NOT_OFF), percent: *percent };
                return journey.draw(&mut canvas.part(area));
            }
            Self::NoCard => (GONE, PUT_BACK, None),
            Self::Failed(problem) => {
                let (step, percent) = problem.code();
                for part in [say(CODE), " ", &Digits::of(step.into()), "-", &Digits::of(percent.into())] {
                    _ = code.push(part);
                }
                let help = match problem.reason {
                    Reason::CardRead | Reason::CardWrite | Reason::NoRoom(_) => OTHER_CARD,
                    Reason::NotWritten | Reason::NotEqual => ONCE_MORE,
                    _ => COPY_AGAIN,
                };
                (NOT_INSTALLED, help, Some(say(TRY_AGAIN)))
            }
        };
        let portrait = canvas.is_portrait();
        // As the foot of any other screen, which would bring all that such a foot can do.
        let mut foot = area.take_bottom(if portrait && again.is_some() { 1 + 2 * ROW } else { 1 + ROW });
        canvas.part(foot).rule(0);
        foot.take_top(3);
        let off = say(TURN_OFF);
        let wide = MARK + Weight::Regular.width(off);
        let x = if portrait { (foot.width - wide) / 2 } else { 2 };
        canvas.draw(&Icon::BACK, x, foot.y);
        canvas.write(off, x + MARK, foot.y, Align::Left, Weight::Regular);
        if let Some(again) = again {
            let wide = MARK + Weight::Regular.width(again);
            let x = if portrait { (foot.width - wide) / 2 } else { foot.width - wide - 2 };
            let y = if portrait { foot.y + ROW } else { foot.y };
            canvas.draw(&Icon::PRESS, x + 2, y + 1);
            canvas.write(again, x + MARK, y, Align::Left, Weight::Regular);
        }

        const PICTURE: i32 = 2 * Icon::SIZE;
        let mut words = area.inset(2, 0);
        if portrait {
            let picture = words.take_top(PICTURE + 14);
            canvas.draw_large(Icon::Warning.drawing(), (area.width - PICTURE) / 2, picture.y + 8);
        } else {
            let picture = words.take_left(PICTURE + 14);
            canvas.draw_large(Icon::Warning.drawing(), picture.x + 6, picture.y + (picture.height - PICTURE) / 2);
            let lines = wrap(say(heading), words.width, Weight::Bold).count()
                + wrap(say(body), words.width, Weight::Regular).count()
                + usize::from(!code.is_empty());
            words.take_top((words.height - lines as i32 * LINE).max(0) / 2);
        }
        let align = if portrait { Align::Center } else { Align::Left };
        for (text, weight) in [(say(heading), Weight::Bold), (say(body), Weight::Regular), (&code, Weight::Regular)] {
            let taken = canvas.write_lines(text, words, align, weight);
            words.take_top(taken * LINE);
        }
    }
}
