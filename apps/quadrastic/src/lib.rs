// SPDX-License-Identifier: GPL-3.0-only

//! Quadrastic. The square goes with the arrows, or with the tilt when the Video Game Module is there. Each target that
//! it takes is a point, and brings one more enemy.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

mod draw;
mod game;
mod icon;
mod save;
mod words;

#[cfg(test)]
mod tests;

use oxiflipper_arcade::{Arrows, Tilt, caught_up, number};
use oxiflipper_design::{Action, Content, Detail, Key, Line, List, Message, Picture, Row, Touch, Turn, View, step};
use oxiflipper_kit::{
    About, App, Both, Card, Change, Deed, Fault, Group, Language, License, Note, Origin, Pitch, Rgb, Scene, Step,
    Trouble, With,
};

use game::{Difficulty, Game, Went};
use save::Save;
use words::{WORDS, Words};

/// Milliseconds for each step, which is thirty of them in a second.
const PACE: u32 = 33;
/// For how long the end is seen before the list comes.
const LOOK: u32 = 800;
/// With this many points a game is won for the dolphin, as in Momentum.
const WIN: u32 = 15;

pub struct Quadrastic {
    game: Game,
    state: State,
    /// The settings are over it, on this row.
    settings: Option<usize>,
    arrows: Arrows,
    /// Whoever used an arrow in this game plays with them, however the device leans.
    has_arrows: bool,
    /// When the last step was due.
    stepped: u32,
    /// With the best of all games so far.
    save: Save,
    /// The card does not have it like that.
    owes: bool,
    /// Why not.
    trouble: Option<Trouble>,
}

enum State {
    Ready,
    Playing,
    /// The last picture of a game.
    Hit {
        since: u32,
        is_best: bool,
    },
    Paused {
        selected: usize,
    },
    Over {
        selected: usize,
        is_best: bool,
    },
}

#[derive(Clone, Copy)]
enum Entry {
    GoOn,
    NewGame,
    Score,
    Best,
    Settings,
    NotSaved(Trouble),
}

#[derive(Clone, Copy)]
enum Setting {
    Difficulty,
    Sound,
    Vibration,
    Light,
    NotSaved(Trouble),
}

const POINT: &[Note] = &[Note::new(Pitch::key(96), 50)];
const LOW: Note = Note::new(Pitch::key(63), 10);
const REST: Note = Note::rest(10);
const END: &[Note] = &[LOW, REST, LOW, REST, LOW, REST, LOW, REST, LOW, REST, LOW];

impl Quadrastic {
    /// The rows of the list, when nobody plays.
    fn entries(&self) -> impl Iterator<Item = Entry> + use<> {
        let go_on = matches!(self.state, State::Paused { .. }).then_some(Entry::GoOn);
        go_on
            .into_iter()
            .chain([Entry::NewGame, Entry::Score, Entry::Best, Entry::Settings])
            .chain(self.trouble.map(Entry::NotSaved))
    }

    fn rows_of_settings(&self) -> impl Iterator<Item = Setting> + use<> {
        let rows = [Setting::Difficulty, Setting::Sound, Setting::Vibration, Setting::Light];
        rows.into_iter().chain(self.trouble.map(Setting::NotSaved))
    }

    fn start(&mut self, with: &mut With<'_>) -> Change {
        self.game = Game::new(self.save.difficulty, &mut |count| with.random.below(count));
        self.has_arrows = false;
        with.device.did(Deed::Played);
        self.go_on(with)
    }

    fn go_on(&mut self, with: &With<'_>) -> Change {
        (self.state, self.stepped, self.arrows) = (State::Playing, with.now, Arrows::default());
        Change::Opened
    }

    /// Puts what is owed on the card. The card is asked again, because it may be another one, with a better score.
    fn keep(&mut self, with: &mut With<'_>) {
        if !self.owes {
            return;
        }
        let kept = Save::read(with.files).and_then(|before| {
            let save = Save { best: self.save.best.max(before.best), ..self.save };
            save.write(with.files).map(|()| save)
        });
        match kept {
            Ok(save) => (self.save, self.owes, self.trouble) = (save, false, None),
            Err(trouble) => self.trouble = Some(trouble),
        }
    }

