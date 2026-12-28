// SPDX-License-Identifier: GPL-3.0-only

//! Zombiez. They walk to the wall, and the person behind it shoots them. The arrows aim, OK shoots, and a held OK
//! reloads once there are no shots left.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

mod draw;
mod game;
mod icon;
mod words;

use oxiflipper_arcade::{Best, Record, number};
use oxiflipper_design::{
    Action, Canvas, Content, Key, Line, List, Message, Picture, Row, Touch, View, drawing, step, within,
};
use oxiflipper_files::Kind;
use oxiflipper_kit::{
    About, App, AtEnd, Both, Card, Change, Deed, GameOver, Group, Language, License, NotSaved, Origin, Scene, Step,
    Trouble, With,
};

use draw::draw;
use game::{Game, PACE, places};
use words::{WORDS, Words};

pub struct Zombiez {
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
    Paused { selected: usize },
    Over(GameOver),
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
        // The end has said all that there is, beside another game.
        let paused: &[Entry] = match self.state {
            State::Over(_) => &[],
            _ => &[Entry::GoOn, Entry::NewGame, Entry::Zombies, Entry::Best],
        };
        paused.iter().copied().chain(self.trouble.map(Entry::NotSaved))
    }

    fn new_game(&mut self, with: &mut With<'_>) -> Change {
        self.keep(with);
        self.best.count(self.game.points.into());
        self.game = Game::new();
        self.begin(with)
    }

    fn begin(&mut self, with: &mut With<'_>) -> Change {
        with.device.did(Deed::Played);
        self.go_on(with)
    }

    fn go_on(&mut self, with: &With<'_>) -> Change {
        self.game.let_go();
        (self.state, self.stepped) = (State::Playing, with.now);
        Change::Opened
    }

    fn keep(&mut self, with: &mut With<'_>) {
        self.trouble = self.best.keep(with.files, self.game.points.into()).err();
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
            // It takes the place of the one that is there.
            Some(Entry::NewGame) => show(Row::of(Action::press(words.new_game).commits())),
            Some(Entry::Zombies) => show(Row::fact(words.zombies, number(self.game.points.into()).as_str())),
            Some(Entry::Best) => show(Row::fact(words.best, number(self.best.with(self.game.points.into())).as_str())),
            Some(Entry::NotSaved(trouble)) => show(NotSaved::Card(trouble).row(language)),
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
    const ICON: Option<oxiflipper_design::Drawing<'static>> = Some(icon::ICON);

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
            best: Record::open(FILE, with.files),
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
            State::Over(ending) => {
                let rows = self.entries().count();
                match ending.more(rows) {
                    Some(selected) => self.show_list(GameOver::more_title(language), selected, language, show),
                    None => ending.show(words.zombies, rows, self.trouble.map(NotSaved::Card), language, show),
                }
            }
        }
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        let count = self.entries().count();
        let at = match &mut self.state {
            State::Ready if is_ok => return self.begin(with),
            State::Ready => return Change::Stay,
            State::Playing => return self.play(touch),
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
        self.is_playing().then(|| self.stepped.wrapping_add(PACE))
    }

    fn wake(&mut self, with: &mut With<'_>) -> Change {
        // One step, however late it is, so that nobody gets to the wall while the device was busy. Less than a
        // step is made up for, or the game would be slower than it says.
        let due = self.stepped.wrapping_add(PACE);
        self.stepped = if with.now.wrapping_sub(due) < PACE { due } else { with.now };
        let (first, count) = places();
        let is_at_wall = self.game.step(|| first + with.random.below(count) as i32);
        if self.game.is_over {
            self.keep(with);
            self.state = State::Over(self.best.ending(self.game.points.into()));
            return Change::Opened;
        }
        if is_at_wall { Change::Felt } else { Change::Progress }
    }

    fn pause(&mut self, with: &mut With<'_>) {
        if self.is_playing() {
            self.state = State::Paused { selected: 0 };
            self.keep(with);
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

const FILE: Best = Best::Ours(&[Kind { name: "Oxiflipper Zombiez Best", versions: 1..=1, kind: () }]);
const BEST: Card = Card::In(&[("best.txt", "Filetype: Oxiflipper Zombiez Best\nVersion: 1\nBest: 42\n")]);

const OK: Step = Step::Press(Key::Ok);
const UP: Step = Step::Hold(Key::Up);
const DOWN: Step = Step::Hold(Key::Down);
/// Long enough for all the lives, when nobody shoots.
const ALONE: u32 = 100_000;

const GAME: &[Step] = &[OK, OK, DOWN, OK, OK];
const EMPTY: &[Step] = &[OK, OK, OK, UP, OK, OK, DOWN, OK, OK, UP, OK, OK, OK, OK];
const HIT: &[Step] = &[OK, OK, UP, OK, OK, Step::Wait(ALONE)];
