// SPDX-License-Identifier: GPL-3.0-only

//! Air Labyrinth. A ball rolls through a maze to its way out, with the tilt of the device when the Video Game Module is
//! there, and always with the arrows.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

mod game;
mod icon;
mod maze;
mod words;

#[cfg(test)]
mod tests;

use oxiflipper_arcade::{Arrows, Best, Tilt, caught_up, number, time};
use oxiflipper_design::{
    Action, Area, Canvas, Content, Drawing, Ink, Key, Line, List, Message, Picture, Row, Touch, Turn, View, drawing,
    step, within,
};
use oxiflipper_files::Kind;
use oxiflipper_kit::{
    About, App, Both, Card, Change, Group, Language, License, NotSaved, Origin, Scene, Step, Trouble, With,
};

use game::{Game, Ways};
use maze::SQUARE;
use words::{WORDS, Words};

/// Milliseconds for each step, which is thirty of them in a second.
const PACE: u32 = 33;

/// The number of the farthest maze that the person got to.
const FARTHEST: Best = Best::Ours(&[Kind { name: "Oxiflipper Air Labyrinth Maze", versions: 1..=1, kind: () }]);

const PICTURE: Drawing = drawing!(
    "###############################"
    "#.....#.................#.....#"
    "#.....#.................#.....#"
    "#.....#.................#.....#"
    "#.....#.....#######.....#.....#"
    "#.....#.....#.....#.....#.....#"
    "#.....#.....#.....#.....#.....#"
    "#.....#.....#.....#.....#.....#"
    "#.....#.....#.....#.....#.....#"
    "#.....#.....#.....#.....#.....#"
    "#...........#.....#............"
    "#..##.......#.....#............"
    "#.####......#.....#............"
    "#.####......#.....#............"
    "#..##.......#.....#............"
    "###############################"
);

pub struct AirLabyrinth {
    game: Game,
    state: State,
    arrows: Arrows,
    /// There is one, so the words speak of it.
    has_tilt: bool,
    /// When the last step was due.
    stepped: u32,
    farthest: u32,
    /// Why the farthest one is not on the card.
    trouble: Option<Trouble>,
}

enum State {
    Ready,
    Playing,
    Paused { selected: usize },
    Out { selected: usize },
}

#[derive(Clone, Copy)]
enum Entry {
    GoOn,
    Next,
    Again,
    Time,
    Bumps,
    NotSaved(Trouble),
}

impl AirLabyrinth {
    /// The rows of the list, when nobody plays.
    fn entries(&self) -> impl Iterator<Item = Entry> + use<> {
        let first = if matches!(self.state, State::Out { .. }) { Entry::Next } else { Entry::GoOn };
        [first, Entry::Again, Entry::Time, Entry::Bumps].into_iter().chain(self.trouble.map(Entry::NotSaved))
    }

    fn go_on(&mut self, with: &With<'_>) -> Change {
        (self.state, self.stepped, self.arrows) = (State::Playing, with.now, Arrows::default());
        Change::Opened
    }

    /// Puts the farthest one on the card, when it is not there.
    fn keep(&mut self, with: &mut With<'_>) {
        match FARTHEST.keep(with.files, self.farthest) {
            Ok(farthest) => (self.farthest, self.trouble) = (farthest, None),
            Err(trouble) => self.trouble = Some(trouble),
        }
    }

