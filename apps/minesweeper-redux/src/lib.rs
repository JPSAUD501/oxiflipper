// SPDX-License-Identifier: GPL-3.0-only

//! Mine Sweeper. OK opens a tile, and a held OK puts a flag on it. The first tile never has a mine, and a field can be
//! one that needs no guess.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

mod draw;
mod field;
mod file;
mod icon;
mod solver;
mod tiles;
mod words;

#[cfg(test)]
mod tests;

use oxiflipper_design::{
    Action, Canvas, Content, Detail, Key, Line, List, Page, Row, Scroll, Signal, Touch, Turn, View, step, within,
};
use oxiflipper_kit::{
    About, App, AtEnd, Both, Card, Change, GameOver, Group, Language, License, NotSaved, Note, Origin, Pitch, Rgb,
    Scene, Seen, Step, With,
};

use draw::{Look, Moment, clock};
use field::{Came, Field, Plan};
use file::{Game, HARDEST, LEAST_HEIGHT, LEAST_WIDTH, MOST_SIDE, Settings, Time, Times};
use solver::Solver;
use tiles::{At, Size, Tiles};
use words::{WORDS, Words};

/// How often the solver goes over the field in one piece of its work.
const PASSES: usize = 16;
/// For how long the field is seen before the end comes. Whoever moves over it then looks for as long as they want.
const LOOK: u32 = 1_500;
/// After this many milliseconds without a key the game goes to the card.
const QUIET: u32 = 5_000;

/// Something was opened.
const OPEN: Pitch = Pitch::hertz(4_170);
/// A flag, and what cannot be done.
const LOW: Pitch = Pitch(38_487);
/// How loud these are in Momentum's app.
const VOLUME: u8 = 80;
const MAGENTA: Rgb = Rgb::new(255, 0, 255);
const CYAN: Rgb = Rgb::new(0, 255, 255);

pub struct MineSweeper {
    settings: Settings,
    field: Field,
    /// The cursor.
    at: At,
    /// This field was made to need no guess.
    no_guess: bool,
    state: State,
    /// How long this game took, in milliseconds, up to `since`.
    counted: u32,
    since: u32,
    /// When the last key was pressed.
    touched: u32,
    times: Times,
    /// The game that is there is over, and this comes over its field.
    ending: Option<GameOver>,
    /// When it does so by itself.
    ends: Option<u32>,
    /// The card has a game that is not over.
    is_kept: bool,
    seen: Seen,
    /// The game is not on the card as it is now.
    is_unsaved: bool,
    are_settings_unsaved: bool,
    are_times_unsaved: bool,
    /// Why something is not on the card.
    trouble: Option<NotSaved>,
    /// How the device was held the last time that something was asked of the app.
    turn: Turn,
}

