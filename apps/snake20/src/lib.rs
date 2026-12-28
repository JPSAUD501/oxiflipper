// SPDX-License-Identifier: GPL-3.0-only

//! Snake 2.0. The arrows turn the snake. The one of the way that it goes makes it faster while it is held, and the one
//! of the way back makes it slower. The game is saved, and goes on in Momentum's app as well.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

mod draw;
mod file;
mod game;
mod icon;
mod words;

use oxiflipper_arcade::{Best, Record, number};
use oxiflipper_design::{
    Action, Canvas, Content, Detail, Key, Line, List, Row, Signal, Touch, Turn, View, step, within,
};
use oxiflipper_files::Kind;
use oxiflipper_kit::{
    About, App, AtEnd, Both, Card, Change, Deed, GameOver, Group, Language, NotSaved, Note, Origin, Pitch, Rgb, Scene,
    Step, Trouble, With,
};

use draw::draw;
use file::{Mark, Saved};
use game::{Game, State as Snake, Stepped, Way};
use words::{WORDS, Words};

/// Milliseconds from one step to the next: as it is, with the arrow of its way held, and with the one of the way back.
const PACE: u32 = 250;
const FAST: u32 = 125;
const SLOW: u32 = 500;
/// What is made up for. An arrow that was just held can make the next step late by more, and that is no delay.
const LATE: u32 = 40;
const EATEN: Note = Note::new(Pitch::hertz(2093), 50);
/// Three short ones, for a wall in the endless mode.
const BUMP: [Note; 5] = [
    Note::new(Pitch::key(63), 10),
    Note::rest(10),
    Note::new(Pitch::key(63), 10),
    Note::rest(10),
    Note::new(Pitch::key(63), 10),
];
/// How long the person sees where the snake is before it goes.
const READY: u32 = 750;
/// The same for how a game ended, before the end is there.
const LAST_LOOK: u32 = 1_200;
/// How long the light is red for a fruit.
const LIT: u16 = 100;

pub struct Snake20 {
    game: Game,
    state: State,
    /// When the snake last took a step.
    stepped: u32,
    /// The arrow that is held and changes the pace.
    held: Option<(Way, u32)>,
    /// How long the game took, in milliseconds, until `counted`.
    played: u64,
    counted: u32,
    best: Record,
    /// The game on the card, as the person last saw it. Only this one may go for the one here.
    known: Option<Mark>,
    /// Something is not in the file yet.
    has_changed: bool,
    /// Why it is not on the card.
    trouble: Option<Trouble>,
}

enum State {
    Ready {
        selected: usize,
    },
    Playing,
    /// It is over, and the field is still there.
    Ending,
    Paused {
        selected: usize,
    },
    Over(GameOver),
}

#[derive(Clone, Copy)]
enum Entry {
    Play,
    GoOn,
    NewGame,
    Endless,
    Score,
    Done,
    Time,
    Best,
    NotSaved(Trouble),
    /// The card has a game that the person did not see here.
    Replace,
}

/// What there is to change and to read, once there is a game.
const ALL: &[Entry] = &[Entry::Endless, Entry::Score, Entry::Done, Entry::Time, Entry::Best];
/// The same without what the end has said.
const REST: &[Entry] = &[Entry::Endless, Entry::Done, Entry::Time];

/// The keys as the snake means them. It lies on its side in portrait, so they are those of the display in landscape.
fn way(key: Key, turn: Turn) -> Option<Way> {
    match if turn == Turn::Portrait { turn.pressed(key) } else { key } {
        Key::Up => Some(Way::Up),
        Key::Right => Some(Way::Right),
        Key::Down => Some(Way::Down),
        Key::Left => Some(Way::Left),
        Key::Ok | Key::Back => None,
    }
}

impl Snake20 {
    /// The rows of the list, when it is not playing. Once it is over, what there is beside another game.
    fn entries(&self) -> impl Iterator<Item = Entry> + use<> {
        let (first, last): (&[Entry], &[Entry]) = match self.state {
            State::Ready { .. } => (&[Entry::Play], &[Entry::Endless, Entry::Best]),
            State::Paused { .. } => (&[Entry::GoOn, Entry::NewGame], ALL),
            State::Playing | State::Ending | State::Over(_) => (&[], REST),
        };
        // Where it is seen at once.
        let not_saved = self.trouble.map(|trouble| match trouble {
            Trouble::Taken => Entry::Replace,
            _ => Entry::NotSaved(trouble),
        });
        first.iter().copied().chain(not_saved).chain(last.iter().copied())
    }

