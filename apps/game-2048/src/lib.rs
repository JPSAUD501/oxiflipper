// SPDX-License-Identifier: GPL-3.0-only

//! 2048: all tiles go one way at once, and two that are the same become one.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

mod draw;
mod game;
mod icon;
mod save;
mod words;

use oxiflipper_design::{Action, Canvas, Content, Key, Line, List, Row, Touch, View, step, within};
use oxiflipper_kit::{
    About, App, AtEnd, Both, Card, Change, Deed, GameOver, Group, Language, License, NotSaved, OldFile, Origin, Scene,
    Step, Trouble, With,
};

use draw::{draw, number};
use game::{Game, Way, is_over};
use words::WORDS;

/// How long the last board is there before the end covers it, in milliseconds.
const READ: u32 = 1_000;
/// The card is written once the person stops, and not after each of many quick moves.
const STILL: u32 = 2_000;

pub struct Game2048 {
    game: Game,
    /// The game as the card has it.
    kept: Game,
    /// The place of the tile that came last.
    newest: Option<usize>,
    /// The best that there was to beat. A game that had beaten it when the app opened does not know it, and that is 0.
    before: u32,
    /// What is over the board.
    sheet: Option<Sheet>,
    /// When to save, or when to say that the game is over.
    next: Option<u32>,
    /// Why the card does not have it.
    trouble: Option<Trouble>,
}

enum Sheet {
    Paused { selected: usize },
    Over(GameOver),
}

#[derive(Clone, Copy)]
enum Entry {
    GoOn,
    NewGame,
    Score,
    Best,
    Moves,
    NotSaved(Trouble),
}

impl Game2048 {
    fn keep(&mut self, with: &mut With<'_>) {
        if self.game == self.kept {
            return;
        }
        // The card may have come in after the game began, with a better one.
        if let Some(other) = save::read(with.files) {
            self.game.best = self.game.best.max(other.best);
        }
        self.trouble = save::write(with.files, &self.game).err();
        if self.trouble.is_none() {
            self.kept = self.game.clone();
        }
    }

    fn go(&mut self, way: Way, with: &mut With<'_>) -> Change {
        let Some(newest) = self.game.go(way, with.random) else { return Change::Stay };
        self.newest = Some(newest);
        if self.game.moves == 1 {
            with.device.did(Deed::Played);
        }
        if is_over(&self.game.tiles) {
            self.keep(with);
            self.next = Some(with.now.wrapping_add(READ));
        } else {
            self.next = Some(with.now.wrapping_add(STILL));
        }
        Change::Moved
    }

    fn stop(&mut self, with: &mut With<'_>) -> Change {
        self.next = None;
        self.keep(with);
        self.sheet = Some(if is_over(&self.game.tiles) {
            let Game { score, best, .. } = self.game;
            Sheet::Over(GameOver::scored(score, if best > score { best } else { self.before }))
        } else {
            Sheet::Paused { selected: 0 }
        });
        Change::Opened
    }

    fn new_game(&mut self, with: &mut With<'_>) -> Change {
        let (game, newest) = Game::new(self.game.best, with.random);
        (self.game, self.newest, self.before, self.sheet) = (game, Some(newest), self.game.best, None);
        self.keep(with);
        Change::Opened
    }

    /// The rows of the list. Once it is over, what there is beside another game.
    fn entries(&self) -> impl Iterator<Item = Entry> + use<> {
        let rows: &[Entry] = match self.sheet {
            Some(Sheet::Over(_)) => &[Entry::Moves],
            _ => &[Entry::GoOn, Entry::NewGame, Entry::Score, Entry::Best, Entry::Moves],
        };
        rows.iter().copied().chain(self.trouble.map(Entry::NotSaved))
    }

    fn show_list(&self, title: &str, selected: usize, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        let game = &self.game;
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| match self.entries().nth(at) {
            Some(Entry::GoOn) => show(Row::of(Action::press(words.go_on))),
            Some(Entry::NewGame) => show(Row::of(Action::press(words.new_game).commits())),
            Some(Entry::Score) => show(Row::fact(words.score, number(game.score).as_str())),
            Some(Entry::Best) => show(Row::fact(words.best, number(game.best).as_str())),
            Some(Entry::Moves) => show(Row::fact(words.moves, number(game.moves).as_str())),
            Some(Entry::NotSaved(trouble)) => show(NotSaved::Card(trouble).row(language)),
            None => {}
        };
        let list = List { count: self.entries().count(), selected, row: &row, empty: None };
        show(&View::new(title, Content::List(list)));
    }
}

impl App for Game2048 {
    const ABOUT: About = About {
        id: "game_2048",
        name: Both { english: "2048", portuguese: "2048" },
        purpose: Both {
            english: "Join equal tiles until one of them says 2048",
            portuguese: "Junte peças iguais até uma delas dizer 2048",
        },
        group: Group::Games,
        folder: "game_2048",
        old_folder: None,
        origin: Origin::Follows {
            source: "https://github.com/Next-Flip/Momentum-Apps/tree/dev/2048",
            authors: "Eugene Kirzhanov",
            license: License::Mit,
            notice: include_str!("../NOTICE"),
        },
    };
    const ICON: Option<oxiflipper_design::Drawing<'static>> = Some(icon::ICON);
    const OLD_FILE: Option<OldFile> = Some(OldFile { from: "apps/Games/game_2048.save", to: "game_2048.save" });