#[expect(clippy::large_enum_variant, reason = "there is no heap, and an app has only one")]
enum State {
    /// The field, and after the end the same with its mines.
    Field,
    /// The first tile was chosen, and mines are laid until nobody has to guess.
    Making(Solver),
    Menu {
        selected: usize,
    },
    Settings {
        selected: usize,
    },
    Help(Scroll),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Entry {
    GoOn,
    Play,
    NewGame,
    Look,
    Settings,
    Help,
    Time,
    Best(u32),
    NotSaved(NotSaved),
}

/// The rows of the settings, in order.
#[derive(Clone, Copy)]
enum Choice {
    Difficulty,
    Width,
    Height,
    Mines,
    NoGuess,
    Effects,
}

const CHOICES: [Choice; 6] =
    [Choice::Difficulty, Choice::Width, Choice::Height, Choice::Mines, Choice::NoGuess, Choice::Effects];

/// What the person did, for what they hear and feel of it.
#[derive(Clone, Copy)]
enum Act {
    Move,
    Open,
    OpenAround,
    Flag,
    /// The field ends there, or there is nothing to do with this tile.
    Refused,
}

const fn middle(size: Size) -> At {
    At { x: size.width / 2, y: size.height / 2 }
}

/// The next one of `least..=most`, or the one before. A press goes round at the ends, and a key that stays down stops.
const fn next(value: u8, least: u8, most: u8, is_back: bool, is_press: bool) -> u8 {
    match (is_back, value) {
        (true, value) if value > least => value - 1,
        (false, value) if value < most => value + 1,
        _ if !is_press => value,
        (true, _) => most,
        (false, _) => least,
    }
}

impl MineSweeper {
    /// The rows of the menu. After a game, what there is beside another one.
    fn entries(&self) -> impl Iterator<Item = Entry> + use<> {
        let (is_over, has_begun) = (self.ending.is_some(), self.field.has_begun());
        let first = match (has_begun, is_over) {
            (_, true) => [Some(Entry::Look), None],
            (false, _) => [Some(Entry::Play), None],
            (true, _) => [Some(Entry::GoOn), Some(Entry::NewGame)],
        };
        // A best of this field, or of the next one when this one is not there yet.
        let (plan, no_guess) =
            if has_begun { (self.field.plan, self.no_guess) } else { (self.settings.plan, self.settings.no_guess) };
        let facts = if is_over {
            [None; 2]
        } else {
            [has_begun.then_some(Entry::Time), self.times.of(plan, no_guess).map(Entry::Best)]
        };
        let others = [Some(Entry::Settings), Some(Entry::Help)];
        first.into_iter().chain([self.trouble.map(Entry::NotSaved)]).chain(others).chain(facts).flatten()
    }

    fn new_game(&mut self, with: &mut With<'_>) -> Change {
        self.forget(with);
        self.renew();
        self.save(with);
        self.enter(with.now)
    }

    fn open_menu(&mut self, selected: usize, change: Change) -> Change {
        (self.state, self.ends) = (State::Menu { selected }, None);
        change
    }

    fn seconds(&self) -> u32 {
        self.counted / 1_000
    }

    /// Whether the clock of the game goes on.
    fn is_running(&self) -> bool {
        matches!(self.state, State::Field) && self.field.has_begun() && !self.field.is_over()
    }

    fn count(&mut self, now: u32) {
        if self.is_running() {
            self.counted = self.counted.saturating_add(now.wrapping_sub(self.since));
        }
        self.since = now;
    }

    fn enter(&mut self, now: u32) -> Change {
        (self.state, self.since, self.touched) = (State::Field, now, now);
        // The clock goes on, whatever the person does.
        self.is_unsaved = true;
        Change::Opened
    }

    /// A field with the settings as they are now.
    fn renew(&mut self) {
        self.field = Field::new(self.settings.plan);
        self.at = middle(self.settings.plan.size);
        self.no_guess = self.settings.no_guess;
        (self.counted, self.ending, self.ends, self.is_unsaved) = (0, None, None, false);
    }

    /// Tries whatever is not on the card as it is now, also what the card did not take before.
    fn save(&mut self, with: &mut With<'_>) {
        let mut trouble: Option<NotSaved> = None;
        if self.are_settings_unsaved {
            let result = file::save_settings(with.files, self.settings);
            self.are_settings_unsaved = result.is_err();
            trouble = trouble.or(result.err().map(NotSaved::Card));
        }
        if self.are_times_unsaved {
            let result = file::keep_times(with.files, &mut self.times);
            self.are_times_unsaved = result.is_err();
            trouble = trouble.or(result.err().map(NotSaved::Card));
        }
        if self.is_unsaved && self.field.has_begun() && !self.field.is_over() {
            let game =
                Game { field: self.field.clone(), at: self.at, no_guess: self.no_guess, seconds: self.seconds() };
            let result = file::save_game(with.files, &mut self.seen, &game);
            (self.is_unsaved, self.is_kept) = (result.is_err(), self.is_kept || result.is_ok());
            trouble = trouble.or(result.err());
        }
        self.trouble = trouble;
    }