    fn show_ready(&self, words: &Words, show: &mut dyn FnMut(&View<'_>)) {
        let heading = Line::from_format(format_args!("{} {}", words.maze, self.game.number));
        let message = Message {
            picture: Picture::Large(&PICTURE),
            heading: heading.as_str(),
            body: if self.has_tilt { words.how_tilt } else { words.how },
            progress: None,
        };
        show(&View {
            action: Some(Action::press(words.play)),
            // There is only one until the person is out of it.
            right: (self.farthest > 1).then(|| Action::press(words.other_maze)),
            ..View::new("Air Labyrinth", Content::Message(message))
        });
    }

    fn show_list(&self, title: &str, selected: usize, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| match self.entries().nth(at) {
            Some(Entry::GoOn) => show(Row::of(Action::press(words.go_on))),
            // Who still plays when the ball is out does not begin another one.
            Some(Entry::Next) => show(Row::of(Action::press(words.next).commits())),
            Some(Entry::Again) => show(Row::of(Action::press(words.again))),
            Some(Entry::Time) => show(Row::fact(words.time, time(self.game.steps * PACE / 1000).as_str())),
            Some(Entry::Bumps) => show(Row::fact(words.bumps, number(self.game.bumps).as_str())),
            Some(Entry::NotSaved(trouble)) => show(NotSaved::Card(trouble).row(language)),
            None => {}
        };
        let list = List { count: self.entries().count(), selected, row: &row, empty: None };
        show(&View::new(title, Content::List(list)));
    }

    fn draw(&self, canvas: &mut Canvas<'_>) {
        let is_portrait = canvas.is_portrait();
        let seen = |x, y| if is_portrait { (y, x) } else { (x, y) };
        for (x, y) in self.game.maze.squares() {
            let (x, y) = seen(x, y);
            canvas.fill(Area::new(x, y, SQUARE, SQUARE), Ink::Dark);
        }
        let (x, y) = seen(self.game.x - 2, self.game.y - 2);
        // Round, with four dots each way.
        canvas.fill(Area::new(x + 1, y, 2, 4), Ink::Dark);
        canvas.fill(Area::new(x, y + 1, 4, 2), Ink::Dark);
    }
}

impl App for AirLabyrinth {
    const ABOUT: About = About {
        id: "air_labyrinth",
        name: Both { english: "Air Labyrinth", portuguese: "Air Labyrinth" },
        purpose: Both {
            english: "Roll a ball out of a maze by tilting the Flipper",
            portuguese: "Tire a bola de um labirinto inclinando o Flipper",
        },
        group: Group::Games,
        folder: "air_labyrinth",
        old_folder: None,
        origin: Origin::Follows {
            source: "https://github.com/jamisonderek/flipper-zero-tutorials/tree/main/vgm/apps/air_labyrinth",
            authors: "CodeAllNight (MrDerekJamison)",
            license: License::Gpl3,
            notice: include_str!("../NOTICE"),
        },
    };
    const ICON: Option<oxiflipper_design::Drawing<'static>> = Some(icon::ICON);

    const SCENES: &'static [Scene] = &[
        Scene { name: "as it opens", card: Card::In(&[]), steps: &[] },
        Scene { name: "as it opens, after a few mazes", card: SEVENTH, steps: &[] },
        Scene { name: "the first maze", card: Card::In(&[]), steps: &[OK, LEFT, LEFT] },
        Scene { name: "a maze of ours", card: SEVENTH, steps: &[OK] },
        Scene { name: "paused", card: Card::In(&[]), steps: &[OK, LEFT, LEFT, LEFT, Step::Press(Key::Back)] },
        Scene { name: "out of the maze", card: Card::In(&[]), steps: OUT },
        Scene { name: "out of the maze, with no card", card: Card::Out, steps: &NOT_SAVED },
    ];

