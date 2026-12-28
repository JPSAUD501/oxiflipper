// SPDX-License-Identifier: GPL-3.0-only

//! Klondike. The arrows move the cursor, OK takes cards and puts them down, and a held arrow goes all the way. A held OK
//! sends the card home, and does the rest of the game by itself once every card can be seen.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

mod board;
mod falling;
mod game;
mod icon;
mod saved;
mod tunes;
mod words;

use oxiflipper_cards::{Card, Deck};
use oxiflipper_design::{Action, Canvas, Content, Key, Line, List, Row, Touch, Turn, View, step, within};
use oxiflipper_kit::{
    About, App, AtEnd, Both, Change, Deed, GameOver, Group, Language, License, NotSaved, Origin, Scene, Step, Trouble,
    With,
};

use board::{Board, Flight};
use falling::{Falling, Fell};
use game::{DEALT, Did, Source, Table};
use words::{WORDS, Words};

/// How long a card is on its way to its column at the beginning, in milliseconds.
const DEAL: u32 = 110;
/// The same for one that goes home by itself. Momentum takes a quarter of a second.
const HOME: u32 = 250;
/// A key this soon after the picture changed by itself came for what was there before, as the shell has it for all
/// other screens.
const SETTLE: u32 = 300;
/// From one picture of what moves to the next.
const FRAME: u32 = 40;
/// How many steps a falling card takes in that time.
const STEPS: u32 = 2;

pub struct Solitaire {
    table: Table,
    state: State,
    /// When the picture last moved by itself.
    moved: u32,
    /// How long this game was played before `since`, in milliseconds.
    played: u32,
    since: u32,
    /// This key is down and was already told apart from a short press.
    held: Option<Key>,
    /// The person did something in this game that is not on the card.
    is_begun: bool,
    /// In seconds, as far as this app knows.
    best: Option<u32>,
    /// The same without this game.
    before: Option<u32>,
    /// Why the game or the best is not on the card.
    trouble: Option<Trouble>,
    falling: Falling,
}

#[derive(Clone, Copy)]
enum State {
    /// The cards go to their columns, since then.
    Dealing {
        since: u32,
    },
    Playing,
    /// The rest is done by itself: this card is on its way home.
    Finishing {
        card: Card,
        from: Source,
        home: usize,
        since: u32,
    },
    Falling {
        since: u32,
    },
    Paused {
        selected: usize,
    },
    Solved(GameOver),
}

#[derive(Clone, Copy)]
enum Entry {
    GoOn,
    NewGame,
    Time,
    Best,
    NotSaved(Trouble),
}

impl Solitaire {
    /// The rows of the list, when it is not playing.
    fn entries(&self) -> impl Iterator<Item = Entry> + use<> {
        // The end has said all that there is, beside another game.
        let (paused, best): (&[Entry], _) = match self.state {
            State::Solved(_) => (&[], None),
            _ => (&[Entry::GoOn, Entry::NewGame, Entry::Time], self.best),
        };
        paused.iter().copied().chain(best.map(|_| Entry::Best)).chain(self.trouble.map(Entry::NotSaved))
    }

    fn new_game(&mut self, with: &mut With<'_>) -> Change {
        self.keep(with);
        self.begin(with)
    }

    fn begin(&mut self, with: &mut With<'_>) -> Change {
        self.table = Table::deal(Deck::new(with.random));
        (self.played, self.is_begun, self.held, self.before) = (0, false, None, self.best);
        (self.state, self.moved) = (State::Dealing { since: with.now }, with.now);
        Change::Opened
    }

    fn go_on(&mut self, with: &mut With<'_>) -> Change {
        with.sound.stop();
        (self.state, self.since, self.held) = (State::Playing, with.now, None);
        Change::Opened
    }