    /// The game that is on the card does not go on.
    fn forget(&mut self, with: &mut With<'_>) {
        if self.is_kept {
            self.is_kept = self.seen.delete(with.files).is_err();
        }
    }

    fn answer(&self, act: Act, with: &mut With<'_>) -> Change {
        if !self.settings.has_effects {
            return Change::Progress;
        }
        let (note, color, beats): (_, _, &[u16]) = match act {
            Act::Move => return Change::Felt,
            Act::Open => (Note::new(OPEN, 20), MAGENTA, &[20]),
            Act::OpenAround => (Note::new(OPEN, 80), MAGENTA, &[20, 20, 20]),
            Act::Flag => (Note::new(LOW, 20), CYAN, &[20]),
            Act::Refused => (Note::new(LOW, 20), Rgb::RED, &[20]),
        };
        with.sound.play(&[note.at(VOLUME)]);
        with.device.blink(color, 100);
        with.device.vibrate(beats);
        Change::Progress
    }

    fn came(&mut self, came: Came, act: Act, with: &mut With<'_>) -> Change {
        let (plan, no_guess, seconds) = (self.field.plan, self.no_guess, self.seconds());
        let before = self.times.of(plan, no_guess);
        let signal = match came {
            Came::Nothing => return self.answer(Act::Refused, with),
            Came::Open => return self.answer(act, with),
            Came::Lost => Signal::Failed,
            Came::Won => {
                self.are_times_unsaved |= self.times.keep(Time { plan, no_guess, seconds });
                Signal::Done
            }
        };
        self.forget(with);
        self.save(with);
        // The card may have come only now, with a better one.
        let before = self.times.of(plan, no_guess).filter(|best| *best < seconds).or(before);
        self.ending =
            Some(if came == Came::Won { GameOver::solved(seconds, before) } else { GameOver::lost(seconds, before) });
        self.ends = Some(with.now.wrapping_add(LOOK));
        if self.settings.has_effects { Change::Says(signal) } else { Change::Keys }
    }

    /// OK on a covered tile. The first one of a field is where the mines are not.
    fn open_tile(&mut self, with: &mut With<'_>) -> Change {
        if !self.field.has_begun() && !self.field.flags.has(self.at) {
            self.field.lay(self.at, with.random);
            if self.no_guess {
                self.state = State::Making(Solver::new(self.at));
                return Change::Keys;
            }
        }
        let came = self.field.open(self.at);
        self.came(came, Act::Open, with)
    }

    fn move_to(&mut self, key: Key, is_press: bool, with: &mut With<'_>) -> Change {
        // The field turns with the device.
        let key = if with.turn == Turn::Portrait { with.turn.pressed(key) } else { key };
        let (x, y, size) = (self.at.x, self.at.y, self.field.plan.size);
        let next = match key {
            Key::Up => y.checked_sub(1).map(|y| At { x, y }),
            Key::Down => (y + 1 < size.height).then_some(At { x, y: y + 1 }),
            Key::Left => x.checked_sub(1).map(|x| At { x, y }),
            Key::Right => (x + 1 < size.width).then_some(At { x: x + 1, y }),
            Key::Ok | Key::Back => return Change::Stay,
        };
        match next {
            Some(next) => {
                self.at = next;
                self.answer(Act::Move, with)
            }
            None if is_press => self.answer(Act::Refused, with),
            None => Change::Stay,
        }
    }

    fn touch_field(&mut self, touch: Touch, with: &mut With<'_>) -> Change {
        (self.touched, self.is_unsaved) = (with.now, true);
        if !matches!(touch, Touch::Release(_)) {
            self.ends = None;
        }
        let is_covered = self.field.is_covered(self.at);
        match touch {
            Touch::Press(Key::Ok) if self.field.is_over() => self.open_menu(0, Change::Opened),
            Touch::Hold(Key::Ok) if self.field.is_over() => Change::Stay,
            Touch::Press(Key::Ok) if is_covered => self.open_tile(with),
            Touch::Hold(Key::Ok) if is_covered => {
                let act = if self.field.flag(self.at) { Act::Flag } else { Act::Refused };
                self.answer(act, with)
            }
            Touch::Press(Key::Ok) => {
                let came = self.field.open_around(self.at);
                self.came(came, Act::OpenAround, with)
            }
            Touch::Hold(Key::Ok) => match self.field.closest(self.at) {
                Some(at) => {
                    self.at = at;
                    self.answer(Act::Move, with)
                }
                None => self.answer(Act::Refused, with),
            },
            Touch::Press(key) => self.move_to(key, true, with),
            Touch::Repeat(key) => self.move_to(key, false, with),
            _ => Change::Stay,
        }
    }

