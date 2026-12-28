// SPDX-License-Identifier: GPL-3.0-only

//! Geometry Flip. The level goes by, and OK jumps. As a ship, OK flies up. Its levels are those of Momentum's app.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

mod draw;
mod icon;
mod level;
mod run;
mod words;

#[cfg(test)]
mod tests;

use oxiflipper_design::{
    Action, Canvas, Content, Icon, Key, Line, List, Message, Name, Page, Picture, Row, Scroll, Signal, Touch, View,
    step,
};
use oxiflipper_kit::{About, Answer, App, Ask, Both, Card, Change, Group, Language, License, Origin, Scene, Step};
use oxiflipper_kit::{Trouble, With, name_of};

use level::{Level, MOST};
use run::{Run, Shape, Went};
use words::{WORDS, Words};

const ENDS: &str = ".gflvl";
const EXAMPLE: &str = include_str!("example.gflvl");
/// Milliseconds for each step.
const PACE: u32 = 33;
/// For how long the end is seen before the list comes.
const LOOK: u32 = 600;

pub struct GeometryFlip {
    level: Level,
    /// None is the example.
    name: Option<Line>,
    run: Run,
    state: State,
    /// When the run last went on.
    stepped: u32,
    is_held: bool,
    tries: u16,
    /// How far any of them got, in percent.
    best: u8,
    home: usize,
    /// It was opened with a file, so there is no first screen to go back to.
    has_no_home: bool,
}

enum State {
    Home,
    Help(Scroll),
    Problem(Problem),
    /// It waits for OK, before the first step or after a pause.
    Ready,
    Playing,
    /// The last picture of a run.
    Ended {
        since: u32,
        is_through: bool,
    },
    Paused {
        selected: usize,
    },
    Over {
        selected: usize,
        is_through: bool,
    },
}

#[derive(Clone, Copy)]
enum Problem {
    Card(Trouble),
    Empty,
}

/// The rows of the first screen, in order.
#[derive(Clone, Copy)]
enum Home {
    Choose,
    Example,
    Help,
}

const HOME: [Home; 3] = [Home::Choose, Home::Example, Home::Help];

#[derive(Clone, Copy)]
enum Entry {
    GoOn,
    Again,
    Other,
    Level,
    Reached,
    Best,
    Tries,
    Cut,
}

impl GeometryFlip {
    /// The rows of the list, after a run or in the middle of it.
    fn entries(&self) -> impl Iterator<Item = Entry> + use<> {
        let is_paused = matches!(self.state, State::Paused { .. });
        let (other, cut) = (!self.has_no_home, self.level.is_cut);
        [
            is_paused.then_some(Entry::GoOn),
            Some(Entry::Again),
            other.then_some(Entry::Other),
            Some(Entry::Level),
            Some(Entry::Reached),
            Some(Entry::Best),
            Some(Entry::Tries),
            cut.then_some(Entry::Cut),
        ]
        .into_iter()
        .flatten()
    }

    fn load(&mut self, file: &str, with: &mut With<'_>) -> Change {
        self.name = Some(Line::from_format(format_args!("{}", name_of(file, ENDS))));
        if let Err(trouble) = self.level.load(with.files, file) {
            self.state = State::Problem(Problem::Card(trouble));
            return Change::Opened;
        }
        self.first()
    }

    /// The level is another one.
    fn first(&mut self) -> Change {
        (self.run, self.tries, self.best) = (Run::new(), 0, 0);
        let is_empty = self.level.things().is_empty();
        self.state = if is_empty { State::Problem(Problem::Empty) } else { State::Ready };
        Change::Opened
    }

    fn play(&mut self, now: u32) {
        (self.state, self.stepped) = (State::Playing, now);
        if self.is_new() {
            self.tries = self.tries.saturating_add(1);
        }
    }

    const fn is_new(&self) -> bool {
        self.run.scrolled() == 0
    }

    /// Back to the first screen, when there is one.
    fn go_home(&mut self) -> Option<Change> {
        (!self.has_no_home).then(|| {
            self.state = State::Home;
            Change::Returned
        })
    }