    /// Whatever goes on is done. A card on its way is home, and it may be the last one.
    fn stop(&mut self, now: u32) {
        self.stop_clock(now);
        if let State::Finishing { card, home, .. } = self.state {
            self.table.homes[home] = Some(card);
        }
        if self.is_playing() {
            self.state = if self.table.is_solved() {
                State::Solved(GameOver::solved(self.time(), self.before))
            } else {
                State::Paused { selected: 0 }
            };
        }
    }

    fn stop_clock(&mut self, now: u32) {
        if matches!(self.state, State::Playing | State::Finishing { .. }) {
            (self.played, self.since) = (self.played.saturating_add(now.wrapping_sub(self.since)), now);
        }
    }

    /// In seconds.
    const fn time(&self) -> u32 {
        self.played / 1000
    }

    fn keep(&mut self, with: &mut With<'_>) {
        let is_over = self.table.is_solved();
        if !is_over && !self.is_begun && self.trouble.is_none() {
            return;
        }
        let time = self.time();
        if is_over {
            self.best = Some(self.best.map_or(time, |best| best.min(time)));
        }
        let game = (!is_over).then_some((&self.table, time));
        match saved::keep(with.files, self.best, game) {
            Ok(best) => {
                (self.best, self.trouble) = (best, None);
                // The card may know of a better one.
                if !is_over || best < Some(time) {
                    self.before = best;
                }
            }
            Err(trouble) => self.trouble = Some(trouble),
        }
    }

    fn solve(&mut self, with: &mut With<'_>) -> Change {
        self.stop_clock(with.now);
        self.keep(with);
        with.device.did(Deed::Won);
        self.state = State::Falling { since: with.now };
        self.falling.begin(self.table.homes, with.turn == Turn::Portrait);
        self.moved = with.now;
        with.sound.play(&tunes::CHEER);
        Change::Felt
    }

    /// The next card on its way home, until there is none.
    fn finish_next(&mut self, with: &mut With<'_>) -> Change {
        self.moved = with.now;
        match self.table.take_next() {
            Some((card, from, home)) => {
                self.state = State::Finishing { card, from, home, since: with.now };
                Change::Progress
            }
            None => self.solve(with),
        }
    }

    fn play(&mut self, touch: Touch, with: &mut With<'_>) -> Change {
        let did = match touch {
            Touch::Press(key) => {
                self.held = None;
                self.table.press(key)
            }
            // The first one is what tells a held key from a short press.
            Touch::Repeat(key) if self.held != Some(key) => {
                self.held = Some(key);
                self.table.hold(key)
            }
            _ => return Change::Stay,
        };
        if !core::mem::replace(&mut self.is_begun, true) {
            with.device.did(Deed::Played);
        }
        match did {
            Did::Finish => self.finish_next(with),
            Did::Done if self.table.is_solved() => self.solve(with),
            Did::Done => Change::Progress,
            Did::Refused => {
                with.sound.play(&tunes::MISTAKE);
                Change::Felt
            }
        }
    }

    fn show_list(&self, title: &str, selected: usize, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| match self.entries().nth(at) {
            Some(Entry::GoOn) => show(Row::of(Action::press(words.go_on))),
            Some(Entry::NewGame) => show(Row::of(Action::press(words.new_game).commits())),
            Some(Entry::Time) => show(Row::fact(words.time, clock(self.time()).as_str())),
            Some(Entry::Best) => show(Row::fact(words.best, clock(self.best.unwrap_or(0)).as_str())),
            Some(Entry::NotSaved(trouble)) => show(NotSaved::Card(trouble).row(language)),
            None => {}
        };
        let list = List { count: self.entries().count(), selected, row: &row, empty: None };
        show(&View::new(title, Content::List(list)));
    }

    /// What is on its way over the table, if anything is.
    fn flight(&self) -> Option<Flight> {
        let way = |since: u32, time: u32| (self.moved.wrapping_sub(since).min(time - 1) * 256 / time) as i32;
        match self.state {
            State::Dealing { since } => {
                let time = self.moved.wrapping_sub(since);
                Some(Flight::Dealing { dealt: (time / DEAL) as usize, way: (time % DEAL * 256 / DEAL) as i32 })
            }
            State::Finishing { card, from, home, since } => {
                Some(Flight::Home { card, from, home, way: way(since, HOME) })
            }
            _ => None,
        }
    }