    fn touch_menu(&mut self, selected: usize, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        let count = self.entries().count();
        let at = match &mut self.ending {
            Some(ending) => match ending.touch(touch, is_ok, count) {
                AtEnd::NewGame => return self.new_game(with),
                AtEnd::Row(at) => at,
                AtEnd::Aside(_) => return Change::Stay,
                AtEnd::Screen(change) => return change,
            },
            None if !is_ok => return self.open_menu(step(selected, count, touch), Change::Moved),
            None => within(selected, count),
        };
        match self.entries().nth(at) {
            Some(Entry::GoOn | Entry::Look) => self.enter(with.now),
            Some(Entry::Play | Entry::NewGame) => self.new_game(with),
            Some(Entry::NotSaved(_)) => {
                self.save(with);
                NotSaved::tried_again(self.trouble.is_none())
            }
            Some(Entry::Settings) => {
                self.state = State::Settings { selected: 0 };
                Change::Opened
            }
            Some(Entry::Help) => {
                self.state = State::Help(Scroll::default());
                Change::Opened
            }
            _ => Change::Stay,
        }
    }

    /// Back in the menu, on the row that opened what was there.
    fn return_to(&mut self, entry: Entry) -> Change {
        let selected = self.entries().position(|other| other == entry).unwrap_or(0);
        self.open_menu(selected, Change::Returned)
    }

    fn touch_settings(&mut self, selected: usize, touch: Touch, is_ok: bool) -> Change {
        let is_press = is_ok || matches!(touch, Touch::Press(_));
        let is_back = match touch {
            Touch::Press(Key::Left) | Touch::Repeat(Key::Left) => true,
            Touch::Press(Key::Right) | Touch::Repeat(Key::Right) => false,
            _ if is_ok => false,
            _ => {
                self.state = State::Settings { selected: step(selected, CHOICES.len(), touch) };
                return Change::Moved;
            }
        };
        let before = self.settings;
        let Settings { plan: Plan { size, difficulty }, has_effects, no_guess } = &mut self.settings;
        let is_turned = self.turn == Turn::Portrait;
        match CHOICES[selected] {
            Choice::Difficulty => *difficulty = next(*difficulty, 0, HARDEST, is_back, is_press),
            Choice::Width if !is_turned => size.width = next(size.width, LEAST_WIDTH, MOST_SIDE, is_back, is_press),
            Choice::Height if is_turned => size.width = next(size.width, LEAST_WIDTH, MOST_SIDE, is_back, is_press),
            Choice::Width | Choice::Height => {
                size.height = next(size.height, LEAST_HEIGHT, MOST_SIDE, is_back, is_press);
            }
            Choice::NoGuess if is_press => *no_guess = !*no_guess,
            Choice::Effects if is_press => *has_effects = !*has_effects,
            Choice::Mines | Choice::NoGuess | Choice::Effects => {}
        }
        if self.settings == before {
            return Change::Stay;
        }
        self.are_settings_unsaved = true;
        Change::Moved
    }

