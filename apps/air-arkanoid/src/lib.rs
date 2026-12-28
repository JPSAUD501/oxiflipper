// SPDX-License-Identifier: GPL-3.0-only

//! Air Arkanoid. The tilt of the device moves the paddle when the Video Game Module is there, and Left and Right always
//! do. OK throws the ball.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

mod draw;
mod game;
mod icon;
mod save;
mod words;

#[cfg(test)]
mod tests;

use oxiflipper_arcade::{Arrows, Tilt, caught_up, number, time};
use oxiflipper_design::{
    Action, Canvas, Content, Detail, Icon, Key, Line, List, Message, Picture, Row, Touch, Turn, View, step, within,
};
use oxiflipper_kit::{
    About, App, AtEnd, Both, Card, Change, GameOver, Group, Language, License, NotSaved, Note, Origin, Pitch, Scene,
    Step, Trouble, With,
};

use game::{Game, Steer, TALL, WIDE, Went};
use save::Settings;
use words::{WORDS, Words};

/// Milliseconds for each step, which is thirty of them in a second.
const PACE: u32 = 33;
/// In tenths of a degree. The arrows have the paddle until the device leans this much farther than when they took it.
const NUDGE: i32 = 50;

pub struct AirArkanoid {
    game: Game,
    state: State,
    /// What is over it.
    sheet: Option<Sheet>,
    arrows: Arrows,
    tilt: Option<Tilt>,
    /// How the device leant when an arrow last moved the paddle.
    taken: Option<i32>,
    /// When the last step was due.
    stepped: u32,
    pictures: Pictures,
    settings: Settings,
    /// The card has other ones.
    owes_settings: bool,
    /// In seconds.
    best: Option<u32>,
    /// A time that may be the best, and that the card did not take yet.
    owed: Option<u32>,
    /// Why it did not take one of them.
    trouble: Option<Trouble>,
}

enum State {
    Ready,
    Playing,
    Paused { selected: usize },
    Won(GameOver),
}

#[derive(Clone, Copy)]
enum Sheet {
    Settings { selected: usize },
    Tilt,
}

/// How many pictures there were in the last second.
#[derive(Default)]
struct Pictures {
    since: u32,
    count: u32,
    last: u32,
}

#[derive(Clone, Copy)]
enum Entry {
    GoOn,
    NewGame,
    Time,
    Best,
    Lost,
    Settings,
    NotSaved(Trouble),
}

#[derive(Clone, Copy)]
enum Setting {
    Sound,
    Fps,
    Tilt,
    NotSaved(Trouble),
}

const BLIP: &[Note] = &[Note::new(Pitch::key(84), 10)];
const BRICK: &[Note] = &[Note::new(Pitch::key(96), 50)];
const PADDLE: &[Note] = &[Note::new(Pitch::key(86), 10)];
const LOW: Note = Note::new(Pitch::key(63), 10);
const LOST: &[Note] = &[LOW, Note::rest(10), LOW, Note::rest(10), LOW];

impl AirArkanoid {
    /// The rows of the list, when nobody plays.
    fn entries(&self) -> impl Iterator<Item = Entry> + use<> {
        // Once it is won, what there is beside another game.
        let (first, best): (&[Entry], _) = match self.state {
            State::Won(_) => (&[], None),
            _ => (&[Entry::GoOn, Entry::NewGame, Entry::Time], self.best()),
        };
        first
            .iter()
            .copied()
            .chain(best.map(|_| Entry::Best))
            .chain([Entry::Lost, Entry::Settings])
            .chain(self.trouble.map(Entry::NotSaved))
    }

    fn rows_of_settings(&self) -> impl Iterator<Item = Setting> + use<> {
        [Setting::Sound, Setting::Fps, Setting::Tilt].into_iter().chain(self.trouble.map(Setting::NotSaved))
    }

    /// With one that is not on the card yet.
    fn best(&self) -> Option<u32> {
        [self.best, self.owed].into_iter().flatten().min()
    }