    /// What is on the screen, for whoever does not see the picture.
    fn title(&self, words: &Words) -> Line {
        let home: u32 = self.table.homes.iter().flatten().map(|top| u32::from(top.rank.number())).sum();
        Line::from_format(format_args!("{}, {}: {home}/52", words.title, words.home))
    }
}

/// Hours only when there are some.
fn clock(seconds: u32) -> Line {
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours > 0 {
        Line::from_format(format_args!("{hours}:{minutes:02}:{seconds:02}"))
    } else {
        Line::from_format(format_args!("{minutes}:{seconds:02}"))
    }
}

impl App for Solitaire {
    const ABOUT: About = About {
        id: "solitaire",
        name: Both { english: "Solitaire", portuguese: "Paciência" },
        purpose: Both {
            english: "Bring all 52 cards home, suit by suit",
            portuguese: "Leve as 52 cartas para a base, naipe por naipe",
        },
        group: Group::Games,
        folder: "solitaire",
        old_folder: None,
        origin: Origin::Follows {
            source: "https://github.com/doofy-dev/flipper_solitaire",
            authors: "Tibor Tálosi",
            license: License::Mit,
            notice: include_str!("../NOTICE"),
        },
    };
    const ICON: Option<oxiflipper_design::Drawing<'static>> = Some(icon::ICON);

    const SCENES: &'static [Scene] = scenes::SCENES;