    fn show_menu(&self, selected: usize, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        let count = self.entries().count();
        let (title, selected) = match &self.ending {
            Some(ending) => match ending.more(count) {
                Some(selected) => (GameOver::more_title(language), selected),
                None => return ending.show(words.title, count, self.trouble, language, show),
            },
            None if self.field.has_begun() => (words.paused, selected),
            None => (words.title, selected),
        };
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| match self.entries().nth(at) {
            Some(Entry::GoOn) => show(Row::of(Action::press(words.go_on))),
            Some(Entry::Play) => show(Row::of(Action::press(words.play))),
            // The game that is there would be over.
            Some(Entry::NewGame) => show(Row::of(Action::press(words.new_game).commits())),
            Some(Entry::Look) => show(Row::new(words.look, Action::press(words.see))),
            Some(Entry::Settings) => show(Row::of(Action::press(words.settings))),
            Some(Entry::Help) => show(Row::of(Action::press(words.help))),
            Some(Entry::Time) => show(Row::fact(words.time, clock(self.seconds()).as_str())),
            Some(Entry::Best(seconds)) => show(Row::fact(words.best, clock(seconds).as_str())),
            Some(Entry::NotSaved(trouble)) => show(trouble.row(language)),
            None => {}
        };
        let list = List { count, selected, row: &row, empty: None };
        show(&View::new(title, Content::List(list)));
    }

    fn show_settings(&self, selected: usize, words: &Words, show: &mut dyn FnMut(&View<'_>)) {
        let Settings { plan, has_effects, no_guess } = self.settings;
        let number = |number: u32| Line::from_format(format_args!("{number}"));
        let (width, height) = match (plan.size, self.turn) {
            (Size { width, height }, Turn::Portrait) => (height, width),
            (Size { width, height }, _) => (width, height),
        };
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            let new = |name| Row::new(name, Action::press(words.change));
            match CHOICES[at] {
                Choice::Difficulty => {
                    let name = words.difficulties[usize::from(plan.difficulty.min(HARDEST))];
                    show(new(words.difficulty).detail(Detail::Choice(name.into())));
                }
                Choice::Width => {
                    show(new(words.width).detail(Detail::Choice(number(width.into()).as_str().into())));
                }
                Choice::Height => {
                    show(new(words.height).detail(Detail::Choice(number(height.into()).as_str().into())));
                }
                Choice::Mines => show(Row::fact(words.mines, number(plan.mines()).as_str())),
                Choice::NoGuess => show(new(words.no_guess).detail(Detail::Switch(no_guess))),
                Choice::Effects => show(new(words.effects).detail(Detail::Switch(has_effects))),
            }
        };
        // A game that goes on keeps the field that it has.
        let title = if self.field.has_begun() && !self.field.is_over() { words.next_game } else { words.settings };
        let list = List { count: CHOICES.len(), selected, row: &row, empty: None };
        show(&View::new(title, Content::List(list)));
    }

    fn show_field(&self, moment: Moment, words: &Words, show: &mut dyn FnMut(&View<'_>)) {
        let look = Look { field: &self.field, at: self.at, seconds: self.seconds(), moment, words };
        let picture = |canvas: &mut Canvas<'_>| look.draw(canvas);
        // For whoever does not see the picture.
        let title = Line::from_format(format_args!("{}: {}", words.title, self.field.flags_left()));
        show(&View::new(title.as_str(), Content::Drawing(&picture)));
    }

    /// The clock and the work stop, and what is there is saved.
    fn stop(&mut self, with: &mut With<'_>) {
        self.count(with.now);
        if matches!(self.state, State::Making(_)) {
            self.field.mines = Tiles::NONE;
        }
        self.save(with);
    }
}

impl App for MineSweeper {
    const ABOUT: About = About {
        id: "minesweeper_redux",
        name: Both { english: "Mine Sweeper", portuguese: "Campo Minado" },
        purpose: Both { english: "Open every tile that has no mine", portuguese: "Abra todas as casas sem mina" },
        group: Group::Games,
        folder: "mine_sweeper_redux",
        old_folder: None,
        origin: Origin::Follows {
            source: "https://github.com/squee72564/F0_Minesweeper_Fap",
            authors: "Alexander Rodriguez",
            license: License::Mit,
            notice: include_str!("../NOTICE"),
        },
    };
    const ICON: Option<oxiflipper_design::Drawing<'static>> = Some(icon::ICON);

