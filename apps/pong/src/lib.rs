// SPDX-License-Identifier: GPL-3.0-only

//! Pong against the Flipper. The arrows move the paddle: up and down in landscape, and left and right in portrait.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

mod draw;
mod game;
mod icon;
mod settings;
mod words;

use oxiflipper_design::{Action, Canvas, Content, Detail, Key, Line, List, Row, Touch, View, step, within};
use oxiflipper_kit::{
    About, App, Both, Card, Change, Glow, Group, Language, NotSaved, Origin, Random, Rgb, Scene, Step, Trouble, With,
};

use draw::draw;
use game::{Ball, Game, PACE, Side};
use settings::End;
use words::WORDS;

pub struct Pong {
    game: Game,
    state: State,
    /// When the game last made a step.
    stepped: u32,
    end: End,
    /// The end is another one than the one on the card.
    has_changed: bool,
    /// Why it is not on the card.
    trouble: Option<Trouble>,
}

enum State {
    Ready { selected: usize },
    Playing,
    Paused { selected: usize },
    Over { selected: usize },
}

#[derive(Clone, Copy)]
enum Entry {
    Play,
    GoOn,
    NewGame,
    EndsAt,
    Person,
    Rival,
    NotSaved(Trouble),
}

/// Two keys do the same, because the paddle goes up and down in landscape, and left and right in portrait.
const fn way(key: Key) -> Option<i32> {
    match key {
        Key::Up | Key::Left => Some(-1),
        Key::Down | Key::Right => Some(1),
        Key::Ok | Key::Back => None,
    }
}

fn new_game(random: &mut Random) -> Game {
    let towards = if random.below(2) == 0 { Side::Person } else { Side::Rival };
    Game::new(Ball::new(towards, random.below(2) == 0))
}

fn points(count: u16) -> Line {
    Line::from_format(format_args!("{count}"))
}

impl Pong {
    /// The rows of the list, when it is not playing.
    fn entries(&self) -> impl Iterator<Item = Entry> + use<> {
        let entries: &[Entry] = match self.state {
            State::Ready { .. } => &[Entry::Play, Entry::EndsAt],
            State::Paused { .. } => &[Entry::GoOn, Entry::NewGame, Entry::EndsAt, Entry::Person, Entry::Rival],
            State::Playing | State::Over { .. } => &[Entry::NewGame, Entry::EndsAt, Entry::Person, Entry::Rival],
        };
        entries.iter().copied().chain(self.trouble.map(Entry::NotSaved))
    }

    fn go_on(&mut self, with: &mut With<'_>) -> Change {
        self.game.get_ready();
        (self.state, self.stepped) = (State::Playing, with.now);
        self.show_way(with);
        Change::Opened
    }

    /// The light of the device says whose ball it is, for as long as there is one.
    fn show_way(&self, with: &mut With<'_>) {
        let color = match self.game.ball.towards {
            Side::Person => Rgb::BLUE,
            Side::Rival => Rgb::RED,
        };
        with.device.light(self.is_playing().then_some(Glow::new(color)));
    }

    fn keep(&mut self, with: &mut With<'_>) {
        if self.has_changed {
            self.trouble = settings::save(with.files, self.end).err();
            self.has_changed = self.trouble.is_some();
        }
    }

    fn show_list(&self, title: &str, selected: usize, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| match self.entries().nth(at) {
            Some(Entry::Play) => show(Row::of(Action::press(words.play))),
            Some(Entry::GoOn) => show(Row::of(Action::press(words.go_on))),
            // Who still plays when the game ends does not begin another one.
            Some(Entry::NewGame) => show(Row::of(Action::press(words.new_game).commits())),
            Some(Entry::EndsAt) => {
                let end = self.end.points().map(points);
                let end = Detail::Choice(end.as_ref().map_or(words.never, Line::as_str).into());
                show(Row::new(words.ends_at, Action::press(words.change)).detail(end));
            }
            Some(Entry::Person) => show(Row::fact(words.you, points(self.game.points.0).as_str())),
            Some(Entry::Rival) => show(Row::fact("Flipper", points(self.game.points.1).as_str())),
            Some(Entry::NotSaved(trouble)) => show(NotSaved::Card(trouble).row(language)),
            None => {}
        };
        let list = List { count: self.entries().count(), selected, row: &row, empty: None };
        show(&View::new(title, Content::List(list)));
    }
}