    const fn seconds(&self) -> u32 {
        self.game.steps * PACE / 1000
    }

    /// Puts what is owed on the card.
    fn keep(&mut self, with: &mut With<'_>) {
        self.trouble = None;
        if self.owes_settings {
            match self.settings.write(with.files) {
                Ok(()) => self.owes_settings = false,
                Err(trouble) => self.trouble = Some(trouble),
            }
        }
        if let Some(seconds) = self.owed {
            match save::keep(with.files, seconds) {
                Ok(best) => (self.best, self.owed) = (Some(best), None),
                Err(trouble) => self.trouble = Some(trouble),
            }
        }
    }

    fn sound(&self, notes: &[Note], with: &mut With<'_>) {
        if self.settings.sound {
            with.sound.play(notes);
        }
    }

    fn go_on(&mut self, with: &mut With<'_>) -> Change {
        self.game.fit(if with.turn == Turn::Portrait { TALL } else { WIDE });
        (self.state, self.stepped, self.arrows, self.taken) = (State::Playing, with.now, Arrows::default(), None);
        self.pictures = Pictures { since: with.now, ..Pictures::default() };
        Change::Opened
    }

    fn new_game(&mut self, with: &mut With<'_>) -> Change {
        self.keep(with);
        self.game = Game::new(self.game.shape);
        self.go_on(with)
    }

    fn go(&mut self, with: &mut With<'_>) -> Change {
        self.tilt = Tilt::now(with);
        self.pictures.add(with.now);
        let (way, _) = self.arrows.take();
        match self.game.step(steer(way, self.tilt, &mut self.taken)) {
            Went::On => Change::Progress,
            Went::Paddle => {
                self.sound(PADDLE, with);
                Change::Progress
            }
            Went::Brick => {
                self.sound(BRICK, with);
                Change::Progress
            }
            Went::Lost => {
                self.sound(LOST, with);
                Change::Felt
            }
            Went::Won => {
                self.sound(BRICK, with);
                let (seconds, before) = (self.seconds(), self.best());
                if before.is_none_or(|before| seconds < before) {
                    self.owed = Some(seconds);
                }
                self.keep(with);
                // The card may have come only now, with a better one.
                let before = self.best().filter(|best| *best < seconds).or(before);
                self.state = State::Won(GameOver::won(seconds, before));
                Change::Opened
            }
        }
    }

    fn open_settings(&mut self, with: &mut With<'_>) -> Change {
        self.sheet = Some(Sheet::Settings { selected: 0 });
        self.sound(BLIP, with);
        Change::Opened
    }

    fn touch_settings(&mut self, selected: usize, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        let changes = is_ok || matches!(touch, Touch::Press(Key::Left | Key::Right));
        match self.rows_of_settings().nth(selected) {
            Some(Setting::Sound) if changes => self.settings.sound = !self.settings.sound,
            Some(Setting::Fps) if changes => self.settings.fps = !self.settings.fps,
            Some(Setting::Tilt) if is_ok => {
                (self.sheet, self.tilt) = (Some(Sheet::Tilt), Tilt::now(with));
                self.sound(BLIP, with);
                return Change::Opened;
            }
            Some(Setting::NotSaved(_)) if is_ok => {
                self.keep(with);
                return NotSaved::tried_again(self.trouble.is_none());
            }
            _ if is_ok => return Change::Stay,
            _ => {
                let selected = step(selected, self.rows_of_settings().count(), touch);
                self.sheet = Some(Sheet::Settings { selected });
                self.sound(BLIP, with);
                return Change::Moved;
            }
        }
        self.owes_settings = true;
        self.keep(with);
        self.sound(BLIP, with);
        Change::Moved
    }

