// SPDX-License-Identifier: GPL-3.0-only

//! Tic Tac Toe for two people, who hand the device to each other.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

mod draw;
mod game;
mod icon;
mod save;
mod words;

use oxiflipper_design::{Action, Canvas, Content, Key, Line, List, Row, Touch, View, step, within};
use oxiflipper_kit::{
    About, App, Both, Card, Change, Deed, Group, Language, License, NotSaved, Origin, Scene, Seen, Step, With,
};

use draw::{Side, draw};
use game::{End, Game, Mark, SIDE};
use words::{WORDS, Words};

/// How long the end of a round is there before OK begins the next, in milliseconds.
const READ: u32 = 700;
/// Where the cursor is in a new round.
const CENTER: u8 = 4;

pub struct TicTacToe {
    game: Game,
    /// The game as the card has it.
    kept: Game,
    seen: Seen,
    cursor: u8,
    /// Until when the end of a round only is there to be seen.
    ended: Option<u32>,
    /// The list is over the board, with this row selected.
    menu: Option<usize>,
    /// Why the card does not have it.
    trouble: Option<NotSaved>,
}

#[derive(Clone, Copy)]
enum Entry {
    GoOn,
    NewGame,
    Won(Mark),
    NotSaved(NotSaved),
}

impl TicTacToe {
    fn keep(&mut self, with: &mut With<'_>) {
        if self.game != self.kept {
            self.trouble = save::write(with.files, &mut self.seen, &self.game).err();
            if self.trouble.is_none() {
                self.kept = self.game.clone();
            }
        }
    }

    fn take(&mut self, with: &mut With<'_>) -> Change {
        if self.game.end().is_some() {
            if self.ended.is_some() {
                return Change::Stay;
            }
            self.game.next_round();
            self.cursor = CENTER;
        } else if self.game.is_free(self.cursor) {
            if self.game.board.iter().all(Option::is_none) {
                with.device.did(Deed::Played);
            }
            self.game.take(self.cursor);
            self.ended = self.game.end().map(|_| with.now.wrapping_add(READ));
        } else {
            return Change::Stay;
        }
        self.keep(with);
        Change::Moved
    }

    fn move_cursor(&mut self, key: Key) -> Change {
        let before = self.cursor;
        let (column, row) = (before / SIDE, before % SIDE);
        self.cursor = match key {
            Key::Left if column > 0 => before - SIDE,
            Key::Right if column + 1 < SIDE => before + SIDE,
            Key::Up if row > 0 => before - 1,
            Key::Down if row + 1 < SIDE => before + 1,
            _ => return Change::Stay,
        };
        Change::Moved
    }

    /// The rows of the list.
    fn entries(&self) -> impl Iterator<Item = Entry> + use<> {
        [Entry::GoOn, Entry::NewGame, Entry::Won(Mark::X), Entry::Won(Mark::O)]
            .into_iter()
            .chain(self.trouble.map(Entry::NotSaved))
    }

    fn touch_menu(&mut self, at: usize, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        let count = self.entries().count();
        match self.entries().nth(within(at, count)) {
            Some(Entry::GoOn) if is_ok => {
                self.menu = None;
                Change::Returned
            }
            Some(Entry::NewGame) if is_ok => {
                (self.game, self.cursor, self.ended, self.menu) = (Game::new(), CENTER, None, None);
                self.keep(with);
                Change::Opened
            }
            Some(Entry::NotSaved(_)) if is_ok => {
                self.keep(with);
                NotSaved::tried_again(self.trouble.is_none())
            }
            _ => {
                self.menu = Some(step(at, count, touch));
                Change::Moved
            }
        }
    }

    /// Whose turn it is, or how the round ended.
    fn said<'a>(&self, words: &'a Words) -> &'a str {
        match (self.game.end(), self.game.turn) {
            (None, Mark::X) => words.x_plays,
            (None, Mark::O) => words.o_plays,
            (Some(End::Won(Mark::X, _)), _) => words.x_won,
            (Some(End::Won(Mark::O, _)), _) => words.o_won,
            (Some(End::Drawn), _) => words.drawn,
        }
    }

    fn side<'a>(&self, words: &'a Words) -> Side<'a> {
        let ok = if self.game.end().is_some() {
            self.ended.is_none().then_some(words.again)
        } else {
            self.game.is_free(self.cursor).then_some(words.take)
        };
        Side { state: self.said(words), ok }
    }

    fn show_menu(&self, selected: usize, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| match self.entries().nth(at) {
            Some(Entry::GoOn) => show(Row::of(Action::press(words.go_on))),
            Some(Entry::NewGame) => show(Row::of(Action::press(words.new_game).commits())),
            Some(Entry::Won(mark)) => {
                let won = match mark {
                    Mark::X => self.game.x,
                    Mark::O => self.game.o,
                };
                show(Row::fact(save::name(mark), Line::from_format(format_args!("{won}")).as_str()));
            }
            Some(Entry::NotSaved(trouble)) => show(trouble.row(language)),
            None => {}
        };
        let list = List { count: self.entries().count(), selected, row: &row, empty: None };
        show(&View::new(words.paused, Content::List(list)));
    }
}

