// SPDX-License-Identifier: GPL-3.0-only

//! Reversi against the Flipper. Who takes a square turns over what is between it and another one of theirs.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

mod draw;
mod game;
mod icon;
mod mind;
mod save;
mod words;

use oxiflipper_design::{Action, Canvas, Content, Detail, Key, Line, List, Row, Touch, View, step, within};
use oxiflipper_kit::{
    About, App, Both, Card, Change, Group, Language, License, NotSaved, OldFile, Origin, Scene, Seen, Step, With,
};

use draw::{Side, draw};
use game::{Game, SIDE};
use mind::{Level, Mind};
use words::{WORDS, Words};

/// How long the person sees what they did before the Flipper answers, in milliseconds.
const ANSWER: u32 = 700;
/// How long the end is there before OK begins another game, for who was still playing.
const READ: u32 = 700;

pub struct Reversi {
    game: Game,
    /// The game as the card has it.
    kept: Game,
    seen: Seen,
    level: Level,
    kept_level: Level,
    state: State,
    /// When a square was last taken.
    moved: u32,
    /// The one that the Flipper took last.
    taken: Option<u8>,
    passed: Option<Passed>,
    /// The list is over the board, with this row selected.
    menu: Option<usize>,
    /// Why the card does not have it.
    trouble: Option<NotSaved>,
}

/// What the game waits for.
#[expect(clippy::large_enum_variant, reason = "there is no heap, and a game has one")]
enum State {
    Person,
    Thinking(Mind),
    /// The Flipper knows which square it takes.
    Chosen(u8),
    Over {
        is_ready: bool,
    },
}

/// Who had the turn and nothing to take.
#[derive(Clone, Copy)]
enum Passed {
    Person,
    Flipper,
}

#[derive(Clone, Copy)]
enum Entry {
    GoOn,
    NewGame,
    Level,
    NotSaved(NotSaved),
}

impl Reversi {
    fn begin(&mut self, game: Game, now: u32) {
        (self.game, self.taken, self.passed) = (game, None, None);
        self.go_on(now);
    }

    /// Waits for whoever has the turn. What was thought before is thought again.
    fn go_on(&mut self, now: u32) {
        self.moved = now;
        self.state = if self.game.board.is_over() {
            State::Over { is_ready: false }
        } else if self.game.is_persons_turn() {
            State::Person
        } else {
            State::Thinking(Mind::new(self.game.board, self.game.turn, self.level))
        };
    }

    fn take(&mut self, square: u8, with: &mut With<'_>) {
        let is_persons = self.game.is_persons_turn();
        let is_passed = self.game.take(square);
        self.taken = (!is_persons).then_some(square);
        // It is there until the person takes the next one.
        self.passed = match (is_persons, is_passed) {
            (true, true) => Some(Passed::Flipper),
            (true, false) => None,
            (false, true) => Some(Passed::Person),
            (false, false) => self.passed,
        };
        self.go_on(with.now);
        self.keep(with);
    }

    /// Writes what the card does not have yet.
    fn keep(&mut self, with: &mut With<'_>) {
        self.trouble = None;
        if self.game != self.kept {
            match save::write(with.files, &mut self.seen, &self.game) {
                Ok(()) => self.kept = self.game.clone(),
                Err(trouble) => self.trouble = Some(trouble),
            }
        }
        if self.level != self.kept_level {
            match save::write_level(with.files, self.level) {
                Ok(()) => self.kept_level = self.level,
                Err(trouble) => self.trouble = Some(trouble.into()),
            }
        }
    }

    fn new_game(&mut self, with: &mut With<'_>) -> Change {
        self.menu = None;
        self.begin(Game::new(), with.now);
        self.keep(with);
        Change::Opened
    }

    fn change_level(&mut self, with: &mut With<'_>) -> Change {
        self.level = match self.level {
            Level::Easy => Level::Hard,
            Level::Hard => Level::Easy,
        };
        self.keep(with);
        Change::Moved
    }

    /// The rows of the list.
    fn entries(&self) -> impl Iterator<Item = Entry> + use<> {
        let go_on = (!matches!(self.state, State::Over { .. })).then_some(Entry::GoOn);
        go_on.into_iter().chain([Entry::NewGame, Entry::Level]).chain(self.trouble.map(Entry::NotSaved))
    }