    /// A game counts however it ended. Whether it is the best one.
    fn count_game(&mut self, with: &mut With<'_>) -> bool {
        let is_best = self.game.score > self.save.best;
        if is_best {
            (self.save.best, self.owes) = (self.game.score, true);
        }
        self.keep(with);
        is_best && self.save.best == self.game.score
    }

    /// What the person hears, sees and feels, for as many milliseconds as in Momentum.
    fn tell(&self, notes: &[Note], color: Rgb, time: u16, with: &mut With<'_>) -> Change {
        if self.save.sound {
            with.sound.play(notes);
        }
        if self.save.light {
            with.device.blink(color, time);
        }
        if self.save.vibration {
            with.device.vibrate(&[time]);
        }
        Change::Progress
    }

    fn go(&mut self, with: &mut With<'_>) -> Change {
        let mut ways = self.arrows.take();
        self.has_arrows |= ways != (0, 0);
        if let Some(tilt) = Tilt::now(with).filter(|_| !self.has_arrows) {
            ways = tilt.ways();
        }
        if with.turn == Turn::Portrait {
            ways = (ways.1, ways.0);
        }
        match self.game.step(ways, &mut |count| with.random.below(count)) {
            Went::On => Change::Progress,
            Went::Point => self.tell(POINT, Rgb::GREEN, 50, with),
            Went::Over => {
                let is_best = self.count_game(with);
                if self.game.score >= WIN {
                    with.device.did(Deed::Won);
                }
                self.state = State::Hit { since: with.now, is_best };
                self.tell(END, Rgb::RED, 120, with)
            }
        }
    }

    fn touch_settings(&mut self, selected: usize, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        let changes = is_ok || matches!(touch, Touch::Press(Key::Left | Key::Right));
        match self.rows_of_settings().nth(selected) {
            Some(Setting::Difficulty) if changes => {
                let on = if touch == Touch::Press(Key::Left) { Difficulty::ALL.len() - 1 } else { 1 };
                self.save.difficulty = Difficulty::ALL[(self.save.difficulty as usize + on) % Difficulty::ALL.len()];
                // Those that are there stay as they are, and the next ones are of this kind.
                self.game.difficulty = self.save.difficulty;
            }
            Some(Setting::Sound) if changes => self.save.sound = !self.save.sound,
            Some(Setting::Vibration) if changes => self.save.vibration = !self.save.vibration,
            Some(Setting::Light) if changes => self.save.light = !self.save.light,
            _ if is_ok => return Change::Stay,
            _ => {
                self.settings = Some(step(selected, self.rows_of_settings().count(), touch));
                return Change::Moved;
            }
        }
        self.owes = true;
        self.keep(with);
        Change::Moved
    }

    fn show_ready(&self, words: &Words, show: &mut dyn FnMut(&View<'_>)) {
        let best = Line::from_format(format_args!("{}: {}", words.best, self.save.best));
        let message = Message {
            picture: Picture::Large(&draw::PICTURE),
            heading: if self.save.best == 0 { "" } else { best.as_str() },
            body: words.how,
            progress: None,
        };
        show(&View {
            action: Some(Action::press(words.play)),
            right: Some(Action::press(words.settings)),
            ..View::new("Quadrastic", Content::Message(message))
        });
    }

    fn show_list(&self, title: &str, selected: usize, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        let best = self.save.best.max(self.game.score);
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| match self.entries().nth(at) {
            Some(Entry::GoOn) => show(Row::of(Action::press(words.go_on))),
            // Who still plays when the game ends does not begin another one.
            Some(Entry::NewGame) => show(Row::of(Action::press(words.new_game).commits())),
            Some(Entry::Score) => show(Row::fact(words.score, number(self.game.score).as_str())),
            Some(Entry::Best) => show(Row::fact(words.best, number(best).as_str())),
            Some(Entry::Settings) => show(Row::of(Action::press(words.settings)).detail(Detail::More)),
            Some(Entry::NotSaved(trouble)) => show(not_saved(trouble, language)),
            None => {}
        };
        let list = List { count: self.entries().count(), selected, row: &row, empty: None };
        show(&View::new(title, Content::List(list)));
    }

    fn show_settings(&self, selected: usize, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        let change = Action::press(words.change);
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| match self.rows_of_settings().nth(at) {
            Some(Setting::Difficulty) => {
                let name = words.name(self.save.difficulty);
                show(Row::new(words.difficulty, change).detail(Detail::Choice(name.into())));
            }
            Some(Setting::Sound) => show(Row::new(words.sound, change).detail(Detail::Switch(self.save.sound))),
            Some(Setting::Vibration) => {
                show(Row::new(words.vibration, change).detail(Detail::Switch(self.save.vibration)));
            }
            Some(Setting::Light) => show(Row::new(words.light, change).detail(Detail::Switch(self.save.light))),
            Some(Setting::NotSaved(trouble)) => show(not_saved(trouble, language)),
            None => {}
        };
        let list = List { count: self.rows_of_settings().count(), selected, row: &row, empty: None };
        show(&View::new(words.settings, Content::List(list)));
    }
}

fn not_saved(trouble: Trouble, language: Language) -> Row<'static> {
    Row::fact(WORDS.of(language).not_saved, Fault::Card(trouble).message(language).heading)
}

