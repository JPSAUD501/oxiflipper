// SPDX-License-Identifier: GPL-3.0-only

//! What our small arcade games share: the screen before a game, the pause, the end, the best on the card, and a
//! [`Field`] that turns with the device. A game is a [`Game`], and [`Arcade`] makes an app of it.

#![no_std]
#![forbid(unsafe_code)]

mod best;
mod field;

use oxiflipper_design::{Action, Canvas, Content, Drawing, Key, Line, List, Message, Picture, Row, Touch, View, step};
use oxiflipper_files::Kind;
use oxiflipper_kit::{About, App, Both, Change, Fault, Language, License, Origin, Random, Scene, Trouble, With};

pub use field::{ACROSS, ALONG, Field};

/// Milliseconds from one step of a game to the next.
const PACE: u32 = 40;

/// These games follow no other. The kit has no origin for that yet, so it is said as what it is: our own source.
pub const OURS: Origin = Origin::Follows {
    source: "https://github.com/JPSAUD501/oxiflipper",
    authors: "The authors of Oxiflipper",
    license: License::Gpl3,
    notice: "An original game of Oxiflipper, under the GNU General Public License, version 3.",
};

pub trait Game: Sized {
    const ABOUT: About;
    const SCENES: &'static [Scene];
    /// The file with the best, with one kind and one version.
    const BEST: &'static [Kind<()>];
    /// What to do, for the screen before the first game.
    const HOW: Both<&'static str>;
    /// What is counted.
    const COUNTS: Both<&'static str>;
    /// Who it is about.
    const PICTURE: &'static Drawing;

    fn new(random: &mut Random) -> Self;
    fn score(&self) -> u16;
    /// How many more mistakes it takes, for a game that allows some.
    fn left(&self) -> u8 {
        0
    }
    fn press(&mut self, key: Key);
    fn release(&mut self, _key: Key) {}
    /// No key is down any more, whatever was before.
    fn let_go(&mut self) {}
    /// Whether the game goes on after this step.
    fn step(&mut self, random: &mut Random) -> bool;
    fn draw(&self, field: &mut Field<'_, '_>);
}

/// Which way a key goes across the field. Two of them do the same, because across is up and down in landscape, and left
/// and right in portrait.
pub const fn way(key: Key) -> Option<i32> {
    match key {
        Key::Up | Key::Left => Some(-1),
        Key::Down | Key::Right => Some(1),
        Key::Ok | Key::Back => None,
    }
}

pub struct Arcade<G> {
    game: G,
    state: State,
    /// When the game last made a step.
    stepped: u32,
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
    Score,
    Best,
    NotSaved(Trouble),
}

struct Words {
    play: &'static str,
    paused: &'static str,
    over: &'static str,
    new_best: &'static str,
    go_on: &'static str,
    new_game: &'static str,
    best: &'static str,
    not_saved: &'static str,
}

const WORDS: Both<Words> = Both {
    english: Words {
        play: "Play",
        paused: "Paused",
        over: "Game over",
        new_best: "New best",
        go_on: "Go on",
        new_game: "New game",
        best: "Best",
        not_saved: "Not saved",
    },
    portuguese: Words {
        play: "Jogar",
        paused: "Em pausa",
        over: "Fim de jogo",
        new_best: "Novo recorde",
        go_on: "Continuar",
        new_game: "Novo jogo",
        best: "Recorde",
        not_saved: "Não salvo",
    },
};

fn number(count: u16) -> Line {
    Line::from_format(format_args!("{count}"))
}

impl<G: Game> Arcade<G> {
    pub const fn game(&self) -> &G {
        &self.game
    }

    fn entries(&self) -> impl Iterator<Item = Entry> + use<G> {
        let go_on = matches!(self.state, State::Paused { .. }).then_some(Entry::GoOn);
        let not_saved = self.trouble.map(Entry::NotSaved);
        go_on.into_iter().chain([Entry::NewGame, Entry::Score, Entry::Best]).chain(not_saved)
    }

