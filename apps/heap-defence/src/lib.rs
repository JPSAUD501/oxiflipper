// SPDX-License-Identifier: GPL-3.0-only

//! Heap Defence. Boxes fall, and the person pushes them into full rows without being hit. Left and Right walk and push,
//! and Up leaps, which breaks a box over the head.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

mod draw;
mod game;
mod icon;
mod words;

use oxiflipper_arcade::{Best, Record, number};
use oxiflipper_design::{
    Action, Canvas, Content, Key, Line, List, Message, Picture, Row, Signal, Touch, Turn, View, step, within,
};
use oxiflipper_files::Kind;
use oxiflipper_kit::{
    About, App, AtEnd, Both, Card, Change, Deed, GameOver, Group, Language, License, NotSaved, Origin, Scene, Step,
    Trouble, With,
};

use draw::{PORTER, draw};
use game::{Game, Happened, PACE, Shape, TALL, WIDE, Way};
use words::{WORDS, Words};

/// Milliseconds for a last look at the box that fell on them, before the end comes.
const LAST_LOOK: u32 = 1_200;

pub struct HeapDefence {
    game: Game,
    state: State,
    /// When the game last made a step.
    stepped: u32,
    best: Record,
    /// Why the best is not on the card.
    trouble: Option<Trouble>,
}

enum State {
    Ready,
    Playing,
    /// It is over, and the field is still there.
    Ending,
    Paused {
        selected: usize,
    },
    Over(GameOver),
}

#[derive(Clone, Copy)]
enum Entry {
    GoOn,
    NewGame,
    Rows,
    Best,
    NotSaved(Trouble),
}

/// The one that fills the display.
const fn shape(turn: Turn) -> Shape {
    if matches!(turn, Turn::Portrait) { TALL } else { WIDE }
}

impl HeapDefence {
    /// The rows of the list, when it is not playing.
    fn entries(&self) -> impl Iterator<Item = Entry> + use<> {
        // The end has said all that there is, beside another game.
        let paused: &[Entry] = match self.state {
            State::Over(_) => &[],
            _ => &[Entry::GoOn, Entry::NewGame, Entry::Rows, Entry::Best],
        };
        paused.iter().copied().chain(self.trouble.map(Entry::NotSaved))
    }

    fn new_game(&mut self, with: &mut With<'_>) -> Change {
        self.keep(with);
        self.best.count(self.game.rows.into());
        self.game = Game::new(shape(with.turn));
        self.begin(with)
    }

    fn begin(&mut self, with: &mut With<'_>) -> Change {
        with.device.did(Deed::Played);
        self.go_on(with)
    }

    fn go_on(&mut self, with: &With<'_>) -> Change {
        self.game.fit(shape(with.turn));
        self.game.let_go();
        (self.state, self.stepped) = (State::Playing, with.now);
        Change::Opened
    }

    fn keep(&mut self, with: &mut With<'_>) {
        self.trouble = self.best.keep(with.files, self.game.rows.into()).err();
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
            // It takes the place of the one that is there.
            Some(Entry::NewGame) => show(Row::of(Action::press(words.new_game).commits())),
            Some(Entry::Rows) => show(Row::fact(words.rows, number(self.game.rows.into()).as_str())),
            Some(Entry::Best) => show(Row::fact(words.best, number(self.best.with(self.game.rows.into())).as_str())),
            Some(Entry::NotSaved(trouble)) => show(NotSaved::Card(trouble).row(language)),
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
    const ICON: Option<oxiflipper_design::Drawing<'static>> = Some(icon::ICON);

    const SCENES: &'static [Scene] = &[
        Scene { name: "as it opens", card: Card::In(&[]), steps: &[] },
        Scene { name: "in the middle of a game", card: BEST, steps: GAME },
        Scene { name: "paused", card: BEST, steps: &[OK, LEFT, Step::Press(Key::Back)] },
        Scene { name: "over", card: BEST, steps: &[OK, Step::Wait(ALONE)] },
        Scene { name: "over, with a best that is not on the card", card: Card::Out, steps: ROW },
    ];