impl App for Quadrastic {
    const ABOUT: About = About {
        id: "quadrastic",
        name: Both { english: "Quadrastic", portuguese: "Quadrastic" },
        purpose: Both {
            english: "Take the targets, and stay clear of the enemies that they bring",
            portuguese: "Pegue os alvos e fuja dos inimigos que eles trazem",
        },
        group: Group::Games,
        folder: "quadrastic",
        old_folder: None,
        origin: Origin::Follows {
            source: "https://github.com/ivanbarsukov/flipperzero-quadrastic",
            authors: "ivanbarsukov",
            license: License::Gpl3,
            notice: include_str!("../NOTICE"),
        },
    };
    const ICON: Option<oxiflipper_design::Drawing<'static>> = Some(icon::ICON);

    const SCENES: &'static [Scene] = &[
        Scene { name: "as it opens", card: Card::In(&[]), steps: &[] },
        Scene { name: "as it opens, with a best", card: SAVED, steps: &[] },
        Scene { name: "as a game begins", card: SAVED, steps: &[OK] },
        Scene { name: "in the middle of a game", card: SAVED, steps: GAME },
        Scene { name: "paused", card: SAVED, steps: &[OK, RIGHT, RIGHT, Step::Press(Key::Back)] },
        Scene { name: "settings", card: SAVED, steps: &[TO_RIGHT] },
        Scene {
            name: "settings that are not on the card",
            card: Card::Out,
            steps: &[TO_RIGHT, OK, TO_DOWN, TO_DOWN, TO_DOWN, TO_DOWN],
        },
        Scene { name: "the hit", card: SAVED, steps: HIT },
        Scene { name: "over", card: SAVED, steps: &OVER },
        Scene { name: "over, with a new best", card: Card::In(&[]), steps: &OVER },
        Scene { name: "over, with a best that is not on the card", card: Card::Out, steps: &OVER },
    ];

    fn open(_file: Option<&str>, with: &mut With<'_>) -> Self {
        // With no card there is still a game. It is only said when there is something to keep.
        let save = Save::read(with.files).unwrap_or_default();
        Self {
            game: Game::new(save.difficulty, &mut |count| with.random.below(count)),
            state: State::Ready,
            settings: None,
            arrows: Arrows::default(),
            has_arrows: false,
            stepped: with.now,
            save,
            owes: false,
            trouble: None,
        }
    }

    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        if let Some(selected) = self.settings {
            return self.show_settings(selected, language, show);
        }
        match self.state {
            State::Ready => self.show_ready(words, show),
            State::Playing | State::Hit { .. } => {
                // For whoever does not see the picture.
                let title = Line::from_format(format_args!("Quadrastic, {}: {}", words.score, self.game.score));
                show(&View::new(title.as_str(), Content::Drawing(&|canvas| draw::draw(&self.game, canvas))));
            }
            State::Paused { selected } => self.show_list(words.paused, selected, language, show),
            State::Over { selected, is_best } => {
                self.show_list(if is_best { words.new_best } else { words.over }, selected, language, show);
            }
        }
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        if let Some(selected) = self.settings {
            return self.touch_settings(selected, touch, is_ok, with);
        }
        let count = self.entries().count();
        let at = match &mut self.state {
            State::Ready if is_ok => return self.start(with),
            State::Ready if touch == Touch::Press(Key::Right) => {
                self.settings = Some(0);
                return Change::Opened;
            }
            State::Ready | State::Hit { .. } => return Change::Stay,
            State::Playing => {
                match touch {
                    Touch::Press(key) => _ = self.arrows.press(key),
                    Touch::Release(key) => self.arrows.release(key),
                    _ => {}
                }
                return Change::Stay;
            }
            State::Paused { selected } | State::Over { selected, .. } if !is_ok => {
                *selected = step(*selected, count, touch);
                return Change::Moved;
            }
            State::Paused { selected } | State::Over { selected, .. } => *selected,
        };
        match self.entries().nth(at) {
            Some(Entry::GoOn) => self.go_on(with),
            Some(Entry::NewGame) => {
                self.count_game(with);
                self.start(with)
            }
            Some(Entry::Settings) => {
                self.settings = Some(0);
                Change::Opened
            }
            _ => Change::Stay,
        }
    }

    fn is_playing(&self) -> bool {
        matches!(self.state, State::Playing | State::Hit { .. })
    }

    /// From a game to its pause, and from there out of the app.
    fn back(&mut self, with: &mut With<'_>) -> Option<Change> {
        if self.settings.take().is_some() {
            return Some(Change::Returned);
        }
        self.is_playing().then(|| {
            self.pause(with);
            Change::Opened
        })
    }

    fn wakes(&self) -> Option<u32> {
        match self.state {
            State::Playing => Some(self.stepped.wrapping_add(PACE)),
            State::Hit { since, .. } => Some(since.wrapping_add(LOOK)),
            _ => None,
        }
    }

    fn wake(&mut self, with: &mut With<'_>) -> Change {
        if matches!(self.state, State::Playing) {
            self.stepped = caught_up(self.stepped, PACE, with.now);
            return self.go(with);
        }
        self.pause(with);
        Change::Opened
    }

    fn pause(&mut self, _with: &mut With<'_>) {
        match self.state {
            State::Playing => self.state = State::Paused { selected: 0 },
            State::Hit { is_best, .. } => self.state = State::Over { selected: 0, is_best },
            _ => {}
        }
    }

    fn leave(&mut self, with: &mut With<'_>) {
        self.count_game(with);
    }

    /// Who tilts the device presses no key.
    fn keeps_light(&self) -> bool {
        self.is_playing()
    }
}

