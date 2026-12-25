// SPDX-License-Identifier: GPL-3.0-only

//! Heap Defence. Boxes fall, and the person pushes them into full rows without being hit. Left and Right walk and push,
//! and Up leaps, which breaks a box over the head.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

mod best;
mod draw;
mod game;
mod words;

use oxiflipper_design::{Action, Canvas, Content, Key, Line, List, Message, Picture, Row, Touch, View, step};
use oxiflipper_kit::{
    About, App, Both, Card, Change, Fault, Group, Language, License, Origin, Scene, Step, Trouble, With,
};

use draw::{PORTER, count, draw};
use game::{Game, Happened, PACE, Way};
use words::{WORDS, Words};

pub struct HeapDefence {
    game: Game,
    state: State,
    /// When the game last made a step.
    stepped: u32,
    /// The most rows that a game had, as far as this app knows.
    best: u16,
    /// Why the best is not on the card.
    trouble: Option<Trouble>,
}

enum State {
    Ready,
    Playing,
    Paused { selected: usize },
    Over { selected: usize, is_best: bool },
}

#[derive(Clone, Copy)]
enum Entry {
    GoOn,
    NewGame,
    Rows,
    Best,
    NotSaved(Trouble),
}

impl HeapDefence {
    /// The rows of the list, when it is not playing.
    fn entries(&self) -> impl Iterator<Item = Entry> + use<> {
        let go_on = matches!(self.state, State::Paused { .. }).then_some(Entry::GoOn);
        let not_saved = self.trouble.map(Entry::NotSaved);
        go_on.into_iter().chain([Entry::NewGame, Entry::Rows, Entry::Best]).chain(not_saved)
    }

    fn go_on(&mut self, with: &With<'_>) -> Change {
        self.game.let_go();
        (self.state, self.stepped) = (State::Playing, with.now);
        Change::Opened
    }

    fn keep(&mut self, with: &mut With<'_>) {
        // What the card did not take before is tried again.
        if self.game.rows > self.best || self.trouble.is_some() {
            self.best = self.best.max(self.game.rows);
            match best::keep(with.files, self.best) {
                Ok(best) => (self.best, self.trouble) = (best, None),
                Err(trouble) => self.trouble = Some(trouble),
            }
        }
    }

    fn play(&mut self, touch: Touch, with: &mut With<'_>) -> Change {
        match touch {
            // As in Momentum, beside Back.
            Touch::Press(Key::Ok) => {
                self.pause(with);
                return Change::Opened;
            }
            Touch::Press(Key::Left) => self.game.press_side(Way::Left),
            Touch::Press(Key::Right) => self.game.press_side(Way::Right),
            Touch::Press(Key::Up) => self.game.press_up(),
            Touch::Release(Key::Left) => self.game.release_side(Way::Left),
            Touch::Release(Key::Right) => self.game.release_side(Way::Right),
            Touch::Release(Key::Up) => self.game.release_up(),
            _ => return Change::Stay,
        }
        Change::Progress
    }

    fn show_list(&self, title: &str, selected: usize, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| match self.entries().nth(at) {
            Some(Entry::GoOn) => show(Row::of(Action::press(words.go_on))),
            // Who still plays when the game ends does not begin another one.
            Some(Entry::NewGame) => show(Row::of(Action::press(words.new_game).commits())),
            Some(Entry::Rows) => show(Row::fact(words.rows, count(self.game.rows).as_str())),
            Some(Entry::Best) => show(Row::fact(words.best, count(self.best.max(self.game.rows)).as_str())),
            Some(Entry::NotSaved(trouble)) => {
                show(Row::fact(words.not_saved, Fault::Card(trouble).message(language).heading));
            }
            None => {}
        };
        let list = List { count: self.entries().count(), selected, row: &row, empty: None };
        show(&View::new(title, Content::List(list)));
    }

    /// What is on the screen, for whoever does not see the picture.
    fn title(&self, words: &Words) -> Line {
        Line::from_format(format_args!("Heap Defence, {}: {}", words.rows, self.game.rows))
    }
}

impl App for HeapDefence {
    const ABOUT: About = About {
        id: "heap_defence",
        name: Both { english: "Heap Defence", portuguese: "Heap Defence" },
        purpose: Both { english: "Push falling boxes into rows", portuguese: "Empurre caixas e encha as linhas" },
        group: Group::Games,
        folder: "heap_defence",
        old_folder: None,
        origin: Origin::Follows {
            source: "https://github.com/Next-Flip/Momentum-Apps/tree/dev/heap_defence",
            authors: "xMasterX, wquinoa, Vedmein",
            license: License::Gpl3,
            notice: include_str!("../NOTICE"),
        },
    };

