// SPDX-License-Identifier: GPL-3.0-only

//! Roots of Life. The arrows move a piece of root, and OK plants it where it fits or swaps it where it does not.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

mod draw;
mod files;
mod game;
mod icon;
mod words;

use oxiflipper_design::{
    Action, Canvas, Content, Key, Line, List, Page, Row, Scroll, Signal, Touch, Turn, View, step, within,
};
use oxiflipper_kit::{
    About, App, AtEnd, Both, Card, Change, GameOver, Group, Language, License, NotSaved, Origin, Scene, Seen, Step,
    Trouble, With,
};

use draw::{draw, number};
use files::{keep_best, open_game, read_best, save_game};
use game::{Done, Field, Game};
use words::{WORDS, Words};

pub struct RootsOfLife {
    game: Game,
    /// The game that the card had.
    seen: Seen,
    state: State,
    /// The best score of any game, as far as this app knows.
    best: u32,
    /// Why the best is not on the card.
    trouble: Option<Trouble>,
}

enum State {
    Playing,
    /// It is over, and the person looks at what has grown.
    Grown(GameOver),
    Stopped(Menu),
    Reading(Menu, Scroll),
}

#[derive(Clone, Copy)]
enum Menu {
    Paused { selected: usize },
    Over(GameOver),
}

#[derive(Clone, Copy)]
enum Entry {
    GoOn,
    NewGame,
    Score,
    Best,
    HowToPlay,
    NotSaved(Trouble),
}

/// The one that all of fits on the display.
const fn field(turn: Turn) -> Field {
    match turn {
        Turn::Landscape | Turn::LeftHanded => Field::Wide,
        Turn::Portrait => Field::Tall,
    }
}

impl RootsOfLife {
    /// The rows of the list, when it is not playing. Once it is over, what there is beside another game.
    fn entries(&self, menu: Menu) -> impl Iterator<Item = Entry> + use<> {
        let rows: &[Entry] = match menu {
            Menu::Paused { .. } => &[Entry::GoOn, Entry::NewGame, Entry::Score, Entry::Best, Entry::HowToPlay],
            Menu::Over(_) => &[Entry::HowToPlay],
        };
        rows.iter().copied().chain(self.trouble.map(Entry::NotSaved))
    }

    fn open(&mut self, menu: Menu) -> Change {
        self.state = State::Stopped(menu);
        Change::Opened
    }

    fn new_game(&mut self, with: &mut With<'_>) -> Change {
        self.keep(with);
        self.game = Game::new(field(with.turn), with.random);
        self.state = State::Playing;
        Change::Opened
    }

    fn keep(&mut self, with: &mut With<'_>) {
        let score = self.game.score();
        // What the card did not take before is tried again.
        if score > self.best || self.trouble.is_some() {
            self.best = self.best.max(score);
            match keep_best(with.files, self.best) {
                Ok(best) => (self.best, self.trouble) = (best, None),
                Err(trouble) => self.trouble = Some(trouble),
            }
        }
    }

    fn press(&mut self, with: &mut With<'_>) -> Change {
        match self.game.press(with.random) {
            Done::Grown { has_drunk: true } => Change::Says(Signal::Done),
            Done::Grown { has_drunk: false } | Done::Swapped => Change::Felt,
            Done::Over => {
                let before = self.best;
                self.keep(with);
                // One that stays is an old game to go on with, and nothing worse.
                _ = self.seen.delete(with.files);
                // The card that is in now may have more than the one from before.
                let score = self.game.score();
                let ending = GameOver::scored(score, if self.best > score { self.best } else { before });
                self.state = State::Grown(ending);
                Change::Says(if ending.is_record() { Signal::Done } else { Signal::Failed })
            }
        }
    }

