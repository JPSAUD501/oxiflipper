// SPDX-License-Identifier: GPL-3.0-only

//! Tetris. Left and Right move the piece, OK turns it, Down makes it faster and Up lets it drop.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

mod best;
mod draw;
mod game;
mod icon;
mod words;

use oxiflipper_design::{Action, Canvas, Content, Key, Line, List, Row, Touch, View, step, within};
use oxiflipper_kit::{
    About, App, AtEnd, Both, Card, Change, Deed, GameOver, Group, Language, License, NotSaved, Origin, Scene, Step,
    Trouble, With,
};

use draw::{count, draw};
use game::{Fell, Game};
use words::{WORDS, Words};

/// Milliseconds for each row while Down is held.
const FAST: u32 = 50;

pub struct Tetris {
    game: Game,
    state: State,
    /// When the piece last went down a row.
    fell: u32,
    /// Down is held.
    is_fast: bool,
    /// The person did something in this game.
    is_begun: bool,
    /// The most lines that a game had, as far as this app knows.
    best: u16,
    /// Why the best is not on the card.
    trouble: Option<Trouble>,
}

enum State {
    Playing,
    Paused { selected: usize },
    Over(GameOver),
}

#[derive(Clone, Copy)]
enum Entry {
    GoOn,
    NewGame,
    Lines,
    Best,
    NotSaved(Trouble),
}

impl Tetris {
    /// The rows of the list in a pause, and of what else there is at the end.
    fn entries(&self) -> impl Iterator<Item = Entry> + use<> {
        let paused: &[Entry] = match self.state {
            State::Over(_) => &[],
            _ => &[Entry::GoOn, Entry::NewGame, Entry::Lines, Entry::Best],
        };
        paused.iter().copied().chain(self.trouble.map(Entry::NotSaved))
    }

    fn new_game(&mut self, with: &mut With<'_>) -> Change {
        self.keep(with);
        (self.game, self.is_begun) = (Game::new(with.random), false);
        self.go_on(with)
    }

    fn go_on(&mut self, with: &With<'_>) -> Change {
        (self.state, self.fell, self.is_fast) = (State::Playing, with.now, false);
        Change::Opened
    }

    fn keep(&mut self, with: &mut With<'_>) {
        // What the card did not take before is tried again.
        if self.game.lines > self.best || self.trouble.is_some() {
            self.best = self.best.max(self.game.lines);
            match best::keep(with.files, self.best) {
                Ok(best) => (self.best, self.trouble) = (best, None),
                Err(trouble) => self.trouble = Some(trouble),
            }
        }
    }

    fn fall(&mut self, with: &mut With<'_>) -> Fell {
        self.fell = with.now;
        let fell = self.game.fall(with.random);
        if fell == Fell::Over {
            let before = self.best;
            self.keep(with);
            // The card that is in now may have more than the one from before.
            let before = if self.best > self.game.lines { self.best } else { before };
            self.state = State::Over(GameOver::scored(self.game.lines.into(), before.into()));
        }
        fell
    }

    /// The screen after a row down.
    fn seen(fell: Fell) -> Change {
        if fell == Fell::Over { Change::Opened } else { Change::Progress }
    }

    fn play(&mut self, touch: Touch, with: &mut With<'_>) -> Change {
        // Not with the end of the key that opened the app.
        if matches!(touch, Touch::Press(_)) && !core::mem::replace(&mut self.is_begun, true) {
            with.device.did(Deed::Played);
        }
        match touch {
            Touch::Press(Key::Left) | Touch::Repeat(Key::Left) => _ = self.game.slide(-1),
            Touch::Press(Key::Right) | Touch::Repeat(Key::Right) => _ = self.game.slide(1),
            Touch::Press(Key::Ok) | Touch::Repeat(Key::Ok) => _ = self.game.turn(),
            Touch::Press(Key::Down) => {
                self.is_fast = true;
                return Self::seen(self.fall(with));
            }
            Touch::Release(Key::Down) => self.is_fast = false,
            Touch::Press(Key::Up) => {
                let mut fell = Fell::Further;
                while fell == Fell::Further {
                    fell = self.fall(with);
                }
                return Self::seen(fell);
            }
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
            Some(Entry::Lines) => show(Row::fact(words.lines, count(self.game.lines).as_str())),
            Some(Entry::Best) => show(Row::fact(words.best, count(self.best.max(self.game.lines)).as_str())),
            Some(Entry::NotSaved(trouble)) => show(NotSaved::Card(trouble).row(language)),
            None => {}
        };
        let list = List { count: self.entries().count(), selected, row: &row, empty: None };
        show(&View::new(title, Content::List(list)));
    }

    /// What is on the screen, for whoever does not see the picture.
    fn title(&self, words: &Words) -> Line {
        Line::from_format(format_args!("Tetris, {}: {}", words.lines, self.game.lines))
    }
}