    fn begin(&mut self, with: &mut With<'_>) -> Change {
        with.device.did(Deed::Played);
        self.go_on(with)
    }

    fn new_game(&mut self, with: &mut With<'_>) -> Change {
        self.best.count(self.game.score());
        self.keep(with);
        (self.game, self.played, self.has_changed) = (Game::new(self.game.is_endless), 0, true);
        self.begin(with)
    }

    fn go_on(&mut self, with: &With<'_>) -> Change {
        self.state = State::Playing;
        self.held = None;
        (self.stepped, self.counted) = (with.now.wrapping_add(READY), with.now);
        Change::Opened
    }

    fn count(&mut self, now: u32) {
        self.played += u64::from(now.wrapping_sub(self.counted));
        self.counted = now;
    }

    fn seconds(&self) -> u32 {
        u32::try_from(self.played / 1000).unwrap_or(u32::MAX)
    }

    fn keep(&mut self, with: &mut With<'_>) {
        let is_over = self.game.state == Snake::Over;
        self.trouble = None;
        if self.has_changed {
            match file::save(with.files, &self.game, self.seconds(), self.known) {
                Ok(mark) => (self.known, self.has_changed) = (Some(mark), false),
                // Nobody goes on with this one, so the other stays, and there is nothing to ask.
                Err(Trouble::Taken) if is_over => {}
                Err(trouble) => self.trouble = Some(trouble),
            }
        }
        let score = if is_over { self.game.score() } else { 0 };
        self.trouble = self.best.keep(with.files, score).err().or(self.trouble);
    }

    fn stop(&mut self, with: &mut With<'_>) {
        match self.state {
            State::Playing => {
                self.count(with.now);
                self.state = State::Paused { selected: 0 };
                self.keep(with);
            }
            State::Ending => self.state = State::Over(self.best.ending(self.game.score())),
            _ => {}
        }
    }

    fn play(&mut self, touch: Touch, with: &With<'_>) -> Change {
        match touch {
            Touch::Press(key) => way(key, with.turn).into_iter().for_each(|way| self.game.turn(way)),
            Touch::Repeat(key) => {
                let pace = way(key, with.turn).and_then(|way| match way {
                    way if way == self.game.goes => Some((way, FAST)),
                    way if way == self.game.goes.back() => Some((way, SLOW)),
                    _ => None,
                });
                self.held = pace.or(self.held);
            }
            Touch::Release(key) => {
                let released = way(key, with.turn);
                self.held = self.held.filter(|(way, _)| Some(*way) != released);
            }
            Touch::Hold(_) | Touch::Letter(_) => return Change::Stay,
        }
        Change::Progress
    }

    /// The arrow that was held for the way before a turn says nothing about the new one.
    fn pace(&self) -> u32 {
        match self.held {
            Some((way, FAST)) if way == self.game.goes => FAST,
            Some((way, SLOW)) if way == self.game.goes.back() => SLOW,
            _ => PACE,
        }
    }

    fn show_list(&self, title: &str, selected: usize, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| match self.entries().nth(at) {
            Some(Entry::Play) => show(Row::of(Action::press(words.play))),
            Some(Entry::GoOn) => show(Row::of(Action::press(words.go_on))),
            // It takes the place of the one that is there.
            Some(Entry::NewGame) => show(Row::of(Action::press(words.new_game).commits())),
            Some(Entry::Endless) => {
                let is_on = Detail::Switch(self.game.is_endless);
                show(Row::new(words.endless, Action::press(words.change)).detail(is_on));
            }
            Some(Entry::Score) => show(Row::fact(words.score, number(self.game.score()).as_str())),
            Some(Entry::Done) => show(Row::fact(words.done, self.done(language).as_str())),
            Some(Entry::Time) => show(Row::fact(words.time, self.time().as_str())),
            Some(Entry::Best) => show(Row::fact(words.best, number(self.best.with(self.game.score())).as_str())),
            Some(Entry::NotSaved(trouble)) => show(NotSaved::Card(trouble).row(language)),
            Some(Entry::Replace) => {
                let replace = Action::press(words.replace).commits();
                show(Row::new(words.not_saved, replace).detail(Detail::Text(words.other_game.into())));
            }
            None => {}
        };
        let list = List { count: self.entries().count(), selected, row: &row, empty: None };
        show(&View::new(title, Content::List(list)));
    }