    fn open(_file: Option<&str>, with: &mut With<'_>) -> Self {
        let mut app = Self {
            table: Table::EMPTY,
            state: State::Paused { selected: 0 },
            moved: with.now,
            played: 0,
            since: with.now,
            held: None,
            is_begun: false,
            best: None,
            before: None,
            trouble: None,
            falling: Falling::NOTHING,
        };
        // With no card there is still a game. It is only said when there is something to keep.
        let saved = saved::read(with.files).unwrap_or_default();
        (app.best, app.before) = (saved.best, saved.best);
        match saved.game {
            Some((table, time)) => (app.table, app.played) = (table, time.saturating_mul(1000)),
            None => _ = app.begin(with),
        }
        with.sound.play(&tunes::WELCOME);
        app
    }

    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        let picture = |canvas: &mut Canvas<'_>| {
            let board = Board::new(canvas.is_portrait());
            board.draw(&self.table, self.flight(), canvas);
            if matches!(self.state, State::Playing) && self.table.can_finish() {
                board.draw_hint(words.finish, canvas);
            }
        };
        let falling = |canvas: &mut Canvas<'_>| self.falling.draw(canvas);
        match self.state {
            State::Dealing { .. } | State::Playing | State::Finishing { .. } => {
                show(&View::new(self.title(words).as_str(), Content::Drawing(&picture)));
            }
            State::Falling { .. } => show(&View::new(words.solved, Content::Drawing(&falling))),
            State::Paused { selected } => self.show_list(words.paused, selected, language, show),
            State::Solved(ending) => {
                let rows = self.entries().count();
                match ending.more(rows) {
                    Some(selected) => self.show_list(GameOver::more_title(language), selected, language, show),
                    None => ending.show(words.title, rows, self.trouble.map(NotSaved::Card), language, show),
                }
            }
        }
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        let count = self.entries().count();
        // Any key goes past what only moves.
        if let (State::Dealing { .. }, Touch::Press(key)) = (self.state, touch) {
            self.go_on(with);
            // It did that, and is no held key of the game.
            self.held = Some(key);
            return Change::Progress;
        }
        let at = match &mut self.state {
            State::Playing => return self.play(touch, with),
            State::Falling { since } if matches!(touch, Touch::Press(_)) && with.now.wrapping_sub(*since) >= SETTLE => {
                self.stop(with.now);
                return Change::Opened;
            }
            State::Finishing { card, home, .. } if touch == Touch::Press(Key::Ok) => {
                self.table.homes[*home] = Some(*card);
                while let Some((card, _, home)) = self.table.take_next() {
                    self.table.homes[home] = Some(card);
                }
                return self.solve(with);
            }
            State::Dealing { .. } | State::Falling { .. } | State::Finishing { .. } => return Change::Stay,
            State::Paused { selected } if !is_ok => {
                *selected = step(*selected, count, touch);
                return Change::Moved;
            }
            State::Paused { selected } => within(*selected, count),
            State::Solved(ending) => match ending.touch(touch, is_ok, count) {
                AtEnd::NewGame => return self.new_game(with),
                AtEnd::Row(at) => at,
                AtEnd::Aside(_) => return Change::Stay,
                AtEnd::Screen(change) => return change,
            },
        };
        match self.entries().nth(at) {
            Some(Entry::GoOn) => {
                self.is_begun = true;
                self.go_on(with)
            }
            Some(Entry::NewGame) => self.new_game(with),
            Some(Entry::NotSaved(_)) => {
                self.keep(with);
                NotSaved::tried_again(self.trouble.is_none())
            }
            _ => Change::Stay,
        }
    }

    fn is_playing(&self) -> bool {
        !matches!(self.state, State::Paused { .. } | State::Solved(_))
    }

    /// The first one stops the game, and the next one closes the app.
    fn back(&mut self, with: &mut With<'_>) -> Option<Change> {
        if let State::Solved(ending) = &mut self.state {
            return ending.back();
        }
        self.is_playing().then(|| {
            self.pause(with);
            Change::Opened
        })
    }

    fn wakes(&self) -> Option<u32> {
        matches!(self.state, State::Dealing { .. } | State::Finishing { .. } | State::Falling { .. })
            .then(|| self.moved.wrapping_add(FRAME))
    }

    fn wake(&mut self, with: &mut With<'_>) -> Change {
        self.moved = with.now;
        match self.state {
            // All the cards are there for a moment before the keys are those of the game.
            State::Dealing { since } if with.now.wrapping_sub(since) >= DEAL * DEALT as u32 + SETTLE => {
                self.go_on(with);
                Change::Progress
            }
            State::Finishing { card, home, since, .. } if with.now.wrapping_sub(since) >= HOME => {
                self.table.homes[home] = Some(card);
                self.finish_next(with)
            }
            State::Falling { .. } => {
                let mut change = Change::Progress;
                for _ in 0..STEPS {
                    match self.falling.step(with.turn == Turn::Portrait, with.random) {
                        Fell::Further => {}
                        Fell::Bounced => change = Change::Felt,
                        Fell::Over => {
                            self.stop(with.now);
                            return Change::Opened;
                        }
                    }
                }
                change
            }
            _ => Change::Progress,
        }
    }

    fn pause(&mut self, with: &mut With<'_>) {
        if self.is_playing() {
            self.stop(with.now);
            self.keep(with);
        }
    }

    fn leave(&mut self, with: &mut With<'_>) {
        self.stop(with.now);
        self.keep(with);
    }

    /// As in Momentum: whoever thinks about the next card does not lose sight of them.
    fn keeps_light(&self) -> bool {
        self.is_playing()
    }
}

mod scenes {
    use super::{Key, Scene, Step};
    use oxiflipper_kit::Card;