    fn touch_menu(&mut self, at: usize, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        let count = self.entries().count();
        match self.entries().nth(within(at, count)) {
            Some(Entry::Level) if is_ok || matches!(touch, Touch::Press(Key::Left | Key::Right)) => {
                self.change_level(with)
            }
            Some(Entry::GoOn) if is_ok => {
                self.menu = None;
                self.go_on(with.now);
                Change::Returned
            }
            Some(Entry::NewGame) if is_ok => self.new_game(with),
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

    fn move_cursor(&mut self, touch: Touch) -> Change {
        let (key, goes_round) = match touch {
            Touch::Press(key) => (key, true),
            Touch::Repeat(key) => (key, false),
            _ => return Change::Stay,
        };
        let before = self.game.cursor;
        let (column, row) = (before / SIDE, before % SIDE);
        let less = |place: u8| {
            if place > 0 {
                place - 1
            } else if goes_round {
                SIDE - 1
            } else {
                0
            }
        };
        let more = |place: u8| {
            if place + 1 < SIDE {
                place + 1
            } else if goes_round {
                0
            } else {
                place
            }
        };
        let (column, row) = match key {
            Key::Left => (less(column), row),
            Key::Right => (more(column), row),
            Key::Up => (column, less(row)),
            Key::Down => (column, more(row)),
            Key::Ok | Key::Back => (column, row),
        };
        self.game.cursor = column * SIDE + row;
        if self.game.cursor == before { Change::Stay } else { Change::Moved }
    }

    /// Whose turn it is, or how the game ended.
    fn said<'a>(&self, words: &'a Words) -> &'a str {
        match self.state {
            State::Person => words.your_turn,
            State::Thinking(_) | State::Chosen(_) => words.thinking,
            State::Over { .. } => {
                let (person, flipper) = (self.game.person, self.game.person.other());
                match self.game.board.count(person).cmp(&self.game.board.count(flipper)) {
                    core::cmp::Ordering::Greater => words.won,
                    core::cmp::Ordering::Less => words.lost,
                    core::cmp::Ordering::Equal => words.drawn,
                }
            }
        }
    }

    fn side<'a>(&self, words: &'a Words) -> Side<'a> {
        let is_over = matches!(self.state, State::Over { .. });
        let note = match self.passed {
            Some(_) if is_over => "",
            Some(Passed::Person) => words.you_passed,
            Some(Passed::Flipper) => words.flipper_passed,
            None => "",
        };
        let ok = match self.state {
            State::Over { is_ready: true } => Some(words.new_game),
            State::Person if self.game.is_allowed(self.game.cursor) => Some(words.take),
            _ => None,
        };
        Side { you: words.you, flipper: words.flipper, note, state: self.said(words), is_over, ok }
    }

    /// What is on the screen, for whoever does not see the picture.
    fn title(&self, words: &Words) -> Line {
        let count = |color| self.game.board.count(color);
        let (you, flipper) = (count(self.game.person), count(self.game.person.other()));
        Line::from_format(format_args!(
            "Reversi, {}: {you}, {}: {flipper}, {}",
            words.you,
            words.flipper,
            self.said(words)
        ))
    }

    fn show_menu(&self, selected: usize, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| match self.entries().nth(at) {
            Some(Entry::GoOn) => show(Row::of(Action::press(words.go_on))),
            Some(Entry::NewGame) => show(Row::of(Action::press(words.new_game).commits())),
            Some(Entry::Level) => {
                let level = match self.level {
                    Level::Easy => words.easy,
                    Level::Hard => words.hard,
                };
                show(Row::new(words.level, Action::press(words.change)).detail(Detail::Choice(level.into())));
            }
            Some(Entry::NotSaved(trouble)) => show(trouble.row(language)),
            None => {}
        };
        let title = if matches!(self.state, State::Over { .. }) { words.over } else { words.paused };
        let list = List { count: self.entries().count(), selected, row: &row, empty: None };
        show(&View::new(title, Content::List(list)));
    }
}

impl App for Reversi {
    const ABOUT: About = About {
        id: "reversi",
        name: Both { english: "Reversi", portuguese: "Reversi" },
        purpose: Both {
            english: "Turn the discs of the Flipper over to yours",
            portuguese: "Vire as peças do Flipper para o seu lado",
        },
        group: Group::Games,
        folder: "reversi",
        old_folder: None,
        origin: Origin::Follows {
            source: "https://github.com/Next-Flip/Momentum-Apps/tree/dev/reversi",
            authors: "Dmitry Matyukhin",
            license: License::Mit,
            notice: include_str!("../NOTICE"),
        },
    };
    const ICON: Option<oxiflipper_design::Drawing<'static>> = Some(icon::ICON);
    const OLD_FILE: Option<OldFile> = Some(OldFile { from: "apps/Games/game_reversi.save", to: "reversi.save" });