    fn show_menu(&self, menu: Menu, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        let score = self.game.score();
        let count = self.entries(menu).count();
        let (title, selected) = match menu {
            Menu::Paused { selected } => (words.paused, selected),
            Menu::Over(ending) => match ending.more(count) {
                Some(selected) => (GameOver::more_title(language), selected),
                None => return ending.show("Roots of Life", count, self.trouble.map(NotSaved::Card), language, show),
            },
        };
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| match self.entries(menu).nth(at) {
            Some(Entry::GoOn) => show(Row::of(Action::press(words.go_on))),
            Some(Entry::NewGame) => show(Row::of(Action::press(words.new_game).commits())),
            Some(Entry::Score) => show(Row::fact(words.score, number(score).as_str())),
            Some(Entry::Best) => show(Row::fact(words.best, number(self.best.max(score)).as_str())),
            Some(Entry::HowToPlay) => show(Row::of(Action::press(words.how_to_play))),
            Some(Entry::NotSaved(trouble)) => show(NotSaved::Card(trouble).row(language)),
            None => {}
        };
        let list = List { count, selected, row: &row, empty: None };
        show(&View::new(title, Content::List(list)));
    }

    /// What is on the screen, for whoever does not see the picture.
    fn title(&self, words: &Words) -> Line {
        Line::from_format(format_args!("Roots of Life, {}: {}", words.score, self.game.score()))
    }
}

impl App for RootsOfLife {
    const ABOUT: About = About {
        id: "roots_of_life",
        name: Both { english: "Roots of Life", portuguese: "Roots of Life" },
        purpose: Both { english: "Grow a root, piece by piece", portuguese: "Faça uma raiz crescer, peça por peça" },
        group: Group::Games,
        folder: "roots_of_life",
        old_folder: None,
        origin: Origin::Follows {
            source: "https://github.com/Next-Flip/Momentum-Apps/tree/dev/rootoflife",
            authors: "Xorboo",
            license: License::Mit,
            notice: include_str!("../NOTICE"),
        },
    };
    const ICON: Option<oxiflipper_design::Drawing<'static>> = Some(icon::ICON);