    const SCENES: &'static [Scene] = &[
        Scene { name: "as it opens", card: Card::In(&[]), steps: &[] },
        Scene { name: "in the middle of a game", card: BEST, steps: GAME },
        Scene { name: "paused", card: BEST, steps: &[OK, LEFT, Step::Press(Key::Back)] },
        Scene { name: "over", card: BEST, steps: &[OK, Step::Wait(ALONE)] },
        Scene { name: "over, with a best that is not on the card", card: Card::Out, steps: ROW },
    ];

    fn open(_file: Option<&str>, with: &mut With<'_>) -> Self {
        Self {
            game: Game::new(),
            state: State::Ready,
            stepped: with.now,
            // With no card there is still a game. It is only said when there is something to keep.
            best: best::read(with.files).unwrap_or(0),
            trouble: None,
        }
    }

    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        match self.state {
            State::Ready => {
                let picture = Picture::Large(&PORTER);
                let message = Message { picture, heading: "", body: words.how, progress: None };
                let view = View::new("Heap Defence", Content::Message(message));
                show(&View { action: Some(Action::press(words.play)), ..view });
            }
            State::Playing => {
                let picture = |canvas: &mut Canvas<'_>| draw(&self.game, self.best, words, canvas);
                show(&View::new(self.title(words).as_str(), Content::Drawing(&picture)));
            }
            State::Paused { selected } => self.show_list(words.paused, selected, language, show),
            State::Over { selected, is_best } => {
                self.show_list(if is_best { words.new_best } else { words.over }, selected, language, show);
            }
        }
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        let count = self.entries().count();
        let at = match &mut self.state {
            State::Ready if is_ok => return self.go_on(with),
            State::Ready => return Change::Stay,
            State::Playing => return self.play(touch, with),
            State::Paused { selected } | State::Over { selected, .. } if !is_ok => {
                *selected = step(*selected, count, touch);
                return Change::Moved;
            }
            State::Paused { selected } | State::Over { selected, .. } => *selected,
        };
        match self.entries().nth(at) {
            Some(Entry::GoOn) => self.go_on(with),
            Some(Entry::NewGame) => {
                self.keep(with);
                self.game = Game::new();
                self.go_on(with)
            }
            _ => Change::Stay,
        }
    }

    fn is_playing(&self) -> bool {
        matches!(self.state, State::Playing)
    }

    /// The first one stops the game, and the next one closes the app.
    fn back(&mut self, with: &mut With<'_>) -> Option<Change> {
        self.is_playing().then(|| {
            self.pause(with);
            Change::Opened
        })
    }

    fn wakes(&self) -> Option<u32> {
        self.is_playing().then(|| self.stepped.wrapping_add(PACE))
    }

    fn wake(&mut self, with: &mut With<'_>) -> Change {
        // One step, however late it is, so that no box falls on somebody while the device was busy.
        self.stepped = with.now;
        match self.game.step(with.random) {
            Happened::Nothing => Change::Progress,
            Happened::FullRow => Change::Felt,
            Happened::Hit => {
                let before = self.best;
                self.keep(with);
                self.state = State::Over { selected: 0, is_best: self.best > before && self.best == self.game.rows };
                Change::Opened
            }
        }
    }

    fn pause(&mut self, _with: &mut With<'_>) {
        if self.is_playing() {
            self.state = State::Paused { selected: 0 };
        }
    }

    fn leave(&mut self, with: &mut With<'_>) {
        self.keep(with);
    }
}

const BEST: Card = Card::In(&[("best.txt", "Filetype: Oxiflipper Heap Defence Best\nVersion: 1\nRows: 12\n")]);

const OK: Step = Step::Press(Key::Ok);
/// Long enough for a box to fall on who only stands there.
const ALONE: u32 = 120_000;

const LEFT: Step = Step::Press(Key::Left);
const RIGHT: Step = Step::Press(Key::Right);
const UP: Step = Step::Press(Key::Up);
/// The time of a box.
const BOX: Step = Step::Wait(2_000);

const GAME: &[Step] = &[
    OK,
    BOX,
    LEFT,
    RIGHT,
    BOX,
    BOX,
    BOX,
    BOX,
    LEFT,
    BOX,
    LEFT,
    BOX,
    BOX,
    LEFT,
    UP,
    BOX,
    LEFT,
    BOX,
    Step::Hold(Key::Left),
];
/// Until the first row is full, and then until a box falls on who stands there.
const ROW: &[Step] =
    &[OK, Step::Wait(28_000), RIGHT, BOX, RIGHT, UP, LEFT, Step::Wait(22_000), LEFT, Step::Wait(ALONE), UP];