    fn open(_file: Option<&str>, with: &mut With<'_>) -> Self {
        // With no card there is still a game. It is only said when there is something to keep.
        let farthest = FARTHEST.read(with.files).unwrap_or(0).max(1);
        Self {
            game: Game::new(farthest),
            state: State::Ready,
            arrows: Arrows::default(),
            has_tilt: Tilt::now(with).is_some(),
            stepped: with.now,
            farthest,
            trouble: None,
        }
    }

    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        match self.state {
            State::Ready => self.show_ready(words, show),
            State::Playing => {
                // For whoever does not see the picture.
                let title = Line::from_format(format_args!("Air Labyrinth, {} {}", words.maze, self.game.number));
                show(&View::new(title.as_str(), Content::Drawing(&|canvas| self.draw(canvas))));
            }
            State::Paused { selected } => self.show_list(words.paused, selected, language, show),
            State::Out { selected } => self.show_list(words.out, selected, language, show),
        }
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        let count = self.entries().count();
        let at = match &mut self.state {
            State::Ready if is_ok => return self.go_on(with),
            State::Ready if touch == Touch::Press(Key::Right) && self.farthest > 1 => {
                self.game = Game::new(self.game.number % self.farthest + 1);
                return Change::Moved;
            }
            State::Ready => return Change::Stay,
            State::Playing => {
                match touch {
                    Touch::Press(key) => _ = self.arrows.press(key),
                    Touch::Release(key) => self.arrows.release(key),
                    _ => {}
                }
                return Change::Stay;
            }
            State::Paused { selected } | State::Out { selected } if !is_ok => {
                *selected = step(*selected, count, touch);
                return Change::Moved;
            }
            State::Paused { selected } | State::Out { selected } => within(*selected, count),
        };
        let number = match self.entries().nth(at) {
            Some(Entry::GoOn) => return self.go_on(with),
            Some(Entry::Next) => self.game.number + 1,
            Some(Entry::Again) => self.game.number,
            Some(Entry::NotSaved(_)) => {
                self.keep(with);
                return NotSaved::tried_again(self.trouble.is_none());
            }
            _ => return Change::Stay,
        };
        self.game = Game::new(number);
        self.go_on(with)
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
        self.stepped = caught_up(self.stepped, PACE, with.now);
        let tilt = Tilt::now(with);
        self.has_tilt = tilt.is_some();
        let ways = Ways { arrows: self.arrows.take(), tilt: tilt.map_or((0, 0), Tilt::ways) };
        if !self.game.step(ways, with.turn == Turn::Portrait) {
            return Change::Progress;
        }
        self.farthest = self.farthest.max(self.game.number + 1);
        self.keep(with);
        self.state = State::Out { selected: 0 };
        Change::Opened
    }

    fn pause(&mut self, _with: &mut With<'_>) {
        if self.is_playing() {
            self.state = State::Paused { selected: 0 };
        }
    }

    fn leave(&mut self, with: &mut With<'_>) {
        if self.trouble.is_some() {
            self.keep(with);
        }
    }

    /// Who tilts the device presses no key.
    fn keeps_light(&self) -> bool {
        self.is_playing()
    }
}

const SEVENTH: Card = Card::In(&[("best.txt", "Filetype: Oxiflipper Air Labyrinth Maze\nVersion: 1\nBest: 7\n")]);
const OK: Step = Step::Press(Key::Ok);
const LEFT: Step = Step::Hold(Key::Left);
const RIGHT: Step = Step::Hold(Key::Right);
const UP: Step = Step::Hold(Key::Up);
const DOWN: Step = Step::Hold(Key::Down);
/// Out of the first maze in landscape and in portrait, where the same keys roll the ball another way. The last one goes
/// to the row that says what was not saved.
const NOT_SAVED: [Step; 37] = [
    OK,
    RIGHT,
    UP,
    UP,
    UP,
    UP,
    UP,
    UP,
    RIGHT,
    DOWN,
    RIGHT,
    DOWN,
    DOWN,
    RIGHT,
    UP,
    LEFT,
    UP,
    UP,
    UP,
    LEFT,
    UP,
    LEFT,
    LEFT,
    LEFT,
    LEFT,
    DOWN,
    DOWN,
    RIGHT,
    RIGHT,
    DOWN,
    LEFT,
    LEFT,
    LEFT,
    UP,
    LEFT,
    LEFT,
    Step::Press(Key::Up),
];
const OUT: &[Step] = NOT_SAVED.split_at(36).0;