    fn show_list(&self, title: &str, selected: usize, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| match self.entries().nth(at) {
            Some(Entry::GoOn) => show(Row::of(Action::press(words.go_on))),
            // It takes the place of the one that is there.
            Some(Entry::NewGame) => show(Row::of(Action::press(words.new_game).commits())),
            Some(Entry::Time) => show(Row::fact(words.time, time(self.seconds()).as_str())),
            Some(Entry::Best) => show(Row::fact(words.best, time(self.best().unwrap_or(0)).as_str())),
            Some(Entry::Lost) => show(Row::fact(words.lost, number(self.game.lost).as_str())),
            Some(Entry::Settings) => show(Row::of(Action::press(words.settings)).detail(Detail::More)),
            Some(Entry::NotSaved(trouble)) => show(NotSaved::Card(trouble).row(language)),
            None => {}
        };
        let list = List { count: self.entries().count(), selected, row: &row, empty: None };
        show(&View::new(title, Content::List(list)));
    }

    fn show_settings(&self, selected: usize, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        let change = Action::press(words.change);
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| match self.rows_of_settings().nth(at) {
            Some(Setting::Sound) => {
                show(Row::new(words.sound, change).detail(Detail::Switch(self.settings.sound)));
            }
            Some(Setting::Fps) => show(Row::new(words.fps, change).detail(Detail::Switch(self.settings.fps))),
            Some(Setting::Tilt) => show(Row::new(words.tilt, Action::press(words.open)).detail(Detail::More)),
            Some(Setting::NotSaved(trouble)) => show(NotSaved::Card(trouble).row(language)),
            None => {}
        };
        let list = List { count: self.rows_of_settings().count(), selected, row: &row, empty: None };
        show(&View::new(words.settings, Content::List(list)));
    }

