// SPDX-License-Identifier: GPL-3.0-only

//! 2048: all tiles go one way at once, and two that are the same become one.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

mod draw;
mod game;
mod icon;
mod save;
mod words;

use oxiflipper_design::{Action, Canvas, Content, Key, Line, List, Row, Touch, View, step};
use oxiflipper_kit::{
    About, App, Both, Card, Change, Deed, Fault, Group, Language, License, OldFile, Origin, Scene, Step, Trouble, With,
};

use draw::{draw, number};
use game::{Game, Way, is_over};
use words::WORDS;

/// How long the last board is there before the list covers it, in milliseconds.
const READ: u32 = 1_000;
/// The card is written once the person stops, and not after each of many quick moves.
const STILL: u32 = 2_000;

pub struct Game2048 {
    game: Game,
    /// The game as the card has it.
    kept: Game,
    /// The place of the tile that came last.
    newest: Option<usize>,
    /// The list is over the board, with this row selected.
    menu: Option<usize>,
    /// When to save, or when to say that the game is over.
    next: Option<u32>,
    /// Why the card does not have it.
    trouble: Option<Trouble>,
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

    fn open_menu(&mut self, with: &mut With<'_>) -> Change {
        self.next = None;
        self.keep(with);
        self.menu = Some(0);
        Change::Opened
    }

    /// The rows of the list.
    fn entries(&self) -> impl Iterator<Item = Entry> + use<> {
        let go_on = (!is_over(&self.game.tiles)).then_some(Entry::GoOn);
        go_on
            .into_iter()
            .chain([Entry::NewGame, Entry::Score, Entry::Best, Entry::Moves])
            .chain(self.trouble.map(Entry::NotSaved))
    }

    fn touch_menu(&mut self, at: usize, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        match self.entries().nth(at) {
            Some(Entry::GoOn) if is_ok => {
                self.menu = None;
                Change::Returned
            }
            Some(Entry::NewGame) if is_ok => {
                let (game, newest) = Game::new(self.game.best, with.random);
                (self.game, self.newest, self.menu) = (game, Some(newest), None);
                self.keep(with);
                Change::Opened
            }
            _ => {
                self.menu = Some(step(at, self.entries().count(), touch));
                Change::Moved
            }
        }
    }

    fn show_menu(&self, selected: usize, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        let game = &self.game;
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| match self.entries().nth(at) {
            Some(Entry::GoOn) => show(Row::of(Action::press(words.go_on))),
            Some(Entry::NewGame) => show(Row::of(Action::press(words.new_game).commits())),
            Some(Entry::Score) => show(Row::fact(words.score, number(game.score).as_str())),
            Some(Entry::Best) => show(Row::fact(words.best, number(game.best).as_str())),
            Some(Entry::Moves) => show(Row::fact(words.moves, number(game.moves).as_str())),
            Some(Entry::NotSaved(trouble)) => {
                show(Row::fact(words.not_saved, Fault::Card(trouble).message(language).heading));
            }
            None => {}
        };
        let title = match is_over(&game.tiles) {
            false => words.paused,
            true if game.score == game.best => words.new_best,
            true => words.over,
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
        Self { kept: game.clone(), game, newest, menu: None, next, trouble: None }
    }

    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        if let Some(selected) = self.menu {
            return self.show_menu(selected, language, show);
        }
        let words = WORDS.of(language);
        let title = Line::from_format(format_args!("2048, {}: {}", words.score, self.game.score));
        let picture = |canvas: &mut Canvas<'_>| draw(&self.game, self.newest, words, canvas);
        show(&View::new(title.as_str(), Content::Drawing(&picture)));
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        if let Some(at) = self.menu {
            return self.touch_menu(at, touch, is_ok, with);
        }
        // One press is one move, because a finger that stays there a little longer would lose the game.
        match touch {
            Touch::Press(Key::Left) => self.go(Way::Left, with),
            Touch::Press(Key::Right) => self.go(Way::Right, with),
            Touch::Press(Key::Up) => self.go(Way::Up, with),
            Touch::Press(Key::Down) => self.go(Way::Down, with),
            Touch::Press(Key::Ok) => self.open_menu(with),
            _ => Change::Stay,
        }
    }

    /// The first one opens the list, and the next one closes the app.
    fn back(&mut self, with: &mut With<'_>) -> Option<Change> {
        self.menu.is_none().then(|| self.open_menu(with))
    }

    fn wakes(&self) -> Option<u32> {
        self.next
    }

    fn wake(&mut self, with: &mut With<'_>) -> Change {
        if is_over(&self.game.tiles) {
            return self.open_menu(with);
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