    fn touch_home(&mut self, touch: Touch, is_ok: bool, words: &'static Words) -> Change {
        match HOME.get(self.home) {
            Some(Home::Choose) if is_ok => {
                Change::Ask(Ask::File { title: words.choose, ends: ENDS, empty: words.none_yet })
            }
            Some(Home::Example) if is_ok => {
                self.level.load_text(EXAMPLE);
                self.name = None;
                self.first()
            }
            Some(Home::Help) if is_ok => {
                self.state = State::Help(Scroll::default());
                Change::Opened
            }
            _ => {
                self.home = step(self.home, HOME.len(), touch);
                Change::Moved
            }
        }
    }

    /// OK while it waits, or while it goes on.
    fn touch_run(&mut self, touch: Touch, now: u32) -> Change {
        match touch {
            Touch::Press(Key::Ok) => {
                self.is_held = true;
                if matches!(self.state, State::Ready) {
                    let is_new = self.is_new();
                    self.play(now);
                    self.run.let_go();
                    if is_new {
                        // It only starts, and the next press jumps.
                        self.run.spend();
                    }
                }
                self.run.press(now.wrapping_sub(self.stepped));
                Change::Progress
            }
            Touch::Release(Key::Ok) => {
                self.is_held = false;
                self.run.let_go();
                Change::Stay
            }
            _ => Change::Stay,
        }
    }

    fn go(&mut self, now: u32) -> Change {
        // After something that took long the level does not jump ahead.
        let next = self.stepped.wrapping_add(PACE);
        self.stepped = if now.wrapping_sub(next) > 4 * PACE { now } else { next };
        if self.is_held {
            // A press in the air is for the ground, if it is still on when the cube gets there.
            self.run.press(0);
        }
        let shape = self.run.shape;
        let went = self.run.step(&self.level, PACE);
        if shape == Shape::Cube && self.run.shape == Shape::Ship && self.is_held {
            self.run.spend();
        }
        self.best = self.best.max(self.run.percent(&self.level));
        match went {
            Went::On => Change::Progress,
            Went::Over => {
                self.state = State::Ended { since: now, is_through: false };
                Change::Felt
            }
            Went::Through => {
                self.state = State::Ended { since: now, is_through: true };
                Change::Says(Signal::Done)
            }
        }
    }

    fn show_home(&self, words: &Words, show: &mut dyn FnMut(&View<'_>)) {
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            show(match HOME[at] {
                Home::Choose => Row::new(words.choose, Action::press(words.open)).icon(Icon::Folder),
                Home::Example => Row::new(words.example, Action::press(words.play)).icon(Icon::Star),
                Home::Help => Row::new(words.help, Action::press(words.read)).icon(Icon::Info),
            });
        };
        let list = List { count: HOME.len(), selected: self.home, row: &row, empty: None };
        show(&View::new(words.title, Content::List(list)));
    }