    const SCENES: &'static [Scene] = &[
        Scene { name: "as it opens", card: Card::In(&[]), steps: &[] },
        Scene { name: "a new field", card: Card::In(&[]), steps: &[OK] },
        Scene { name: "a game from before", card: GOING, steps: &[] },
        Scene { name: "in the middle of a game", card: GOING, steps: &[OK] },
        Scene { name: "a flag", card: GOING, steps: &[OK, Step::Hold(Key::Ok)] },
        Scene { name: "on a number", card: GOING, steps: &[OK, LEFT] },
        Scene { name: "a field that is larger than the display", card: LARGE, steps: &[OK, OK, Step::Wait(1_000)] },
        Scene { name: "won", card: ALMOST, steps: &[OK, OK] },
        Scene { name: "after a win", card: ALMOST, steps: &[OK, OK, Step::Wait(LOOK)] },
        Scene { name: "what else there is then", card: ALMOST, steps: &[OK, OK, Step::Wait(LOOK), DOWN] },
        Scene { name: "lost", card: WRONG, steps: &[OK, OK] },
        Scene { name: "after a loss", card: WRONG, steps: &[OK, OK, Step::Wait(LOOK)] },
        Scene { name: "a game that is not saved", card: GOING, steps: NOT_SAVED },
        Scene { name: "the settings", card: Card::In(&[]), steps: &[DOWN, OK] },
        Scene { name: "the end of the settings", card: Card::In(&[]), steps: &[DOWN, OK, UP] },
        Scene { name: "the size for the next game", card: GOING, steps: &[DOWN, DOWN, OK, DOWN, RIGHT] },
        Scene { name: "how to play", card: Card::In(&[]), steps: &[DOWN, DOWN, OK] },
    ];

    fn open(_file: Option<&str>, with: &mut With<'_>) -> Self {
        // With no card there is still a game. It is only said when there is something to keep.
        let settings = file::read_settings(with.files).unwrap_or(Settings::FIRST);
        let (game, seen) = file::open_game(with.files);
        let mut app = Self {
            settings,
            field: Field::new(settings.plan),
            at: middle(settings.plan.size),
            no_guess: settings.no_guess,
            state: State::Menu { selected: 0 },
            counted: 0,
            since: with.now,
            touched: with.now,
            times: file::read_times(with.files).unwrap_or_default(),
            ending: None,
            ends: None,
            is_kept: game.is_some(),
            seen,
            is_unsaved: false,
            are_settings_unsaved: false,
            are_times_unsaved: false,
            trouble: None,
            turn: with.turn,
        };
        if let Some(Game { field, at, no_guess, seconds }) = game {
            (app.field, app.at, app.no_guess) = (field, at, no_guess);
            app.counted = seconds.saturating_mul(1_000);
        }
        app
    }

    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        match &self.state {
            State::Field if self.field.is_over() => self.show_field(Moment::Over, words, show),
            State::Field => self.show_field(Moment::Playing, words, show),
            State::Making(_) => self.show_field(Moment::Making, words, show),
            State::Menu { selected } => self.show_menu(*selected, language, show),
            State::Settings { selected } => self.show_settings(*selected, words, show),
            State::Help(scroll) => {
                show(&View::new(words.help, Content::Page(Page::new(words.all_help, scroll))));
            }
        }
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        self.count(with.now);
        self.turn = with.turn;
        match &self.state {
            State::Field => self.touch_field(touch, with),
            State::Making(_) => Change::Stay,
            State::Menu { selected } => self.touch_menu(*selected, touch, is_ok, with),
            State::Settings { selected } => self.touch_settings(*selected, touch, is_ok),
            State::Help(scroll) => {
                scroll.touch(touch);
                Change::Stay
            }
        }
    }