    fn show_tilt(&self, words: &Words, show: &mut dyn FnMut(&View<'_>)) {
        let Some(tilt) = self.tilt else {
            let message = Message {
                picture: Picture::Icon(Icon::Warning),
                heading: words.no_module,
                body: words.play_with_arrows,
                progress: None,
            };
            return show(&View::new(words.tilt, Content::Message(message)));
        };
        show(&View::new(words.tilt, Content::Drawing(&|canvas| draw::tilt(tilt, words, canvas))));
    }

    fn show_ready(&self, words: &Words, show: &mut dyn FnMut(&View<'_>)) {
        let best = self.best().map(|best| Line::from_format(format_args!("{}: {}", words.best, time(best).as_str())));
        let message = Message {
            picture: Picture::Large(&draw::PICTURE),
            heading: best.as_ref().map_or("", Line::as_str),
            body: if self.tilt.is_some() { words.how_tilt } else { words.how },
            progress: None,
        };
        show(&View {
            action: Some(Action::press(words.play)),
            right: Some(Action::press(words.settings)),
            ..View::new("Air Arkanoid", Content::Message(message))
        });
    }
}

/// `way` is of the arrows, and `taken` is how the device leant when they last moved the paddle.
fn steer(way: i32, tilt: Option<Tilt>, taken: &mut Option<i32>) -> Steer {
    let Some(Tilt { right, .. }) = tilt else { return Steer::By(way) };
    if way != 0 {
        *taken = Some(right);
    }
    *taken = taken.filter(|taken| (right - taken).abs() <= NUDGE);
    // It is at the edge of the field with 45 degrees.
    if taken.is_some() { Steer::By(way) } else { Steer::To((right + 450) as f32 / 900.0) }
}

impl Pictures {
    fn add(&mut self, now: u32) {
        self.count += 1;
        let time = now.wrapping_sub(self.since);
        if time >= 1000 {
            *self = Self { since: now, count: 0, last: self.count * 1000 / time };
        }
    }
}

impl App for AirArkanoid {
    const ABOUT: About = About {
        id: "air_arkanoid",
        name: Both { english: "Air Arkanoid", portuguese: "Air Arkanoid" },
        purpose: Both {
            english: "Break a wall by tilting the Flipper",
            portuguese: "Quebre um muro inclinando o Flipper",
        },
        group: Group::Games,
        folder: "air_arkanoid",
        old_folder: None,
        origin: Origin::Follows {
            source: "https://github.com/flipperdevices/flipperzero-good-faps/tree/dev/air_arkanoid",
            authors: "Flipper Devices",
            license: License::Gpl3,
            notice: include_str!("../NOTICE"),
        },
    };
    const ICON: Option<oxiflipper_design::Drawing<'static>> = Some(icon::ICON);

    const SCENES: &'static [Scene] = &[
        Scene { name: "as it opens", card: Card::In(&[]), steps: &[] },
        Scene { name: "as it opens, with a best time", card: BEST, steps: &[] },
        Scene { name: "before the ball is thrown", card: BEST, steps: &[OK] },
        Scene { name: "in the middle of a game", card: BEST, steps: GAME },
        Scene { name: "with the number of pictures in a second", card: BEST, steps: WITH_FPS },
        Scene { name: "paused", card: BEST, steps: &[OK, OK, Step::Wait(5_000), Step::Press(Key::Back)] },
        Scene { name: "settings", card: BEST, steps: &[SETTINGS] },
        Scene { name: "settings that are not on the card", card: Card::Out, steps: &[SETTINGS, OK, DOWN, DOWN, DOWN] },
        Scene { name: "the tilt, with no module", card: BEST, steps: &[SETTINGS, DOWN, DOWN, OK] },
        Scene { name: "won", card: BEST, steps: &WON },
        Scene { name: "won, with a time that is not on the card", card: Card::Out, steps: &WON },
    ];

    fn open(_file: Option<&str>, with: &mut With<'_>) -> Self {
        Self {
            game: Game::new(WIDE),
            state: State::Ready,
            sheet: None,
            arrows: Arrows::default(),
            tilt: Tilt::now(with),
            taken: None,
            stepped: with.now,
            pictures: Pictures::default(),
            settings: Settings::read(with.files),
            owes_settings: false,
            // With no card there is still a game. It is only said when there is something to keep.
            best: save::best(with.files).unwrap_or(None),
            owed: None,
            trouble: None,
        }
    }

    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        match (self.sheet, &self.state) {
            (Some(Sheet::Settings { selected }), _) => self.show_settings(selected, language, show),
            (Some(Sheet::Tilt), _) => self.show_tilt(words, show),
            (None, State::Ready) => self.show_ready(words, show),
            (None, State::Playing) => {
                let fps = self.settings.fps.then_some(self.pictures.last);
                let picture = |canvas: &mut Canvas<'_>| draw::game(&self.game, fps, words, canvas);
                // For whoever does not see the picture.
                let title = Line::from_format(format_args!("Air Arkanoid, {}: {}", words.bricks, self.game.left()));
                show(&View::new(title.as_str(), Content::Drawing(&picture)));
            }
            (None, State::Paused { selected }) => self.show_list(words.paused, *selected, language, show),
            (None, State::Won(ending)) => {
                let rows = self.entries().count();
                match ending.more(rows) {
                    Some(selected) => self.show_list(GameOver::more_title(language), selected, language, show),
                    None => ending.show("Air Arkanoid", rows, self.trouble.map(NotSaved::Card), language, show),
                }
            }
        }
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        match self.sheet {
            Some(Sheet::Settings { selected }) => return self.touch_settings(selected, touch, is_ok, with),
            Some(Sheet::Tilt) => return Change::Stay,
            None => {}
        }
        let count = self.entries().count();
        let at = match &mut self.state {
            State::Ready if is_ok => return self.go_on(with),
            State::Ready if touch == Touch::Press(Key::Right) => return self.open_settings(with),
            State::Ready => return Change::Stay,
            State::Playing => {
                match touch {
                    Touch::Press(Key::Ok) => self.game.throw(),
                    Touch::Press(key) => _ = self.arrows.press(key),
                    Touch::Release(key) => self.arrows.release(key),
                    _ => {}
                }
                return Change::Stay;
            }
            State::Paused { selected } if !is_ok => {
                *selected = step(*selected, count, touch);
                self.sound(BLIP, with);
                return Change::Moved;
            }
            State::Paused { selected } => within(*selected, count),
            State::Won(ending) => match ending.touch(touch, is_ok, count) {
                AtEnd::NewGame => return self.new_game(with),
                AtEnd::Row(at) => at,
                AtEnd::Aside(_) => return Change::Stay,
                AtEnd::Screen(change) => {
                    if change != Change::Stay {
                        self.sound(BLIP, with);
                    }
                    return change;
                }
            },
        };
        match self.entries().nth(at) {
            Some(Entry::GoOn) => self.go_on(with),
            Some(Entry::NewGame) => self.new_game(with),
            Some(Entry::NotSaved(_)) => {
                self.keep(with);
                NotSaved::tried_again(self.trouble.is_none())
            }
            Some(Entry::Settings) => self.open_settings(with),
            _ => Change::Stay,
        }
    }