    fn done(&self, language: Language) -> Line {
        let tenths = self.game.done();
        language.number(format_args!("{}.{}%", tenths / 10, tenths % 10))
    }

    fn time(&self) -> Line {
        let seconds = self.seconds();
        let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
        // The hours only when there are some, so that it fits beside its name in portrait.
        match hours {
            0 => Line::from_format(format_args!("{minutes}:{seconds:02}")),
            _ => Line::from_format(format_args!("{hours}:{minutes:02}:{seconds:02}")),
        }
    }

    /// What is on the screen, for whoever does not see the picture.
    fn title(&self, words: &Words) -> Line {
        Line::from_format(format_args!("Snake 2.0, {}: {}", words.score, self.game.score()))
    }
}

impl App for Snake20 {
    const ABOUT: About = About {
        id: "snake20",
        name: Both { english: "Snake 2.0", portuguese: "Snake 2.0" },
        purpose: Both { english: "Eat, grow and mind the walls", portuguese: "Coma, cresça e cuidado com as paredes" },
        group: Group::Games,
        folder: "snake20",
        old_folder: None,
        origin: Origin::Behavior {
            source: "https://github.com/Next-Flip/Momentum-Apps/tree/dev/snake_2",
            authors: "Willzvul",
        },
    };
    const ICON: Option<oxiflipper_design::Drawing<'static>> = Some(icon::ICON);