    fn show_list(&self, title: &str, selected: usize, words: &Words, show: &mut dyn FnMut(&View<'_>)) {
        let percent = |percent: u8| Line::from_format(format_args!("{percent}%"));
        let count = |count: usize| Line::from_format(format_args!("{count}"));
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| match self.entries().nth(at) {
            Some(Entry::GoOn) => show(Row::of(Action::press(words.go_on))),
            Some(Entry::Again) => show(Row::of(Action::press(words.again))),
            Some(Entry::Other) => show(Row::of(Action::press(words.other))),
            Some(Entry::Level) => match &self.name {
                Some(name) => show(Row::fact(words.level, Name(name.as_str()))),
                None => show(Row::fact(words.level, words.example)),
            },
            Some(Entry::Reached) => {
                show(Row::fact(words.reached, percent(self.run.percent(&self.level)).as_str()));
            }
            Some(Entry::Best) => show(Row::fact(words.best, percent(self.best).as_str())),
            Some(Entry::Tries) => show(Row::fact(words.tries, count(self.tries.into()).as_str())),
            Some(Entry::Cut) => show(Row::fact(words.cut, count(MOST).as_str())),
            None => {}
        };
        let list = List { count: self.entries().count(), selected, row: &row, empty: None };
        show(&View::new(title, Content::List(list)));
    }

    fn show_run(&self, hint: Option<&str>, words: &Words, show: &mut dyn FnMut(&View<'_>)) {
        let has_crashed = matches!(self.state, State::Ended { is_through: false, .. });
        let scene = draw::Scene { level: &self.level, run: &self.run, has_crashed, hint };
        let picture = |canvas: &mut Canvas<'_>| scene.draw(canvas);
        // For whoever does not see the picture.
        let title = Line::from_format(format_args!("{}, {}%", words.title, self.run.percent(&self.level)));
        show(&View::new(title.as_str(), Content::Drawing(&picture)));
    }
}

impl App for GeometryFlip {
    const ABOUT: About = About {
        id: "geometry_flip",
        name: Both { english: "Geometry Flip", portuguese: "Geometry Flip" },
        purpose: Both {
            english: "Jump through levels, which can be your own",
            portuguese: "Pule pelas fases, que podem ser suas",
        },
        group: Group::Games,
        folder: "geometry_flip",
        old_folder: None,
        origin: Origin::Follows {
            source: "https://github.com/goosedev72-projects/flipperzero-geometryflip",
            authors: "goosedev72",
            license: License::Mit,
            notice: include_str!("../NOTICE"),
        },
    };
    const ICON: Option<oxiflipper_design::Drawing<'static>> = Some(icon::ICON);

    const OPENS: &'static [&'static str] = &[ENDS];

    const SCENES: &'static [Scene] = &[
        Scene { name: "as it opens", card: LEVELS, steps: &[] },
        Scene { name: "the levels on the card", card: LEVELS, steps: &[OK] },
        Scene { name: "none on the card", card: Card::In(&[]), steps: &[OK] },
        Scene { name: "where they go", card: Card::In(&[]), steps: &[OK, DOWN] },
        Scene { name: "no card", card: Card::Out, steps: &[OK] },
        Scene { name: "a file with nothing to play", card: NOTES, steps: &[OK, OK] },
        Scene { name: "before the start", card: LEVELS, steps: &[OK, OK] },
        Scene { name: "a jump over a spike", card: LEVELS, steps: JUMP },
        Scene { name: "a ship among spikes", card: LEVELS, steps: SHIP },
        Scene { name: "a crash", card: LEVELS, steps: &[OK, OK, OK, Step::Wait(600)] },
        Scene { name: "after a crash", card: LEVELS, steps: &[OK, OK, OK, Step::Wait(2_500)] },
        Scene { name: "paused", card: LEVELS, steps: &[OK, OK, OK, Step::Press(Key::Back)] },
        Scene { name: "a level that is complete", card: LEVELS, steps: &[OK, DOWN, OK, OK, Step::Wait(4_500)] },
        Scene { name: "how to make one", card: LEVELS, steps: &[Step::Press(Key::Up), OK] },
    ];

    const CLOSED: Option<Self> = Some(Self {
        level: Level::empty(),
        name: None,
        run: Run::new(),
        state: State::Home,
        stepped: 0,
        is_held: false,
        tries: 0,
        best: 0,
        home: 0,
        has_no_home: false,
    });