    const SCENES: &'static [Scene] = &[
        Scene { name: "as it opens", card: Card::In(&[]), steps: &[] },
        Scene { name: "a move", card: Card::In(&[]), steps: &[LEFT, DOWN] },
        Scene { name: "the largest tiles", card: LARGE_TILES, steps: &[] },
        Scene { name: "paused", card: LARGE_TILES, steps: &[Step::Press(Key::Back)] },
        Scene { name: "over", card: STUCK, steps: &[Step::Wait(READ)] },
        Scene { name: "over, with a new best", card: STUCK_AT_BEST, steps: &[Step::Wait(READ)] },
        Scene {
            name: "without a card",
            card: Card::Out,
            steps: &[LEFT, DOWN, Step::Press(Key::Ok), Step::Press(Key::Up)],
        },
    ];

    fn open(_file: Option<&str>, with: &mut With<'_>) -> Self {
        let (game, newest) = match save::read(with.files) {
            Some(game) => (game, None),
            None => {
                let (game, newest) = Game::new(0, with.random);
                (game, Some(newest))
            }
        };
        let next = is_over(&game.tiles).then_some(with.now.wrapping_add(READ));
        let before = if game.best > game.score { game.best } else { 0 };
        Self { kept: game.clone(), game, newest, before, sheet: None, next, trouble: None }
    }

    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        match &self.sheet {
            Some(Sheet::Paused { selected }) => return self.show_list(words.paused, *selected, language, show),
            Some(Sheet::Over(ending)) => {
                let rows = self.entries().count();
                return match ending.more(rows) {
                    Some(selected) => self.show_list(GameOver::more_title(language), selected, language, show),
                    None => ending.show("2048", rows, self.trouble.map(NotSaved::Card), language, show),
                };
            }
            None => {}
        }
        let title = Line::from_format(format_args!("2048, {}: {}", words.score, self.game.score));
        let picture = |canvas: &mut Canvas<'_>| draw(&self.game, self.newest, words, canvas);
        show(&View::new(title.as_str(), Content::Drawing(&picture)));
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        let count = self.entries().count();
        let at = match &mut self.sheet {
            None => {
                // One press is one move, because a finger that stays there a little longer would lose the game.
                return match touch {
                    Touch::Press(Key::Left) => self.go(Way::Left, with),
                    Touch::Press(Key::Right) => self.go(Way::Right, with),
                    Touch::Press(Key::Up) => self.go(Way::Up, with),
                    Touch::Press(Key::Down) => self.go(Way::Down, with),
                    Touch::Press(Key::Ok) => self.stop(with),
                    _ => Change::Stay,
                };
            }
            Some(Sheet::Paused { selected }) if !is_ok => {
                *selected = step(*selected, count, touch);
                return Change::Moved;
            }
            Some(Sheet::Paused { selected }) => within(*selected, count),
            Some(Sheet::Over(ending)) => match ending.touch(touch, is_ok, count) {
                AtEnd::NewGame => return self.new_game(with),
                AtEnd::Row(at) => at,
                AtEnd::Aside(_) => return Change::Stay,
                AtEnd::Screen(change) => return change,
            },
        };
        match self.entries().nth(at) {
            Some(Entry::GoOn) => {
                self.sheet = None;
                Change::Returned
            }
            Some(Entry::NewGame) => self.new_game(with),
            Some(Entry::NotSaved(_)) => {
                self.keep(with);
                NotSaved::tried_again(self.trouble.is_none())
            }
            _ => Change::Stay,
        }
    }

    /// The first one stops the game, and the next one closes the app.
    fn back(&mut self, with: &mut With<'_>) -> Option<Change> {
        match &mut self.sheet {
            None => Some(self.stop(with)),
            Some(Sheet::Paused { .. }) => None,
            Some(Sheet::Over(ending)) => ending.back(),
        }
    }

    fn wakes(&self) -> Option<u32> {
        self.next
    }

    fn wake(&mut self, with: &mut With<'_>) -> Change {
        if is_over(&self.game.tiles) {
            return self.stop(with);
        }
        self.next = None;
        self.keep(with);
        Change::Stay
    }

    fn pause(&mut self, with: &mut With<'_>) {
        self.keep(with);
    }

    fn leave(&mut self, with: &mut With<'_>) {
        self.keep(with);
    }
}

const LEFT: Step = Step::Press(Key::Left);
const DOWN: Step = Step::Press(Key::Down);

const LARGE_TILES: Card = Card::In(&[(
    "game_2048.save",
    "\0\0\0\0\u{1}\0\u{1}\u{3}\u{4}\u{7}\u{8}\u{9}\u{a}\u{b}\u{c}\u{d}\u{e}\u{5}\u{f}\u{10}\u{11}\0\0\0\
     \u{40}\u{42}\u{f}\0\u{15}\u{23}\0\0\0\0\0\0\u{4}\u{42}\u{1e}\0",
)]);
const STUCK: Card = Card::In(&[(
    "game_2048.save",
    "\0\0\0\0\u{1}\u{1}\u{2}\u{1}\u{2}\u{2}\u{5}\u{8}\u{3}\u{1}\u{7}\u{2}\u{6}\u{2}\u{1}\u{4}\u{1}\0\0\0\
     \u{34}\u{12}\0\0\u{45}\u{1}\0\0\0\0\0\0\u{4}\u{42}\0\0",
)]);
const STUCK_AT_BEST: Card = Card::In(&[(
    "game_2048.save",
    "\0\0\0\0\u{1}\u{1}\u{2}\u{1}\u{2}\u{2}\u{5}\u{8}\u{3}\u{1}\u{7}\u{2}\u{6}\u{2}\u{1}\u{4}\u{1}\0\0\0\
     \u{34}\u{12}\0\0\u{45}\u{1}\0\0\0\0\0\0\u{34}\u{12}\0\0",
)]);