    fn is_playing(&self) -> bool {
        matches!(self.state, State::Playing)
    }

    /// From a game to its pause, and from there out of the app.
    fn back(&mut self, _with: &mut With<'_>) -> Option<Change> {
        match self.sheet {
            Some(Sheet::Tilt) => {
                self.sheet = Some(Sheet::Settings { selected: 2 });
                Some(Change::Returned)
            }
            Some(Sheet::Settings { .. }) => {
                self.sheet = None;
                Some(Change::Returned)
            }
            None => match &mut self.state {
                State::Playing => {
                    self.state = State::Paused { selected: 0 };
                    Some(Change::Opened)
                }
                State::Won(ending) => ending.back(),
                State::Ready | State::Paused { .. } => None,
            },
        }
    }

    fn wakes(&self) -> Option<u32> {
        let is_live = self.is_playing() || matches!(self.sheet, Some(Sheet::Tilt));
        is_live.then(|| self.stepped.wrapping_add(PACE))
    }

    fn wake(&mut self, with: &mut With<'_>) -> Change {
        self.stepped = caught_up(self.stepped, PACE, with.now);
        if self.is_playing() {
            return self.go(with);
        }
        let before = core::mem::replace(&mut self.tilt, Tilt::now(with));
        if before == self.tilt { Change::Stay } else { Change::Progress }
    }

    fn pause(&mut self, _with: &mut With<'_>) {
        if self.is_playing() {
            self.state = State::Paused { selected: 0 };
        }
    }

    fn leave(&mut self, with: &mut With<'_>) {
        self.keep(with);
    }

    /// Who tilts the device presses no key.
    fn keeps_light(&self) -> bool {
        self.is_playing() || matches!(self.sheet, Some(Sheet::Tilt))
    }
}

const BEST: Card = Card::In(&[("best.txt", "Filetype: Oxiflipper Air Arkanoid Best\nVersion: 1\nSeconds: 402\n")]);
const OK: Step = Step::Press(Key::Ok);
const DOWN: Step = Step::Press(Key::Down);
const SETTINGS: Step = Step::Press(Key::Right);
const LEFT: Step = Step::Press(Key::Left);
const GAME: &[Step] = &[OK, OK, LEFT, Step::Wait(1_500)];
const WITH_FPS: &[Step] = &[SETTINGS, DOWN, OK, Step::Press(Key::Back), OK, OK, LEFT, Step::Wait(1_500)];
/// Nobody aims, but a ball that is lost costs nothing, so in the end the wall goes in landscape and in portrait. Then OK
/// is only on a row that does nothing.
const WON: [Step; 219] = {
    const HOLD: Step = Step::Hold(Key::Left);
    const BACK: Step = Step::Press(Key::Right);
    const UP: Step = Step::Press(Key::Up);
    const CYCLE: [Step; 18] = [
        Step::Hold(Key::Right),
        LEFT,
        LEFT,
        DOWN,
        OK,
        UP,
        LEFT,
        LEFT,
        DOWN,
        OK,
        UP,
        HOLD,
        BACK,
        BACK,
        BACK,
        DOWN,
        OK,
        UP,
    ];
    let mut steps = [OK; 219];
    let mut at = 1;
    while at < steps.len() {
        steps[at] = CYCLE[(at - 1) % CYCLE.len()];
        at += 1;
    }
    steps
};