    fn begin(&mut self, file: Option<&str>, with: &mut With<'_>) {
        (self.stepped, self.has_no_home) = (with.now, file.is_some());
        if let Some(file) = file {
            self.load(file, with);
        }
    }

    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        match &self.state {
            State::Home => self.show_home(words, show),
            State::Help(scroll) => {
                show(&View::new(words.help, Content::Page(Page::new(words.all_help, scroll))));
            }
            State::Problem(Problem::Card(trouble)) => {
                show(&View::new(words.title, Content::Message(trouble.message(language))));
            }
            State::Problem(Problem::Empty) => {
                let picture = Picture::Icon(Icon::Warning);
                let message = Message { picture, heading: words.empty, body: words.empty_body, progress: None };
                show(&View::new(words.title, Content::Message(message)));
            }
            State::Ready => {
                let hint = if self.is_new() { words.starts } else { words.goes_on };
                self.show_run(Some(hint), words, show);
            }
            State::Playing | State::Ended { .. } => self.show_run(None, words, show),
            State::Paused { selected } => self.show_list(words.paused, *selected, words, show),
            State::Over { selected, is_through } => {
                self.show_list(if *is_through { words.complete } else { words.crashed }, *selected, words, show);
            }
        }
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        let count = self.entries().count();
        let at = match &mut self.state {
            State::Home => return self.touch_home(touch, is_ok, WORDS.of(with.language)),
            State::Help(scroll) => {
                scroll.touch(touch);
                return Change::Stay;
            }
            State::Ready | State::Playing => return self.touch_run(touch, with.now),
            State::Problem(_) | State::Ended { .. } => return Change::Stay,
            State::Paused { selected } | State::Over { selected, .. } if !is_ok => {
                *selected = step(*selected, count, touch);
                return Change::Moved;
            }
            State::Paused { selected } | State::Over { selected, .. } => *selected,
        };
        match self.entries().nth(at) {
            Some(Entry::GoOn) => {
                (self.state, self.is_held) = (State::Ready, false);
                Change::Opened
            }
            Some(Entry::Again) => {
                (self.run, self.is_held) = (Run::new(), false);
                self.play(with.now);
                Change::Opened
            }
            Some(Entry::Other) => self.go_home().unwrap_or(Change::Stay),
            _ => Change::Stay,
        }
    }

    fn answered(&mut self, answer: Answer<'_>, with: &mut With<'_>) -> Change {
        match answer {
            Answer::File(file) => self.load(file.as_str(), with),
            _ => Change::Returned,
        }
    }

    fn is_playing(&self) -> bool {
        matches!(self.state, State::Ready | State::Playing | State::Ended { .. })
    }

    /// From a run to its list, from there to the levels, and then out.
    fn back(&mut self, with: &mut With<'_>) -> Option<Change> {
        match self.state {
            State::Home => None,
            State::Ready if self.is_new() => self.go_home(),
            State::Ready | State::Playing | State::Ended { .. } => {
                self.pause(with);
                Some(Change::Opened)
            }
            State::Help(_) | State::Problem(_) | State::Paused { .. } | State::Over { .. } => self.go_home(),
        }
    }

    fn wakes(&self) -> Option<u32> {
        match self.state {
            State::Playing => Some(self.stepped.wrapping_add(PACE)),
            State::Ended { since, .. } => Some(since.wrapping_add(LOOK)),
            _ => None,
        }
    }

    fn wake(&mut self, with: &mut With<'_>) -> Change {
        if matches!(self.state, State::Playing) {
            return self.go(with.now);
        }
        self.pause(with);
        Change::Opened
    }

    fn pause(&mut self, _with: &mut With<'_>) {
        match self.state {
            State::Ready | State::Playing => self.state = State::Paused { selected: 0 },
            State::Ended { is_through, .. } => self.state = State::Over { selected: 0, is_through },
            _ => {}
        }
    }
}

const OK: Step = Step::Press(Key::Ok);
const DOWN: Step = Step::Press(Key::Down);
const LEVELS: Card = Card::In(&[
    ("First steps.gflvl", "2,5,0\nb,9,0,6\n6,15,0\n3,18,3\n4,20,1\n5,22,4\n8,24,2\n2,26,5\n9,30,0\n7,34,0\n"),
    ("Only a walk.gflvl", "1,2,3\n"),
]);
const NOTES: Card = Card::In(&[("Notes.gflvl", "# To do: a level with two ships\n")]);
const JUMP: &[Step] = &[OK, OK, OK, Step::Wait(100), Step::Hold(Key::Ok)];
const SHIP: &[Step] = &[OK, OK, OK, Step::Wait(100), OK, Step::Wait(460), OK, Step::Wait(1_880), OK];
