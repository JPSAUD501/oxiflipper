// SPDX-License-Identifier: GPL-3.0-only

//! Snake 2.0. The arrows turn the snake. The one of the way that it goes makes it faster while it is held, and the one
//! of the way back makes it slower. The game is saved, and goes on in Momentum's app as well.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

mod best;
mod draw;
mod file;
mod game;
mod words;

use oxiflipper_design::{Action, Canvas, Content, Detail, Key, Line, List, Row, Touch, Turn, View, step};
use oxiflipper_kit::{About, App, Both, Card, Change, Fault, Group, Language, Origin, Scene, Step, Trouble, With};

use draw::draw;
use file::Saved;
use game::{Game, State as Snake, Stepped, Way};
use words::{WORDS, Words};

/// Milliseconds from one step to the next: as it is, with the arrow of its way held, and with the one of the way back.
const PACE: u32 = 250;
const FAST: u32 = 125;
const SLOW: u32 = 500;
/// How long the person sees where the snake is before it goes.
const READY: u32 = 750;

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
    /// The most fruits of any game, as far as this app knows, and as the card has it.
    best: u16,
    kept: u16,
    /// Something is not in the file yet.
    has_changed: bool,
    /// Why it is not on the card.
    trouble: Option<Trouble>,
}

enum State {
    Ready { selected: usize },
    Playing,
    Paused { selected: usize },
    Over { selected: usize, is_best: bool },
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
}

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
    /// The rows of the list, when it is not playing.
    fn entries(&self) -> impl Iterator<Item = Entry> + use<> {
        let entries: &[Entry] = match self.state {
            State::Ready { .. } => &[Entry::Play, Entry::Endless, Entry::Best],
            State::Paused { .. } => {
                &[Entry::GoOn, Entry::NewGame, Entry::Endless, Entry::Score, Entry::Done, Entry::Time, Entry::Best]
            }
            State::Playing | State::Over { .. } => {
                &[Entry::NewGame, Entry::Endless, Entry::Score, Entry::Done, Entry::Time, Entry::Best]
            }
        };
        entries.iter().copied().chain(self.trouble.map(Entry::NotSaved))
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
        self.best = self.best.max(self.game.score());
        let mut trouble = None;
        if self.has_changed {
            match file::save(with.files, &self.game, self.seconds()) {
                Ok(()) => self.has_changed = false,
                Err(error) => trouble = Some(error),
            }
        }
        if self.best > self.kept {
            match best::keep(with.files, self.best) {
                Ok(best) => (self.best, self.kept) = (best, best),
                Err(error) => trouble = Some(error),
            }
        }
        self.trouble = trouble;
    }

    fn stop(&mut self, with: &mut With<'_>) {
        if self.is_playing() {
            self.count(with.now);
            self.state = State::Paused { selected: 0 };
            self.keep(with);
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
            Touch::Hold(_) => return Change::Stay,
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
            Some(Entry::Done) => show(Row::fact(words.done, self.done(words).as_str())),
            Some(Entry::Time) => show(Row::fact(words.time, self.time().as_str())),
            Some(Entry::Best) => show(Row::fact(words.best, number(self.best.max(self.game.score())).as_str())),
            Some(Entry::NotSaved(trouble)) => {
                show(Row::fact(words.not_saved, Fault::Card(trouble).message(language).heading));
            }
            None => {}
        };
        let list = List { count: self.entries().count(), selected, row: &row, empty: None };
        show(&View::new(title, Content::List(list)));
    }

    fn done(&self, words: &Words) -> Line {
        let tenths = self.game.done();
        Line::from_format(format_args!("{}{}{}%", tenths / 10, words.point, tenths % 10))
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

fn number(count: u16) -> Line {
    Line::from_format(format_args!("{count}"))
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

    const SCENES: &'static [Scene] = &[
        Scene { name: "as it opens", card: Card::In(&[]), steps: &[] },
        Scene { name: "in the middle of a game", card: BEST, steps: GAME },
        Scene { name: "paused", card: BEST, steps: PAUSED },
        Scene { name: "the rest of the pause", card: BEST, steps: LAST_ROW },
        Scene { name: "over", card: BEST, steps: &[OK, Step::Wait(8_000)] },
        Scene { name: "over, and not on the card", card: Card::Out, steps: &[OK, Step::Wait(8_000), UP] },
    ];

    fn open(_file: Option<&str>, with: &mut With<'_>) -> Self {
        // With no card there is still a game. It is only said when there is something to keep.
        let kept = best::read(with.files).unwrap_or(0);
        let (saved, is_endless) = file::read(with.files);
        let best = saved.as_ref().map_or(kept, |saved| kept.max(saved.game.score()));
        // One that was over is not begun again a step before its end, as it is in Momentum.
        let goes_on = saved.filter(|saved| saved.game.state != Snake::Over);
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
            kept,
            has_changed: false,
            trouble: None,
        }
    }

    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        match self.state {
            State::Ready { selected } => self.show_list("Snake 2.0", selected, language, show),
            State::Playing => {
                let picture = |canvas: &mut Canvas<'_>| draw(&self.game, canvas);
                show(&View::new(self.title(words).as_str(), Content::Drawing(&picture)));
            }
            State::Paused { selected } => self.show_list(words.paused, selected, language, show),
            State::Over { selected, is_best } => {
                let title = match is_best {
                    _ if self.game.is_won() => words.won,
                    true => words.new_best,
                    false => words.over,
                };
                self.show_list(title, selected, language, show);
            }
        }
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        let count = self.entries().count();
        let (State::Ready { selected } | State::Paused { selected } | State::Over { selected, .. }) = &mut self.state
        else {
            return self.play(touch, with);
        };
        let at = *selected;
        let is_sideways = matches!(touch, Touch::Press(Key::Left | Key::Right));
        if !is_ok && !is_sideways {
            *selected = step(at, count, touch);
            return Change::Moved;
        }
        match self.entries().nth(at) {
            Some(Entry::Endless) => {
                self.game.is_endless = !self.game.is_endless;
                self.has_changed = true;
                Change::Moved
            }
            Some(Entry::Play | Entry::GoOn) if is_ok => self.go_on(with),
            Some(Entry::NewGame) if is_ok => {
                self.keep(with);
                (self.game, self.played, self.has_changed) = (Game::new(self.game.is_endless), 0, true);
                self.go_on(with)
            }
            _ => Change::Stay,
        }
    }

    fn is_playing(&self) -> bool {
        matches!(self.state, State::Playing)
    }

    /// The first one stops the game, also while the snake stands before a wall, and the next one closes the app.
    fn back(&mut self, with: &mut With<'_>) -> Option<Change> {
        self.is_playing().then(|| {
            self.stop(with);
            Change::Opened
        })
    }

    fn wakes(&self) -> Option<u32> {
        self.is_playing().then(|| self.stepped.wrapping_add(self.pace()))
    }

    fn wake(&mut self, with: &mut With<'_>) -> Change {
        // One step, however late it is: a device that was busy does not run the snake into a wall.
        self.stepped = with.now;
        self.count(with.now);
        self.has_changed = true;
        match self.game.step(|count| with.random.below(count)) {
            Stepped::On | Stepped::Stopped => Change::Progress,
            Stepped::Ate | Stepped::Bumped => Change::Felt,
            Stepped::Over => {
                self.state = State::Over { selected: 0, is_best: self.game.score() > self.best };
                self.keep(with);
                Change::Opened
            }
        }
    }

    fn pause(&mut self, with: &mut With<'_>) {
        self.stop(with);
    }

    fn leave(&mut self, with: &mut With<'_>) {
        self.stop(with);
        self.keep(with);
    }
}

const BEST: Card = Card::In(&[("best.txt", "Filetype: Oxiflipper Snake 2.0 Best\nVersion: 1\nScore: 42\n")]);

const OK: Step = Step::Press(Key::Ok);
const UP: Step = Step::Press(Key::Up);

/// The first fruit is in the row where the snake begins, and then it winds.
const GAME: &[Step] = &[OK, Step::Wait(3_000), Step::Press(Key::Down), Step::Press(Key::Left), Step::Press(Key::Down)];
const PAUSED: &[Step] = &[OK, Step::Wait(3_500), Step::Press(Key::Back)];
const LAST_ROW: &[Step] = &[OK, Step::Wait(3_500), Step::Press(Key::Back), UP];