    const SCENES: &'static [Scene] = &[
        Scene { name: "as it opens", card: Card::In(&[]), steps: &[] },
        Scene { name: "it thinks", card: Card::In(&[]), steps: &[PAUSE, DOWN, DOWN, OK, UP, UP, OK, OK] },
        Scene { name: "it took one", card: Card::In(&[]), steps: &[OK, Step::Wait(ANSWERED)] },
        Scene { name: "you passed", card: Card::In(&[]), steps: &moves::<8, 45>([29, 13, 25, 18, 9, 44, 11, 8]) },
        Scene { name: "you lost", card: Card::In(&[]), steps: &moves::<6, 40>([20, 29, 12, 13, 37, 10]) },
        Scene { name: "paused", card: Card::In(&[]), steps: &[PAUSE, DOWN, DOWN] },
        Scene { name: "without a card", card: Card::Out, steps: &[OK, Step::Press(Key::Back), UP] },
    ];

    fn open(_file: Option<&str>, with: &mut With<'_>) -> Self {
        let (game, seen) = save::open(with.files);
        let (game, level) = (game.unwrap_or_else(Game::new), save::read_level(with.files));
        let mut app = Self {
            kept: game.clone(),
            seen,
            level,
            kept_level: level,
            state: State::Person,
            moved: with.now,
            taken: None,
            passed: None,
            menu: None,
            trouble: None,
            game,
        };
        app.game.settle();
        app.go_on(with.now);
        app
    }

    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        if let Some(selected) = self.menu {
            return self.show_menu(selected, language, show);
        }
        let picture = |canvas: &mut Canvas<'_>| draw(&self.game, self.taken, &self.side(words), canvas);
        show(&View::new(self.title(words).as_str(), Content::Drawing(&picture)));
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        if let Some(at) = self.menu {
            return self.touch_menu(at, touch, is_ok, with);
        }
        match (touch, &self.state) {
            (Touch::Hold(Key::Ok), _) => {
                self.menu = Some(0);
                Change::Opened
            }
            (Touch::Press(Key::Ok), State::Over { is_ready: true }) => self.new_game(with),
            (Touch::Press(Key::Ok), State::Person) if self.game.is_allowed(self.game.cursor) => {
                self.take(self.game.cursor, with);
                Change::Moved
            }
            (_, State::Over { .. }) => Change::Stay,
            _ => self.move_cursor(touch),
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
        if self.menu.is_some() {
            return None;
        }
        match self.state {
            State::Thinking(_) => Some(self.moved),
            State::Chosen(_) => Some(self.moved.wrapping_add(ANSWER)),
            State::Over { is_ready: false } => Some(self.moved.wrapping_add(READ)),
            State::Person | State::Over { is_ready: true } => None,
        }
    }

    fn wake(&mut self, with: &mut With<'_>) -> Change {
        match &mut self.state {
            State::Thinking(mind) => {
                if let Some(square) = mind.think() {
                    self.state = State::Chosen(square);
                }
                Change::Stay
            }
            State::Chosen(square) => {
                let square = *square;
                self.take(square, with);
                Change::Progress
            }
            State::Over { is_ready } => {
                *is_ready = true;
                Change::Keys
            }
            State::Person => Change::Stay,
        }
    }

    /// The Flipper does not move while nobody sees it.
    fn pause(&mut self, _with: &mut With<'_>) {
        if !matches!(self.state, State::Person) && self.menu.is_none() {
            self.menu = Some(0);
        }
    }

    fn leave(&mut self, with: &mut With<'_>) {
        self.keep(with);
    }
}

const UP: Step = Step::Press(Key::Up);
const DOWN: Step = Step::Press(Key::Down);
const OK: Step = Step::Press(Key::Ok);
const PAUSE: Step = Step::Hold(Key::Ok);
/// The easy one has moved by then.
const ANSWERED: u32 = 3_000;

/// The keys of a person who takes these squares, one after each answer.
const fn moves<const SQUARES: usize, const STEPS: usize>(squares: [u8; SQUARES]) -> [Step; STEPS] {
    let mut steps = [Step::Wait(0); STEPS];
    let (mut at, mut cursor, mut next) = (0, Game::new().cursor, 0);
    while next < SQUARES {
        let square = squares[next];
        while cursor != square {
            let (key, to) = match (cursor / SIDE, square / SIDE) {
                (column, wanted) if column < wanted => (Key::Right, cursor + SIDE),
                (column, wanted) if column > wanted => (Key::Left, cursor - SIDE),
                _ if cursor < square => (Key::Down, cursor + 1),
                _ => (Key::Up, cursor - 1),
            };
            (steps[at], cursor) = (Step::Press(key), to);
            at += 1;
        }
        (steps[at], steps[at + 1]) = (OK, Step::Wait(ANSWERED));
        (at, next) = (at + 2, next + 1);
    }
    steps
}