    fn go_on(&mut self, with: &With<'_>) -> Change {
        self.game.let_go();
        (self.state, self.stepped) = (State::Playing, with.now);
        Change::Opened
    }

    fn keep(&mut self, with: &mut With<'_>) {
        // What the card did not take before is tried again.
        if self.game.score() > self.best || self.trouble.is_some() {
            self.best = self.best.max(self.game.score());
            match best::keep(with.files, G::BEST, self.best) {
                Ok(best) => (self.best, self.trouble) = (best, None),
                Err(trouble) => self.trouble = Some(trouble),
            }
        }
    }

    fn show_list(&self, title: &str, selected: usize, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        let score = self.game.score();
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| match self.entries().nth(at) {
            Some(Entry::GoOn) => show(Row::of(Action::press(words.go_on))),
            // Who still plays when the game ends does not begin another one.
            Some(Entry::NewGame) => show(Row::of(Action::press(words.new_game).commits())),
            Some(Entry::Score) => show(Row::fact(*G::COUNTS.of(language), number(score).as_str())),
            Some(Entry::Best) => show(Row::fact(words.best, number(self.best.max(score)).as_str())),
            Some(Entry::NotSaved(trouble)) => {
                show(Row::fact(words.not_saved, Fault::Card(trouble).message(language).heading));
            }
            None => {}
        };
        let list = List { count: self.entries().count(), selected, row: &row, empty: None };
        show(&View::new(title, Content::List(list)));
    }
}

impl<G: Game> App for Arcade<G> {
    const ABOUT: About = G::ABOUT;
    const SCENES: &'static [Scene] = G::SCENES;

    fn open(_file: Option<&str>, with: &mut With<'_>) -> Self {
        Self {
            game: G::new(with.random),
            state: State::Ready,
            stepped: with.now,
            // With no card there is still a game. It is only said when there is something to keep.
            best: best::read(with.files, G::BEST).unwrap_or(0),
            trouble: None,
        }
    }

    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        let name = G::ABOUT.name.of(language);
        match self.state {
            State::Ready => {
                let message = Message {
                    picture: Picture::Large(G::PICTURE),
                    heading: "",
                    body: G::HOW.of(language),
                    progress: None,
                };
                let view = View::new(*name, Content::Message(message));
                show(&View { action: Some(Action::press(words.play)), ..view });
            }
            State::Playing => {
                let (score, left) = (number(self.game.score()), self.game.left());
                let picture = |canvas: &mut Canvas<'_>| {
                    field::draw_top(score.as_str(), left, canvas);
                    self.game.draw(&mut Field::new(canvas));
                };
                let title = Line::from_format(format_args!("{name}, {}: {}", G::COUNTS.of(language), score.as_str()));
                show(&View::new(title.as_str(), Content::Drawing(&picture)));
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
            State::Playing => {
                match touch {
                    Touch::Press(key) => self.game.press(key),
                    Touch::Release(key) => self.game.release(key),
                    _ => return Change::Stay,
                }
                return Change::Progress;
            }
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
                self.game = G::new(with.random);
                self.go_on(with)
            }
            _ => Change::Stay,
        }
    }

    fn is_playing(&self) -> bool {
        matches!(self.state, State::Playing)
    }

    /// The first one stops the game, and the next one closes the app.
    fn back(&mut self, _with: &mut With<'_>) -> Option<Change> {
        self.is_playing().then(|| {
            self.state = State::Paused { selected: 0 };
            Change::Opened
        })
    }

    fn wakes(&self) -> Option<u32> {
        self.is_playing().then(|| self.stepped.wrapping_add(PACE))
    }

    fn wake(&mut self, with: &mut With<'_>) -> Change {
        // One step, however late it is: a game that hung does not jump into a wall.
        self.stepped = with.now;
        if self.game.step(with.random) {
            return Change::Progress;
        }
        let is_best = self.game.score() > self.best;
        self.keep(with);
        self.state = State::Over { selected: 0, is_best: is_best && self.best == self.game.score() };
        Change::Opened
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
