// SPDX-License-Identifier: GPL-3.0-only

//! Zombiez. They walk to the wall, and the person behind it shoots them. The arrows aim, OK shoots, and a held OK
//! reloads once there are no shots left.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

mod best;
mod draw;
mod game;
mod words;

use oxiflipper_design::{Action, Canvas, Content, Key, Line, List, Message, Picture, Row, Touch, View, drawing, step};
use oxiflipper_kit::{
    About, App, Both, Card, Change, Fault, Group, Language, License, Origin, Scene, Step, Trouble, With,
};

use draw::{END, count, draw};
use game::{Game, PACE, places};
use words::{WORDS, Words};

pub struct Zombiez {
    game: Game,
    state: State,
    /// When the game last made a step.
    stepped: u32,
    /// The most zombies that a game had, as far as this app knows.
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
    Zombies,
    Best,
    NotSaved(Trouble),
}

/// Which way a key goes across the field: up and down in landscape, and left and right in portrait. The other two do the
/// same, so nobody has to think about it.
const fn way(key: Key) -> Option<i32> {
    match key {
        Key::Up | Key::Left => Some(-1),
        Key::Down | Key::Right => Some(1),
        Key::Ok | Key::Back => None,
    }
}

impl Zombiez {
    /// The rows of the list, when it is not playing.
    fn entries(&self) -> impl Iterator<Item = Entry> + use<> {
        let go_on = matches!(self.state, State::Paused { .. }).then_some(Entry::GoOn);
        let not_saved = self.trouble.map(Entry::NotSaved);
        go_on.into_iter().chain([Entry::NewGame, Entry::Zombies, Entry::Best]).chain(not_saved)
    }

    fn go_on(&mut self, with: &With<'_>) -> Change {
        self.game.let_go();
        (self.state, self.stepped) = (State::Playing, with.now);
        Change::Opened
    }

    fn keep(&mut self, with: &mut With<'_>) {
        // What the card did not take before is tried again.
        if self.game.points > self.best || self.trouble.is_some() {
            self.best = self.best.max(self.game.points);
            match best::keep(with.files, self.best) {
                Ok(best) => (self.best, self.trouble) = (best, None),
                Err(trouble) => self.trouble = Some(trouble),
            }
        }
    }

    fn play(&mut self, touch: Touch) -> Change {
        match touch {
            Touch::Press(Key::Ok) => self.game.shoot(),
            Touch::Repeat(Key::Ok) => self.game.reload(),
            Touch::Press(key) => way(key).into_iter().for_each(|way| self.game.go(way)),
            Touch::Release(key) => way(key).into_iter().for_each(|way| self.game.stop(way)),
            _ => return Change::Stay,
        }
        Change::Progress
    }

    fn show_list(&self, title: &str, selected: usize, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| match self.entries().nth(at) {
            Some(Entry::GoOn) => show(Row::of(Action::press(words.go_on))),
            // Who still shoots when the game ends does not begin another one.
            Some(Entry::NewGame) => show(Row::of(Action::press(words.new_game).commits())),
            Some(Entry::Zombies) => show(Row::fact(words.zombies, count(self.game.points).as_str())),
            Some(Entry::Best) => show(Row::fact(words.best, count(self.best.max(self.game.points)).as_str())),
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
        Line::from_format(format_args!("Zombiez, {}: {}", words.zombies, self.game.points))
    }
}

impl App for Zombiez {
    const ABOUT: About = About {
        id: "zombiez",
        name: Both { english: "Zombiez", portuguese: "Zombiez" },
        purpose: Both { english: "Hold the wall against zombies", portuguese: "Defenda o muro dos zumbis" },
        group: Group::Games,
        folder: "zombiez",
        old_folder: None,
        origin: Origin::Follows {
            source: "https://github.com/Next-Flip/Momentum-Apps/tree/dev/zombiez",
            authors: "DevMilanIan, xMasterX, Dooskington",
            license: License::Gpl3,
            notice: include_str!("../NOTICE"),
        },
    };

    const SCENES: &'static [Scene] = &[
        Scene { name: "as it opens", card: Card::In(&[]), steps: &[] },
        Scene { name: "in the middle of a game", card: BEST, steps: GAME },
        Scene { name: "with no shots left", card: BEST, steps: EMPTY },
        Scene { name: "paused", card: BEST, steps: &[OK, OK, Step::Press(Key::Back)] },
        Scene { name: "over", card: BEST, steps: &[OK, Step::Wait(ALONE)] },
        Scene { name: "over, with a best that is not on the card", card: Card::Out, steps: HIT },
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
                let picture = Picture::Large(&LARGE);
                let message = Message { picture, heading: "", body: words.how, progress: None };
                let view = View::new("Zombiez", Content::Message(message));
                show(&View { action: Some(Action::press(words.play)), ..view });
            }
            State::Playing => {
                let picture = |canvas: &mut Canvas<'_>| draw(&self.game, words, canvas);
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
            State::Playing => return self.play(touch),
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
        // One step, however late it is, so that nobody gets to the wall while the device was busy.
        self.stepped = with.now;
        let (first, count) = places();
        let is_at_wall = self.game.step(END, || first + with.random.below(count) as i32);
        if self.game.is_over {
            let before = self.best;
            self.keep(with);
            self.state = State::Over { selected: 0, is_best: self.best > before && self.best == self.game.points };
            return Change::Opened;
        }
        if is_at_wall { Change::Felt } else { Change::Progress }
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

/// Who it is about, for the screen before the first game.
const LARGE: oxiflipper_design::Drawing = drawing!(
    "........#######......"
    ".......#########....."
    ".......###..#..#....."
    ".......###..#..#....."
    ".......#########....."
    "........#######......"
    "........#.#.#.#......"
    ".........#####......."
    "..........###........"
    "#.#################.."
    "###################.."
    "#.#################.."
    ".........##########.."
    "#.#################.."
    "###################.."
    "#.#################.."
    ".........##########.."
    ".........#########..."
    ".........########...."
    ".........###..###...."
    ".........###...###..."
    "........###....###..."
    ".......###......###.."
    ".....#####....#####.."
);

const BEST: Card = Card::In(&[("best.txt", "Filetype: Oxiflipper Zombiez Best\nVersion: 1\nZombies: 42\n")]);

const OK: Step = Step::Press(Key::Ok);
const UP: Step = Step::Hold(Key::Up);
const DOWN: Step = Step::Hold(Key::Down);
/// Long enough for all the lives, when nobody shoots.
const ALONE: u32 = 70_000;

const GAME: &[Step] = &[OK, OK, DOWN, OK, OK];
const EMPTY: &[Step] = &[OK, OK, OK, UP, OK, OK, DOWN, OK, OK, UP, OK, OK, OK, OK];
const HIT: &[Step] = &[OK, OK, UP, OK, OK, DOWN, OK, OK, UP, OK, Step::Wait(ALONE), Step::Press(Key::Up)];
