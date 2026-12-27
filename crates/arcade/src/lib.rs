// SPDX-License-Identifier: GPL-3.0-only

//! What our small arcade games share: the screen before a game, the pause, the end, the fingers on Left and Right, and
//! the best on the card. A game is a [`Game`], and [`Arcade`] makes an app of it. One that needs other keys or another
//! pause is an app of its own. For those there are the [`Record`], the four [`Arrows`] and the [`Tilt`] of the device.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

mod arrows;
mod best;
mod record;
mod sides;
mod tilt;

use oxiflipper_design::{
    Action, Canvas, Content, Drawing, Key, Line, List, Message, Picture, Row, Touch, Turn, View, step, within,
};
use oxiflipper_kit::{
    About, App, AtEnd, Both, Change, Deed, GameOver, Language, NotSaved, Note, Random, Scene, Trouble, With,
};

pub use arrows::Arrows;
pub use best::Best;
pub use record::Record;
use sides::Sides;
pub use tilt::Tilt;

/// The rules and the picture of a game. Time only comes in steps.
pub trait Game: Sized {
    const ABOUT: About;
    const ICON: Drawing<'static>;
    const SCENES: &'static [Scene];
    const BEST: Best;
    /// Milliseconds from one step to the next.
    const PACE: u32;
    /// What to do, for the screen before the first game.
    const HOW: Both<&'static str>;
    /// What is counted.
    const COUNTS: Both<&'static str>;
    /// What to choose before a game, when there is something: "Other bird".
    const OTHER: Option<Both<&'static str>> = None;
    /// What a [`Went::Hit`] sounds like.
    const HIT: Option<Note> = None;
    /// The dolphin gets points for a game that begins, as in Momentum's app.
    const HAS_POINTS: bool = false;

    fn new() -> Self;
    /// The next one, with what the person chose for this one.
    fn again(&self) -> Self {
        Self::new()
    }
    /// The next of those that [`Game::OTHER`] offers.
    fn choose(&mut self) {}
    /// Over the screen before a game.
    fn name(&self, language: Language) -> &'static str {
        Self::ABOUT.name.of(language)
    }
    fn picture(&self) -> &'static Drawing<'static>;
    fn score(&self) -> u32;
    /// How the person holds the device, each time that the game begins or goes on.
    fn turn(&mut self, _turn: Turn) {}
    /// Any key but Left, Right and Back, as it goes down.
    fn press(&mut self, key: Key, random: &mut Random);
    /// `way` is -1 while Left is down, 1 while Right is, and else 0.
    fn step(&mut self, way: i32, random: &mut Random) -> Went;
    fn draw(&self, best: u32, language: Language, canvas: &mut Canvas<'_>);
}

/// What came of a step.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Went {
    On,
    /// The same, and something was hit. It is heard when the game has a [`Game::HIT`].
    Hit,
    Over,
}

pub struct Arcade<G> {
    game: G,
    state: State,
    sides: Sides,
    /// When the last step was due.
    stepped: u32,
    best: u32,
    /// Why the best is not on the card.
    trouble: Option<Trouble>,
}

enum State {
    Ready,
    Playing,
    Paused { selected: usize },
    Over(GameOver),
}

#[derive(Clone, Copy)]
enum Entry {
    GoOn,
    NewGame,
    NotSaved(Trouble),
    Choose(Both<&'static str>),
    Score,
    Best,
}

struct Words {
    play: &'static str,
    paused: &'static str,
    go_on: &'static str,
    new_game: &'static str,
    best: &'static str,
}

const WORDS: Both<Words> = Both {
    english: Words { play: "Play", paused: "Paused", go_on: "Go on", new_game: "New game", best: "Best" },
    portuguese: Words { play: "Jogar", paused: "Em pausa", go_on: "Continuar", new_game: "Novo jogo", best: "Recorde" },
};

/// Steps that come late are made up for up to here, in milliseconds.
const MADE_UP: u32 = 200;

/// A count, to be written on a picture or in a row.
pub fn number(count: u32) -> Line {
    Line::from_format(format_args!("{count}"))
}

/// How long a game took, in minutes and seconds.
pub fn time(seconds: u32) -> Line {
    Line::from_format(format_args!("{}:{:02}", seconds / 60, seconds % 60))
}

/// When the step was due that is taken now, after the one that was due at `stepped`. With this as the last one, the
/// steps that came late are made up for. Later than a moment the game goes on from where it is, so that it does not run
/// away from the person.
pub const fn caught_up(stepped: u32, pace: u32, now: u32) -> u32 {
    let due = stepped.wrapping_add(pace);
    if now.wrapping_sub(due) < MADE_UP { due } else { now }
}

impl<G: Game> Arcade<G> {
    pub const fn game(&self) -> &G {
        &self.game
    }

    /// The rows of the list in a pause, and of what else there is at the end.
    fn entries(&self) -> impl Iterator<Item = Entry> + use<G> {
        let (first, last): (&[Entry], &[Entry]) = match self.state {
            State::Over(_) => (&[], &[]),
            _ => (&[Entry::GoOn, Entry::NewGame], &[Entry::Score, Entry::Best]),
        };
        // Who chooses another one ends this game, so it is not among what can be done in a pause.
        let choose = G::OTHER.filter(|_| matches!(self.state, State::Over(_))).map(Entry::Choose);
        first.iter().copied().chain(choose).chain(self.trouble.map(Entry::NotSaved)).chain(last.iter().copied())
    }