    /// From the field to the menu, and then out.
    fn back(&mut self, with: &mut With<'_>) -> Option<Change> {
        self.stop(with);
        match self.state {
            State::Menu { .. } => self.ending.as_mut()?.back(),
            State::Field | State::Making(_) => Some(self.open_menu(0, Change::Opened)),
            State::Settings { .. } => {
                if !self.field.has_begun() {
                    self.renew();
                }
                Some(self.return_to(Entry::Settings))
            }
            State::Help(_) => Some(self.return_to(Entry::Help)),
        }
    }

    fn wakes(&self) -> Option<u32> {
        if matches!(self.state, State::Making(_)) {
            return Some(self.since);
        }
        if self.ends.is_some() {
            return self.ends;
        }
        self.is_running().then(|| self.since.wrapping_add(1_000 - self.counted % 1_000))
    }

    fn wake(&mut self, with: &mut With<'_>) -> Change {
        self.count(with.now);
        self.turn = with.turn;
        if let State::Making(solver) = &mut self.state {
            if (0..PASSES).any(|_| solver.improve(&mut self.field, with.random)) {
                (self.state, self.touched) = (State::Field, with.now);
                let came = self.field.open(self.at);
                return self.came(came, Act::Open, with);
            }
            return Change::Stay;
        }
        if self.ends.is_some_and(|ends| with.now.wrapping_sub(ends) as i32 >= 0) {
            return self.open_menu(0, Change::Opened);
        }
        // Nobody waits for the card between two quick keys.
        if with.now.wrapping_sub(self.touched) >= QUIET {
            self.touched = with.now;
            self.save(with);
        }
        Change::Stay
    }

    fn pause(&mut self, with: &mut With<'_>) {
        self.stop(with);
        if matches!(self.state, State::Making(_)) || self.is_running() {
            self.state = State::Menu { selected: 0 };
        }
    }

    fn leave(&mut self, with: &mut With<'_>) {
        self.stop(with);
    }
}

const OK: Step = Step::Press(Key::Ok);
const UP: Step = Step::Press(Key::Up);
const DOWN: Step = Step::Press(Key::Down);
const LEFT: Step = Step::Press(Key::Left);
const RIGHT: Step = Step::Press(Key::Right);

/// A game on the same small field, with these seconds, this cursor, and the first seven rows of what is open and has
/// a flag.
macro_rules! game {
    ($seconds:literal, $at:literal, $open:literal, $flags:literal) => {
        Card::In(&[
            (
                "game.txt",
                concat!(
                    "Filetype: Oxiflipper Mine Sweeper Game\nVersion: 1\nGame: 16 7 0 1 ",
                    $seconds,
                    "\nAt: ",
                    $at,
                    "\nMines: 6432 8384 4100 32776 0 288 1034 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0\nOpen: ",
                    $open,
                    " 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0\nFlags: ",
                    $flags,
                    " 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0\n",
                ),
            ),
            ("best.txt", "Filetype: Oxiflipper Mine Sweeper Times\nVersion: 1\nTime: 16 7 0 1 95\n"),
        ])
    };
}

const GOING: Card = game!("83", "13 1", "0 7984 12272 16368 16368 16064 14816", "0 192 4096 0 0 288 0");
/// Only the tile under the cursor is still to be opened.
const ALMOST: Card = game!("83", "2 6", "59103 57151 61435 32759 65535 65247 64497", "6432 192 4100 8 0 288 1032");
/// The number under the cursor has a flag at the wrong place.
const WRONG: Card = game!("131", "10 1", "0 7984 12272 16368 16368 16064 14816", "1024 192 4096 0 0 288 0");
const LARGE: Card = Card::In(&[(
    "mine_sweeper_redux.conf",
    "Filetype: Mine Sweeper Redux Config File\nVersion: 2\nBoardWidth: 32\nBoardHeight: 32\nBoardDifficulty: 2\n\
     FeedbackEnabled: 1\n",
)]);

const NOT_SAVED: &[Step] = &[OK, Step::Hold(Key::Ok), Step::PullCard, Step::Press(Key::Back)];