    fn open(_file: Option<&str>, with: &mut With<'_>) -> Self {
        Self {
            game: Game::new(shape(with.turn)),
            state: State::Ready,
            stepped: with.now,
            best: Record::open(FILE, with.files),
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
            State::Playing | State::Ending => {
                let picture =
                    |canvas: &mut Canvas<'_>| draw(&self.game, self.best.with(self.game.rows.into()), words, canvas);
                show(&View::new(self.title(words).as_str(), Content::Drawing(&picture)));
            }
            State::Paused { selected } => self.show_list(words.paused, selected, language, show),
            State::Over(ending) => {
                let rows = self.entries().count();
                match ending.more(rows) {
                    Some(selected) => self.show_list(GameOver::more_title(language), selected, language, show),
                    None => ending.show(words.rows, rows, self.trouble.map(NotSaved::Card), language, show),
                }
            }
        }
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        let count = self.entries().count();
        let at = match &mut self.state {
            State::Ready if is_ok => return self.begin(with),
            State::Ready | State::Ending => return Change::Stay,
            State::Playing => return self.play(touch, with),
            State::Paused { selected } if !is_ok => {
                *selected = step(*selected, count, touch);
                return Change::Moved;
            }
            State::Paused { selected } => within(*selected, count),
            State::Over(ending) => match ending.touch(touch, is_ok, count) {
                AtEnd::NewGame => return self.new_game(with),
                AtEnd::Row(at) => at,
                AtEnd::Aside(_) => return Change::Stay,
                AtEnd::Screen(change) => return change,
            },
        };
        match self.entries().nth(at) {
            Some(Entry::GoOn) => self.go_on(with),
            Some(Entry::NewGame) => self.new_game(with),
            Some(Entry::NotSaved(_)) => {
                self.keep(with);
                NotSaved::tried_again(self.trouble.is_none())
            }
            _ => Change::Stay,
        }
    }

    fn is_playing(&self) -> bool {
        matches!(self.state, State::Playing | State::Ending)
    }

    /// The first one stops the game, and the next one closes the app.
    fn back(&mut self, with: &mut With<'_>) -> Option<Change> {
        if let State::Over(ending) = &mut self.state {
            return ending.back();
        }
        self.is_playing().then(|| {
            self.pause(with);
            Change::Opened
        })
    }

    fn wakes(&self) -> Option<u32> {
        let wait = match self.state {
            State::Playing => PACE,
            State::Ending => LAST_LOOK,
            _ => return None,
        };
        Some(self.stepped.wrapping_add(wait))
    }

    fn wake(&mut self, with: &mut With<'_>) -> Change {
        if let State::Ending = self.state {
            self.pause(with);
            return Change::Opened;
        }
        // One step, however late it is, so that no box falls on somebody while the device was busy. Less than a
        // step is made up for, or the game would be slower than it says.
        let due = self.stepped.wrapping_add(PACE);
        self.stepped = if with.now.wrapping_sub(due) < PACE { due } else { with.now };
        match self.game.step(with.random) {
            Happened::Nothing => Change::Progress,
            Happened::FullRow => Change::Felt,
            Happened::Hit => {
                self.keep(with);
                (self.state, self.stepped) = (State::Ending, with.now);
                Change::Says(Signal::Failed)
            }
        }
    }

    fn pause(&mut self, with: &mut With<'_>) {
        match self.state {
            State::Playing => {
                self.state = State::Paused { selected: 0 };
                self.keep(with);
            }
            State::Ending => self.state = State::Over(self.best.ending(self.game.rows.into())),
            _ => {}
        }
    }

    fn leave(&mut self, with: &mut With<'_>) {
        self.keep(with);
    }
}

const FILE: Best = Best::Ours(&[Kind { name: "Oxiflipper Heap Defence Best", versions: 1..=1, kind: () }]);
const BEST: Card = Card::In(&[("best.txt", "Filetype: Oxiflipper Heap Defence Best\nVersion: 1\nBest: 12\n")]);

const OK: Step = Step::Press(Key::Ok);
/// Long enough for a box to fall on who only stands there.
const ALONE: u32 = 120_000;

const LEFT: Step = Step::Press(Key::Left);
const RIGHT: Step = Step::Press(Key::Right);
const UP: Step = Step::Press(Key::Up);
/// The time of a box.
const BOX: Step = Step::Wait(2_000);

/// Goes well both ways to hold the device, and with a full row upright.
const GAME: &[Step] = &[OK, Step::Wait(16_000), UP, LEFT, Step::Wait(6_000), Step::Hold(Key::Left), Step::Wait(8_000)];
/// Until the first row is full, and then until a box falls on who stands there.
const ROW: &[Step] = &[
    OK,
    Step::Wait(12_000),
    UP,
    RIGHT,
    BOX,
    Step::Hold(Key::Right),
    BOX,
    Step::Hold(Key::Left),
    UP,
    Step::Hold(Key::Left),
    Step::Wait(4_000),
    LEFT,
    LEFT,
    UP,
    Step::Wait(6_000),
    UP,
    RIGHT,
    Step::Wait(4_000),
    Step::Hold(Key::Right),
    LEFT,
    Step::Wait(14_000),
    Step::Wait(ALONE),
];