    const EMPTY: Card = Card::In(&[]);
    /// In the middle of a game.
    const SOME: Card = Card::In(&[(
        "game.txt",
        "Filetype: Oxiflipper Solitaire\nVersion: 1\nBest: 187\nTime: 263\nStock: 9C 4D KH 7C 2S JD 10S 7S 6S 8C\n\
         Waste: 10C 5D 3S\nColumn 1: KS QH JS\nColumn 2: 8H\nColumn 3: 6D 9D 9H 8S 7D 6C 5H 4C\nColumn 4: 3D 10H 9S\n\
         Column 5: 5C JC KD QC\nColumn 6: QS 8D 4S JH 7H\nColumn 7: 2D 10D 3C QD KC 6H 5S 4H 3H\nHidden: 0 0 2 2 2 4 5\n\
         Home 1: AS\nHome 2: 2H\nHome 3: 2C\nHome 4: AD\n",
    )]);
    /// The longest column that there can be, and one of 13 cards beside it.
    const LONG: Card = Card::In(&[(
        "game.txt",
        "Filetype: Oxiflipper Solitaire\nVersion: 1\nTime: 5025\nStock: 3D 5D 7D 9D 3C 5C 7C 9C\nWaste: AH 2D 4D\n\
         Column 1: KH QC JH 10C 9H 8C 7H 6C 5H 4C 3H 2C\nColumn 2: KD\nColumn 3: KC QD JC 10D\nColumn 4: 8D\n\
         Column 5: JD\nColumn 6: 6D\nColumn 7: QS 10S 8S 6S 4S 2S KS QH JS 10H 9S 8H 7S 6H 5S 4H 3S 2H AS\n\
         Hidden: 0 0 0 0 0 0 6\nHome 1: AC\nHome 2: AD\n",
    )]);
    const NEARLY: Card = Card::In(&[(
        "game.txt",
        "Filetype: Oxiflipper Solitaire\nVersion: 1\nBest: 400\nTime: 301\nStock: KH\nWaste: QC\n\
         Column 1: KS QH\nColumn 3: KC\nColumn 6: KD QS\nHidden: 0 0 0 0 0 0 0\n\
         Home 1: JS\nHome 2: JH\nHome 3: JC\nHome 4: QD\n",
    )]);

    const GO_ON: Step = Step::Press(Key::Ok);
    const OK: Step = Step::Press(Key::Ok);
    const UP: Step = Step::Press(Key::Up);
    const DOWN: Step = Step::Press(Key::Down);
    const LEFT: Step = Step::Press(Key::Left);
    const RIGHT: Step = Step::Press(Key::Right);

    pub const SCENES: &[Scene] = &[
        Scene { name: "as it opens, while it deals", card: EMPTY, steps: &[] },
        Scene { name: "a new game", card: EMPTY, steps: &[OK] },
        Scene { name: "with a game to go on with", card: SOME, steps: &[] },
        Scene { name: "in the middle of it", card: SOME, steps: &[GO_ON, DOWN, RIGHT, RIGHT, UP, UP] },
        Scene { name: "with cards in the hand", card: SOME, steps: &[GO_ON, DOWN, RIGHT, RIGHT, UP, UP, OK, LEFT] },
        Scene {
            name: "with a card over a home",
            card: SOME,
            steps: &[GO_ON, RIGHT, OK, Step::Hold(Key::Right), LEFT, LEFT, LEFT],
        },
        Scene {
            name: "with the longest columns",
            card: LONG,
            steps: &[GO_ON, DOWN, Step::Hold(Key::Right), UP, UP, UP],
        },
        Scene { name: "when it can finish by itself", card: NEARLY, steps: &[GO_ON, OK] },
        Scene { name: "while it does", card: NEARLY, steps: &[GO_ON, Step::Hold(Key::Ok), Step::Wait(850)] },
        Scene {
            name: "while the cards fall",
            card: NEARLY,
            steps: &[GO_ON, Step::Hold(Key::Ok), OK, Step::Wait(3_000)],
        },
        Scene { name: "solved", card: NEARLY, steps: &[GO_ON, Step::Hold(Key::Ok), OK, OK] },
        Scene {
            name: "paused, with a game that is not on the card",
            card: SOME,
            steps: &[GO_ON, OK, Step::PullCard, Step::Press(Key::Back)],
        },
    ];
}