const SAVED: Card = Card::In(&[(
    "settings.txt",
    "Filetype: Quadrastic Game Setting File\nVersion: 1\nDifficulty: 1\nBest score: 14\nSound: true\nVibro: true\nLED: true\n",
)]);
const OK: Step = Step::Press(Key::Ok);
const TO_LEFT: Step = Step::Press(Key::Left);
const TO_RIGHT: Step = Step::Press(Key::Right);
const TO_UP: Step = Step::Press(Key::Up);
const TO_DOWN: Step = Step::Press(Key::Down);
const LEFT: Step = Step::Hold(Key::Left);
const RIGHT: Step = Step::Hold(Key::Right);
const UP: Step = Step::Hold(Key::Up);
const DOWN: Step = Step::Hold(Key::Down);
/// Five points, in landscape and in portrait, and then one of those that came with them.
const OVER: [Step; 45] = [
    OK,
    RIGHT,
    RIGHT,
    UP,
    TO_LEFT,
    LEFT,
    LEFT,
    DOWN,
    DOWN,
    DOWN,
    TO_LEFT,
    DOWN,
    RIGHT,
    RIGHT,
    UP,
    RIGHT,
    UP,
    UP,
    LEFT,
    LEFT,
    LEFT,
    DOWN,
    TO_LEFT,
    DOWN,
    UP,
    UP,
    RIGHT,
    RIGHT,
    TO_RIGHT,
    UP,
    UP,
    UP,
    UP,
    LEFT,
    DOWN,
    DOWN,
    DOWN,
    LEFT,
    LEFT,
    LEFT,
    TO_UP,
    LEFT,
    RIGHT,
    TO_RIGHT,
    Step::Wait(1_000),
];
const GAME: &[Step] = OVER.split_at(42).0;
const HIT: &[Step] = OVER.split_at(44).0;