impl App for TicTacToe {
    const ABOUT: About = About {
        id: "tictactoe",
        name: Both { english: WORDS.english.name, portuguese: WORDS.portuguese.name },
        purpose: Both {
            english: "Three in a row, for two people with one Flipper",
            portuguese: "Três em linha, para duas pessoas com um Flipper",
        },
        group: Group::Games,
        folder: "tictactoe",
        old_folder: None,
        origin: Origin::Follows {
            source: "https://github.com/Next-Flip/Momentum-Apps/tree/dev/tictactoe",
            authors: "@xMasterX and @gotnull",
            license: License::Gpl3,
            notice: include_str!("../NOTICE"),
        },
    };
    const ICON: Option<oxiflipper_design::Drawing<'static>> = Some(icon::ICON);

    const SCENES: &'static [Scene] = &[
        Scene { name: "as it opens", card: Card::In(&[]), steps: &[] },
        Scene { name: "in a round", card: HALF_WAY, steps: &[UP] },
        Scene { name: "X won", card: HALF_WAY, steps: &[UP, LEFT, OK] },
        Scene { name: "a draw", card: FULL, steps: &[] },
        Scene { name: "paused", card: HALF_WAY, steps: &[BACK] },
        Scene { name: "without a card", card: Card::Out, steps: &[OK, BACK, UP] },
    ];

    fn open(_file: Option<&str>, with: &mut With<'_>) -> Self {
        let (game, seen) = save::open(with.files);
        let game = game.unwrap_or(Game::new());
        Self { kept: game.clone(), game, seen, cursor: CENTER, ended: None, menu: None, trouble: None }
    }

    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        if let Some(selected) = self.menu {
            return self.show_menu(selected, language, show);
        }
        let (x, o) = (self.game.x, self.game.o);
        let title = Line::from_format(format_args!("{}, X: {x}, O: {o}, {}", words.name, self.said(words)));
        let picture = |canvas: &mut Canvas<'_>| draw(&self.game, self.cursor, &self.side(words), canvas);
        show(&View::new(title.as_str(), Content::Drawing(&picture)));
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        if let Some(at) = self.menu {
            return self.touch_menu(at, touch, is_ok, with);
        }
        match touch {
            Touch::Press(Key::Ok) => self.take(with),
            Touch::Press(key) | Touch::Repeat(key) if self.game.end().is_none() => self.move_cursor(key),
            _ => Change::Stay,
        }
    }

    /// The first one opens the list, and the next one closes the app.
    fn back(&mut self, _with: &mut With<'_>) -> Option<Change> {
        self.menu.is_none().then(|| {
            self.menu = Some(0);
            Change::Opened
        })
    }

    fn wakes(&self) -> Option<u32> {
        self.ended.filter(|_| self.menu.is_none())
    }

    fn wake(&mut self, _with: &mut With<'_>) -> Change {
        self.ended = None;
        Change::Keys
    }

    fn leave(&mut self, with: &mut With<'_>) {
        self.keep(with);
    }
}

const UP: Step = Step::Press(Key::Up);
const LEFT: Step = Step::Press(Key::Left);
const OK: Step = Step::Press(Key::Ok);
const BACK: Step = Step::Press(Key::Back);

const HALF_WAY: Card =
    Card::In(&[("game.txt", "Filetype: Oxiflipper Tic Tac Toe\nVersion: 1\nBoard: .OX.XOO.X\nTurn: X\nX: 4\nO: 12\n")]);
const FULL: Card =
    Card::In(&[("game.txt", "Filetype: Oxiflipper Tic Tac Toe\nVersion: 1\nBoard: XOXXOOOXX\nTurn: X\nX: 4\nO: 12\n")]);