impl App for Pong {
    const ABOUT: About = About {
        id: "flipper_pong",
        name: Both { english: "Pong", portuguese: "Pong" },
        purpose: Both { english: "Play Pong against the Flipper", portuguese: "Jogue Pong contra o Flipper" },
        group: Group::Games,
        folder: "flipper_pong",
        old_folder: None,
        origin: Origin::Behavior {
            source: "https://github.com/Next-Flip/Momentum-Apps/tree/dev/pong",
            authors: "nmrr, SimplyMinimal",
        },
    };
    const ICON: Option<oxiflipper_design::Drawing<'static>> = Some(icon::ICON);

    const SCENES: &'static [Scene] = &[
        Scene { name: "as it opens", card: Card::In(&[]), steps: &[] },
        Scene { name: "in the middle of a game", card: Card::In(&[]), steps: GAME },
        Scene { name: "paused", card: Card::In(&[]), steps: PAUSED },
        Scene { name: "over", card: Card::In(&[]), steps: &[OK, Step::Wait(120_000)] },
        Scene { name: "with an end that is not on the card", card: Card::Out, steps: &[DOWN, RIGHT, UP, UP] },
    ];

    fn open(_file: Option<&str>, with: &mut With<'_>) -> Self {
        Self {
            game: new_game(with.random),
            state: State::Ready { selected: 0 },
            stepped: with.now,
            end: settings::read(with.files).unwrap_or_default(),
            has_changed: false,
            trouble: None,
        }
    }

    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        match self.state {
            State::Ready { selected } => self.show_list("Pong", selected, language, show),
            State::Playing => {
                // What is on the screen, for whoever does not see the picture.
                let (person, rival) = self.game.points;
                let title = Line::from_format(format_args!("{}: {person}, Flipper: {rival}", words.you));
                let picture = |canvas: &mut Canvas<'_>| draw(&self.game, canvas);
                show(&View::new(title.as_str(), Content::Drawing(&picture)));
            }
            State::Paused { selected } => self.show_list(words.paused, selected, language, show),
            State::Over { selected } => {
                let title = if self.game.leader() == Some(Side::Person) { words.won } else { words.lost };
                self.show_list(title, selected, language, show);
            }
        }
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        let count = self.entries().count();
        let (State::Ready { selected } | State::Paused { selected } | State::Over { selected }) = &mut self.state
        else {
            match touch {
                Touch::Press(key) => way(key).into_iter().for_each(|way| self.game.go(way)),
                Touch::Release(key) => way(key).into_iter().for_each(|way| self.game.stop(way)),
                _ => return Change::Stay,
            }
            return Change::Progress;
        };
        let at = within(*selected, count);
        let is_sideways = matches!(touch, Touch::Press(Key::Left | Key::Right));
        if !is_ok && !is_sideways {
            *selected = step(at, count, touch);
            return Change::Moved;
        }
        match self.entries().nth(at) {
            Some(Entry::EndsAt) => {
                self.end = self.end.next(touch == Touch::Press(Key::Left));
                self.has_changed = true;
                self.keep(with);
                Change::Moved
            }
            Some(Entry::Play | Entry::GoOn) if is_ok => self.go_on(with),
            Some(Entry::NewGame) if is_ok => {
                self.game = new_game(with.random);
                self.go_on(with)
            }
            Some(Entry::NotSaved(_)) if is_ok => {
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
        // One step, however late it is, so that no ball goes by while the device was busy. Less than a
        // step is made up for, or the game would be slower than it says.
        let due = self.stepped.wrapping_add(PACE);
        self.stepped = if with.now.wrapping_sub(due) < PACE { due } else { with.now };
        let is_point = self.game.step(|| 1 + with.random.below(3) as i32);
        self.show_way(with);
        if !is_point {
            return Change::Progress;
        }
        // The end can be under the points that are there, because the pause has it too. When they are even then, the
        // next point decides.
        let (person, rival) = self.game.points;
        if self.game.leader().is_some() && self.end.points().is_some_and(|end| person.max(rival) >= end) {
            self.state = State::Over { selected: 0 };
            self.show_way(with);
            return Change::Opened;
        }
        Change::Felt
    }

    fn pause(&mut self, with: &mut With<'_>) {
        if self.is_playing() {
            self.state = State::Paused { selected: 0 };
            self.show_way(with);
        }
    }

    fn leave(&mut self, with: &mut With<'_>) {
        self.keep(with);
    }
}

const OK: Step = Step::Press(Key::Ok);
const UP: Step = Step::Press(Key::Up);
const DOWN: Step = Step::Press(Key::Down);
const RIGHT: Step = Step::Press(Key::Right);

const GAME: &[Step] = &[OK, Step::Wait(12_000), UP, Step::Hold(Key::Down)];
const PAUSED: &[Step] = &[OK, Step::Wait(12_000), Step::Press(Key::Back)];