    fn begin(&mut self, with: &mut With<'_>) -> Change {
        if G::HAS_POINTS {
            with.device.did(Deed::Played);
        }
        self.go_on(with)
    }

    fn go_on(&mut self, with: &With<'_>) -> Change {
        self.game.turn(with.turn);
        (self.state, self.stepped, self.sides) = (State::Playing, with.now, Sides::default());
        Change::Opened
    }

    fn new_game(&mut self, with: &mut With<'_>) -> Change {
        self.keep(with);
        self.game = self.game.again();
        self.begin(with)
    }

    fn keep(&mut self, with: &mut With<'_>) {
        // What the card did not take before is tried again.
        if self.game.score() > self.best || self.trouble.is_some() {
            self.best = self.best.max(self.game.score());
            match G::BEST.keep(with.files, self.best) {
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
            Some(Entry::Choose(other)) => show(Row::of(Action::press(other.of(language)))),
            Some(Entry::Score) => show(Row::fact(*G::COUNTS.of(language), number(score).as_str())),
            Some(Entry::Best) => show(Row::fact(words.best, number(self.best.max(score)).as_str())),
            Some(Entry::NotSaved(trouble)) => show(NotSaved::Card(trouble).row(language)),
            None => {}
        };
        let list = List { count: self.entries().count(), selected, row: &row, empty: None };
        show(&View::new(title, Content::List(list)));
    }
}

impl<G: Game> App for Arcade<G> {
    const ABOUT: About = G::ABOUT;
    const ICON: Option<Drawing<'static>> = Some(G::ICON);
    const SCENES: &'static [Scene] = G::SCENES;

    fn open(_file: Option<&str>, with: &mut With<'_>) -> Self {
        Self {
            game: G::new(),
            state: State::Ready,
            sides: Sides::default(),
            stepped: with.now,
            // With no card there is still a game. It is only said when there is something to keep.
            best: G::BEST.read(with.files).unwrap_or(0),
            trouble: None,
        }
    }

    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        match self.state {
            State::Ready => {
                let best = if self.best == 0 {
                    Line::default()
                } else {
                    Line::from_format(format_args!("{}: {}", words.best, self.best))
                };
                let message = Message {
                    picture: Picture::Large(self.game.picture()),
                    heading: best.as_str(),
                    body: G::HOW.of(language),
                    progress: None,
                };
                show(&View {
                    action: Some(Action::press(words.play)),
                    right: G::OTHER.as_ref().map(|other| Action::press(other.of(language))),
                    ..View::new(self.game.name(language), Content::Message(message))
                });
            }
            State::Playing => {
                let picture = |canvas: &mut Canvas<'_>| self.game.draw(self.best, language, canvas);
                let (name, counts) = (self.game.name(language), G::COUNTS.of(language));
                let title = Line::from_format(format_args!("{name}, {counts}: {}", self.game.score()));
                show(&View::new(title.as_str(), Content::Drawing(&picture)));
            }
            State::Paused { selected } => self.show_list(words.paused, selected, language, show),
            State::Over(ending) => {
                let rows = self.entries().count();
                match ending.more(rows) {
                    Some(selected) => self.show_list(GameOver::more_title(language), selected, language, show),
                    None => {
                        let not_saved = self.trouble.map(NotSaved::Card);
                        ending.show(self.game.name(language), rows, not_saved, language, show);
                    }
                }
            }
        }
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        let count = self.entries().count();
        let at = match &mut self.state {
            State::Ready if is_ok => return self.begin(with),
            State::Ready if touch == Touch::Press(Key::Right) && G::OTHER.is_some() => {
                self.game.choose();
                return Change::Moved;
            }
            State::Ready => return Change::Stay,
            State::Playing => {
                match touch {
                    Touch::Press(key) if !self.sides.press(key) => self.game.press(key, with.random),
                    Touch::Press(_) => {}
                    Touch::Release(key) => self.sides.release(key),
                    _ => return Change::Stay,
                }
                return Change::Progress;
            }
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
            Some(Entry::Choose(_)) => {
                self.keep(with);
                (self.game, self.state) = (self.game.again(), State::Ready);
                Change::Opened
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
            _ => None,
        }
    }

    fn wakes(&self) -> Option<u32> {
        self.is_playing().then(|| self.stepped.wrapping_add(G::PACE))
    }

    fn wake(&mut self, with: &mut With<'_>) -> Change {
        self.stepped = caught_up(self.stepped, G::PACE, with.now);
        match self.game.step(self.sides.take(), with.random) {
            Went::On => Change::Progress,
            Went::Hit => {
                if let Some(note) = G::HIT {
                    with.sound.play(&[note]);
                }
                Change::Progress
            }
            Went::Over => {
                let (score, before) = (self.game.score(), self.best);
                self.keep(with);
                // The card that is in now may have more than the one from before.
                let before = if self.best > score { self.best } else { before };
                self.state = State::Over(GameOver::scored(score, before));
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