    const SCENES: &'static [Scene] = &[
        Scene { name: "as it opens", card: Card::In(&[]), steps: &[] },
        Scene { name: "in the middle of a game", card: BEST, steps: GAME },
        Scene { name: "paused", card: BEST, steps: PAUSED },
        Scene { name: "the rest of the pause", card: BEST, steps: LAST_ROW },
        Scene { name: "over", card: BEST, steps: &[OK, Step::Wait(8_000)] },
        Scene { name: "over, and not on the card", card: Card::Out, steps: &[OK, Step::Wait(8_000)] },
        Scene { name: "what else there is then", card: Card::Out, steps: &[OK, Step::Wait(8_000), DOWN] },
    ];

    fn open(_file: Option<&str>, with: &mut With<'_>) -> Self {
        let mut best = Record::open(FILE, with.files);
        let (saved, is_endless) = file::read(with.files).unwrap_or_default();
        // One that was over is not begun again a step before its end, as it is in Momentum.
        if let Some(over) = saved.as_ref().filter(|saved| saved.is_over()) {
            best.count(over.game.score());
        }
        let goes_on = saved.filter(|saved| !saved.is_over());
        let known = goes_on.as_ref().map(Saved::mark);
        let state = if goes_on.is_some() { State::Paused { selected: 0 } } else { State::Ready { selected: 0 } };
        let Saved { game, seconds } = goes_on.unwrap_or_else(|| Saved { game: Game::new(is_endless), seconds: 0 });
        Self {
            game,
            state,
            stepped: with.now,
            held: None,
            played: 1000 * u64::from(seconds),
            counted: with.now,
            best,
            known,
            has_changed: false,
            trouble: None,
        }
    }

    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        match self.state {
            State::Ready { selected } => self.show_list("Snake 2.0", selected, language, show),
            State::Playing | State::Ending => {
                let picture = |canvas: &mut Canvas<'_>| draw(&self.game, canvas);
                show(&View::new(self.title(words).as_str(), Content::Drawing(&picture)));
            }
            State::Paused { selected } => self.show_list(words.paused, selected, language, show),
            State::Over(ending) => {
                let rows = self.entries().count();
                let title = if self.game.is_won() { words.won } else { "Snake 2.0" };
                match ending.more(rows) {
                    Some(selected) => self.show_list(GameOver::more_title(language), selected, language, show),
                    None => ending.show(title, rows, self.trouble.map(NotSaved::Card), language, show),
                }
            }
        }
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        let count = self.entries().count();
        let is_sideways = matches!(touch, Touch::Press(Key::Left | Key::Right));
        let at = match &mut self.state {
            State::Playing => return self.play(touch, with),
            State::Ending => return Change::Stay,
            State::Ready { selected } | State::Paused { selected } if !is_ok && !is_sideways => {
                *selected = step(*selected, count, touch);
                return Change::Moved;
            }
            State::Ready { selected } | State::Paused { selected } => within(*selected, count),
            State::Over(ending) => match ending.touch(touch, is_ok, count) {
                AtEnd::NewGame => return self.new_game(with),
                AtEnd::Row(at) | AtEnd::Aside(at) => at,
                AtEnd::Screen(change) => return change,
            },
        };
        match self.entries().nth(at) {
            Some(Entry::Endless) => {
                self.game.is_endless = !self.game.is_endless;
                self.has_changed = true;
                Change::Moved
            }
            Some(Entry::Play) if is_ok => self.begin(with),
            Some(Entry::GoOn) if is_ok => self.go_on(with),
            Some(Entry::Replace) if is_ok => {
                // Now the person knows of it.
                self.known = file::mark(with.files).unwrap_or(self.known);
                self.keep(with);
                self.state = State::Paused { selected: 0 };
                Change::Moved
            }
            Some(Entry::NewGame) if is_ok => self.new_game(with),
            Some(Entry::NotSaved(_)) if is_ok => {
                self.keep(with);
                NotSaved::tried_again(self.trouble.is_none())
            }
            _ => Change::Stay,
        }
    }

    fn is_playing(&self) -> bool {
        matches!(self.state, State::Playing | State::Ending)
    }

    /// The first one stops the game, also while the snake stands before a wall, and the next one closes the app.
    fn back(&mut self, with: &mut With<'_>) -> Option<Change> {
        if let State::Over(ending) = &mut self.state {
            return ending.back();
        }
        self.is_playing().then(|| {
            self.stop(with);
            Change::Opened
        })
    }

    fn wakes(&self) -> Option<u32> {
        let wait = match self.state {
            State::Playing => self.pace(),
            State::Ending => LAST_LOOK,
            _ => return None,
        };
        Some(self.stepped.wrapping_add(wait))
    }

    fn wake(&mut self, with: &mut With<'_>) -> Change {
        if let State::Ending = self.state {
            self.stop(with);
            return Change::Opened;
        }
        // One step, however late it is: a device that was busy does not run the snake into a wall. A little is made up for,
        // or the snake would be slower than it says.
        let due = self.stepped.wrapping_add(self.pace());
        self.stepped = if with.now.wrapping_sub(due) < LATE { due } else { with.now };
        self.count(with.now);
        self.has_changed = true;
        match self.game.step(|count| with.random.below(count)) {
            Stepped::On | Stepped::Stopped => Change::Progress,
            Stepped::Ate => {
                with.sound.play(&[EATEN]);
                with.device.blink(Rgb::RED, LIT);
                Change::Felt
            }
            Stepped::Bumped => {
                with.sound.play(&BUMP);
                Change::Felt
            }
            Stepped::Over => {
                (self.state, self.stepped) = (State::Ending, with.now);
                self.keep(with);
                Change::Says(if self.game.is_won() { Signal::Done } else { Signal::Failed })
            }
        }
    }

    fn pause(&mut self, with: &mut With<'_>) {
        self.stop(with);
    }

    fn leave(&mut self, with: &mut With<'_>) {
        self.stop(with);
        self.keep(with);
        if self.has_changed {
            // The game ends here, because no card has it.
            self.best.count(self.game.score());
            self.keep(with);
        }
    }
}

const FILE: Best = Best::Ours(&[Kind { name: "Oxiflipper Snake 2.0 Best", versions: 1..=1, kind: () }]);
const BEST: Card = Card::In(&[("best.txt", "Filetype: Oxiflipper Snake 2.0 Best\nVersion: 1\nBest: 42\n")]);

const OK: Step = Step::Press(Key::Ok);
const UP: Step = Step::Press(Key::Up);
const DOWN: Step = Step::Press(Key::Down);

/// The first fruit is in the row where the snake begins, and then it winds.
const GAME: &[Step] = &[OK, Step::Wait(3_000), DOWN, Step::Press(Key::Left), DOWN];
const PAUSED: &[Step] = &[OK, Step::Wait(3_500), Step::Press(Key::Back)];
const LAST_ROW: &[Step] = &[OK, Step::Wait(3_500), Step::Press(Key::Back), UP];