impl App for Tetris {
    const ABOUT: About = About {
        id: "tetris",
        name: Both { english: "Tetris", portuguese: "Tetris" },
        purpose: Both {
            english: "The pieces fall, and full rows go",
            portuguese: "As peças caem e as linhas cheias somem",
        },
        group: Group::Games,
        folder: "tetris",
        old_folder: None,
        origin: Origin::Follows {
            source: "https://github.com/Next-Flip/Momentum-Apps/tree/dev/tetris",
            authors: "xMasterX, jeffplang, noiob",
            license: License::Gpl3,
            notice: include_str!("../NOTICE"),
        },
    };
    const ICON: Option<oxiflipper_design::Drawing<'static>> = Some(icon::ICON);

    const SCENES: &'static [Scene] = &[
        Scene { name: "as it opens", card: Card::In(&[]), steps: &[] },
        Scene { name: "in the middle of a game", card: BEST, steps: GAME },
        Scene {
            name: "paused",
            card: BEST,
            steps: &[Step::Press(Key::Left), Step::Press(Key::Up), Step::Press(Key::Back)],
        },
        Scene { name: "over", card: BEST, steps: LOST },
        Scene { name: "over, with a best that is not on the card", card: Card::Out, steps: ONE_ROW },
    ];

    fn open(_file: Option<&str>, with: &mut With<'_>) -> Self {
        Self {
            game: Game::new(with.random),
            state: State::Playing,
            fell: with.now,
            is_fast: false,
            is_begun: false,
            // With no card there is still a game. It is only said when there is something to keep.
            best: best::read(with.files).unwrap_or(0),
            trouble: None,
        }
    }

    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        match self.state {
            State::Playing => {
                let picture = |canvas: &mut Canvas<'_>| draw(&self.game, self.best, words, canvas);
                show(&View::new(self.title(words).as_str(), Content::Drawing(&picture)));
            }
            State::Paused { selected } => self.show_list(words.paused, selected, language, show),
            State::Over(ending) => {
                let rows = self.entries().count();
                match ending.more(rows) {
                    Some(selected) => self.show_list(GameOver::more_title(language), selected, language, show),
                    None => ending.show(words.lines, rows, self.trouble.map(NotSaved::Card), language, show),
                }
            }
        }
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        let count = self.entries().count();
        let at = match &mut self.state {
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
        matches!(self.state, State::Playing)
    }

    /// The first one stops the game, and the next one closes the app.
    fn back(&mut self, _with: &mut With<'_>) -> Option<Change> {
        match &mut self.state {
            State::Playing => {
                self.state = State::Paused { selected: 0 };
                Some(Change::Opened)
            }
            State::Over(ending) => ending.back(),
            State::Paused { .. } => None,
        }
    }

    fn wakes(&self) -> Option<u32> {
        let State::Playing = self.state else { return None };
        let pace = if self.is_fast { FAST.min(self.game.pace) } else { self.game.pace };
        Some(self.fell.wrapping_add(pace))
    }

    fn wake(&mut self, with: &mut With<'_>) -> Change {
        Self::seen(self.fall(with))
    }

    fn pause(&mut self, _with: &mut With<'_>) {
        if matches!(self.state, State::Playing) {
            self.state = State::Paused { selected: 0 };
        }
    }

    fn leave(&mut self, with: &mut With<'_>) {
        self.keep(with);
    }
}

const BEST: Card = Card::In(&[("best.txt", "Filetype: Oxiflipper Tetris Best\nVersion: 1\nLines: 42\n")]);

const LEFT: Step = Step::Press(Key::Left);
const RIGHT: Step = Step::Press(Key::Right);
const TURN: Step = Step::Press(Key::Ok);
const DROP: Step = Step::Press(Key::Up);

const GAME: &[Step] = &[
    LEFT, LEFT, LEFT, LEFT, LEFT, DROP, LEFT, DROP, RIGHT, RIGHT, DROP, DROP, LEFT, DROP, LEFT, LEFT, LEFT, LEFT, LEFT,
    DROP, LEFT, TURN, DROP, RIGHT, RIGHT, DROP, TURN, TURN, TURN, DROP, LEFT, TURN,
];
const LOST: &[Step] = &[DROP; 10];
/// One row goes away, and the end says why that is not saved.
const ONE_ROW: &[Step] = &[
    LEFT, LEFT, LEFT, LEFT, LEFT, DROP, LEFT, DROP, RIGHT, RIGHT, DROP, DROP, LEFT, DROP, LEFT, LEFT, LEFT, LEFT, LEFT,
    DROP, LEFT, TURN, DROP, RIGHT, RIGHT, DROP, TURN, TURN, TURN, DROP, RIGHT, TURN, DROP, LEFT, LEFT, LEFT, LEFT,
    LEFT, DROP, LEFT, LEFT, LEFT, LEFT, LEFT, TURN, DROP, LEFT, TURN, DROP, LEFT, LEFT, TURN, TURN, TURN, DROP, RIGHT,
    RIGHT, RIGHT, TURN, DROP, DROP, DROP, DROP, DROP, DROP, DROP,
];