    const SCENES: &'static [Scene] = &[
        Scene { name: "as it opens", card: Card::In(&[]), steps: &[] },
        Scene { name: "over the root, where it does not fit", card: Card::In(&[]), steps: &[UP, UP] },
        Scene { name: "a game that goes on", card: GAME, steps: &[] },
        Scene { name: "paused", card: GAME, steps: &[Step::Press(Key::Back)] },
        Scene {
            name: "how to play",
            card: GAME,
            steps: &[Step::Press(Key::Back), Step::Press(Key::Up), Step::Press(Key::Ok)],
        },
        Scene { name: "the last swap is gone", card: GAME, steps: &[CORNER, CORNER, CORNER, OK] },
        Scene { name: "what has grown", card: GAME, steps: &[CORNER, CORNER, CORNER, OK, OK] },
        Scene { name: "over", card: GAME, steps: &[CORNER, CORNER, CORNER, OK, OK, OK] },
        Scene {
            name: "what else there is then",
            card: GAME,
            steps: &[CORNER, CORNER, CORNER, OK, OK, OK, Step::Press(Key::Down)],
        },
    ];

    fn open(_file: Option<&str>, with: &mut With<'_>) -> Self {
        let (game, seen) = open_game(with.files);
        Self {
            game: game.unwrap_or_else(|| Game::new(field(with.turn), with.random)),
            seen,
            state: State::Playing,
            // With no card there is still a game. It is only said when there is something to keep.
            best: read_best(with.files).unwrap_or(0),
            trouble: None,
        }
    }

    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        let is_over = match &self.state {
            State::Playing => false,
            State::Grown(_) => true,
            State::Stopped(menu) => return self.show_menu(*menu, language, show),
            State::Reading(_, scroll) => {
                let page = Page::new(words.rules, scroll);
                return show(&View::new(words.how_to_play, Content::Page(page)));
            }
        };
        let picture = |canvas: &mut Canvas<'_>| draw(&self.game, is_over, words, canvas);
        show(&View::new(self.title(words).as_str(), Content::Drawing(&picture)));
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        let mut menu = match &mut self.state {
            State::Playing => {
                return match touch {
                    // One that stays down would throw all the swaps away.
                    Touch::Press(Key::Ok) => self.press(with),
                    Touch::Press(key) | Touch::Repeat(key) if self.game.go(key) => Change::Progress,
                    _ => Change::Stay,
                };
            }
            State::Grown(ending) => {
                let end = Menu::Over(*ending);
                return if matches!(touch, Touch::Press(_)) { self.open(end) } else { Change::Stay };
            }
            State::Reading(_, scroll) => {
                scroll.touch(touch);
                return Change::Stay;
            }
            State::Stopped(menu) => *menu,
        };
        let count = self.entries(menu).count();
        let at = match &mut menu {
            Menu::Paused { selected } if !is_ok => {
                *selected = step(*selected, count, touch);
                self.state = State::Stopped(menu);
                return Change::Moved;
            }
            Menu::Paused { selected } => within(*selected, count),
            Menu::Over(ending) => {
                let end = ending.touch(touch, is_ok, count);
                self.state = State::Stopped(menu);
                match end {
                    AtEnd::NewGame => return self.new_game(with),
                    AtEnd::Row(at) => at,
                    AtEnd::Aside(_) => return Change::Stay,
                    AtEnd::Screen(change) => return change,
                }
            }
        };
        match self.entries(menu).nth(at) {
            Some(Entry::GoOn) => {
                self.state = State::Playing;
                Change::Opened
            }
            Some(Entry::NewGame) => self.new_game(with),
            Some(Entry::NotSaved(_)) => {
                self.keep(with);
                NotSaved::tried_again(self.trouble.is_none())
            }
            Some(Entry::HowToPlay) => {
                self.state = State::Reading(menu, Scroll::default());
                Change::Opened
            }
            _ => Change::Stay,
        }
    }

    /// Also at its end, so that the key that ended it is not one that goes on from there.
    fn is_playing(&self) -> bool {
        matches!(self.state, State::Playing | State::Grown(_))
    }

    /// The first one stops the game, and the next one closes the app.
    fn back(&mut self, _with: &mut With<'_>) -> Option<Change> {
        match &mut self.state {
            State::Playing => Some(self.open(Menu::Paused { selected: 0 })),
            State::Grown(ending) => {
                let end = Menu::Over(*ending);
                Some(self.open(end))
            }
            State::Reading(menu, _) => {
                self.state = State::Stopped(*menu);
                Some(Change::Returned)
            }
            State::Stopped(Menu::Over(ending)) => ending.back(),
            State::Stopped(Menu::Paused { .. }) => None,
        }
    }

    fn pause(&mut self, _with: &mut With<'_>) {
        match self.state {
            State::Playing => _ = self.open(Menu::Paused { selected: 0 }),
            State::Grown(ending) => _ = self.open(Menu::Over(ending)),
            State::Stopped(_) | State::Reading(..) => {}
        }
    }

    /// A game that is not over is there again the next time.
    fn leave(&mut self, with: &mut With<'_>) {
        self.keep(with);
        let is_over = match &self.state {
            State::Playing => false,
            State::Grown(_) => true,
            State::Stopped(menu) | State::Reading(menu, _) => matches!(menu, Menu::Over(_)),
        };
        if !is_over {
            // There is nobody left to tell when the card does not take it.
            _ = save_game(with.files, &mut self.seen, &self.game);
        }
    }
}

const UP: Step = Step::Press(Key::Up);
const OK: Step = Step::Press(Key::Ok);
/// Far from the root, where nothing fits.
const CORNER: Step = Step::Hold(Key::Left);

const GAME: Card = Card::In(&[
    ("best.txt", "Filetype: Oxiflipper Roots of Life Best\nVersion: 1\nScore: 2770\n"),
    ("game.txt", include_str!("../tests/game.txt")),
]);
