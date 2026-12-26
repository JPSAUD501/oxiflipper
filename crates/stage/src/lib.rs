// SPDX-License-Identifier: GPL-3.0-only

//! Runs an external app on a computer, inside the real shell, with a card in memory and a clock that only moves when it
//! is told to. It is for the tests of the apps and for their pictures.
//!
//! It is in the place of the platform, which will run them on the device. So what a person sees of it, the list of
//! files and the keyboard, is only as good as the tests of an app need. When the platform is there, this crate is all
//! that changes: no app knows it.

#![forbid(unsafe_code)]

mod host;
mod slot;

use oxiflipper_design::{Color, DELAY, Frame, HOLD, Key, REPEAT, Touch, Turn};
use oxiflipper_kit::{App, Card, Language, Random, Scene, Step};
use oxiflipper_ui::{Change, Settings, Shell, settings::LockAfter};

use host::{Host, World};
pub use slot::Slot;

/// How often the clock ticks, as the shell asks for while a key is down.
const TICK: u32 = 10;
/// How long a finger is on a key, and then off it before the next one.
const TAP: u32 = 60;
const APART: u32 = 60;
/// After this the shell takes any key again, also for what cannot be taken back: the person had the time to read it.
const LOOK: u32 = 700;
/// The light goes off 30 seconds after the last thing that happened.
const LIGHT: u32 = 10_000;

pub struct Stage<A: App> {
    shell: Shell<Host<A>>,
    now: u32,
    lit: u32,
    /// The keys that a game knows to be down.
    held: Vec<Held>,
}

struct Held {
    key: Key,
    /// When it says again that it is down.
    next: u32,
}

impl<A: App> Stage<A> {
    /// Opens the app from the list of apps.
    pub fn new(slot: Slot, language: Language, turn: Turn) -> Self {
        Self::start(slot, None, language, turn)
    }

    /// Opens it with a file that the person chose elsewhere.
    pub fn with_file(slot: Slot, file: &str, language: Language, turn: Turn) -> Self {
        Self::start(slot, Some(file), language, turn)
    }

    /// Goes through a scene, and stays at its end.
    pub fn play(scene: &Scene, language: Language, turn: Turn) -> Self {
        let mut stage = Self::new(Slot::new(scene.card), language, turn);
        for step in scene.steps {
            match *step {
                Step::Press(key) => stage.press(key),
                Step::Hold(key) => stage.hold(key, HOLD + TICK),
                Step::Wait(time) => stage.wait(time),
                Step::Type(text) => stage.type_text(text),
                Step::PullCard => stage.change_slot(|slot| *slot = Slot::new(Card::Out)),
            }
        }
        stage
    }

    fn start(slot: Slot, file: Option<&str>, language: Language, turn: Turn) -> Self {
        let spoken = match language {
            Language::English => oxiflipper_ui::Language::English,
            Language::Portuguese => oxiflipper_ui::Language::Portuguese,
        };
        let mut settings = Settings::new(spoken, turn);
        settings.lock.after = LockAfter::Never;
        // Not at zero, because no app may count on it.
        let now = u32::MAX - 3_000;
        let host = Host::new(World { now, language, turn, random: Random::new(2026), slot }, file);
        let mut stage = Self { shell: Shell::new(host, settings), now, lit: now, held: Vec::new() };
        stage.shell.tick(now);
        stage.shell.went_on(|_| Change::Opened);
        stage.wait(LOOK);
        stage
    }

    /// Time goes by, and the app is woken when it asked for it.
    pub fn wait(&mut self, time: u32) {
        for _ in 0..time.div_ceil(TICK) {
            self.now = self.now.wrapping_add(TICK);
            self.shell.tick(self.now);
            let now = self.now;
            self.repeat();
            if self.app().wakes().is_some_and(|then| (now.wrapping_sub(then) as i32) >= 0) && !self.has_left() {
                self.shell.went_on(|host| {
                    host.world.now = now;
                    host.wake()
                });
            }
            if self.app().keeps_light() && now.wrapping_sub(self.lit) >= LIGHT {
                self.lit = now;
                self.shell.went_on(|_| Change::Progress);
            }
        }
    }

    /// The finger goes on this key, as the person means it, whichever way they hold the device.
    pub fn down(&mut self, key: Key) {
        // Who only lights the display does not play yet, and Back is never a key of the game.
        let is_for_game = self.is_playing() && self.is_lit() && key != Key::Back;
        self.shell.down(self.shell.settings.turn.pressed(key), self.now);
        if is_for_game {
            self.held.push(Held { key, next: self.now.wrapping_add(DELAY) });
            self.give(Touch::Press(key));
        }
    }

    /// The finger is off it again.
    pub fn up(&mut self, key: Key) {
        self.shell.up(self.shell.settings.turn.pressed(key), self.now);
        let before = self.held.len();
        self.held.retain(|held| held.key != key);
        if self.held.len() < before {
            self.give(Touch::Release(key));
        }
    }

    fn is_playing(&self) -> bool {
        self.shell.app().is_playing()
    }

    fn give(&mut self, touch: Touch) {
        let now = self.now;
        self.shell.went_on(|host| {
            host.world.now = now;
            host.play(touch)
        });
        self.forget();
    }

    /// The keys that were down as the game stopped are for nothing that comes after it.
    fn forget(&mut self) {
        if !self.is_playing() {
            self.held.clear();
        }
    }

    fn repeat(&mut self) {
        self.forget();
        for key in Key::ALL {
            let now = self.now;
            let is_due = |held: &&mut Held| held.key == key && (now.wrapping_sub(held.next) as i32) >= 0;
            if let Some(held) = self.held.iter_mut().find(is_due) {
                held.next = now.wrapping_add(REPEAT);
                self.give(Touch::Repeat(key));
            }
        }
    }

    /// A finger on this key for this long.
    pub fn hold(&mut self, key: Key, time: u32) {
        self.down(key);
        self.wait(time);
        self.up(key);
        self.wait(APART);
    }

    /// A quick one, as in a game.
    pub fn tap(&mut self, key: Key) {
        self.hold(key, TAP);
    }

    /// One tap from who looks at what it does before the next.
    pub fn press(&mut self, key: Key) {
        self.tap(key);
        self.wait(LOOK);
    }

    /// Puts this in the keyboard that is there, and saves it.
    pub fn type_text(&mut self, text: &str) {
        self.shell.went_on(|host| {
            host.type_text(text);
            Change::Opened
        });
        self.wait(LOOK);
        // From the first letter of a new keyboard to its Save.
        let way: &[Key] = match self.shell.settings.turn {
            Turn::Portrait => &[Key::Up, Key::Up, Key::Ok],
            _ => &[Key::Up, Key::Up, Key::Left, Key::Ok],
        };
        way.iter().for_each(|key| self.press(*key));
    }

    /// Lets a test look at the card, and change what it does.
    pub fn change_slot(&mut self, change: impl FnOnce(&mut Slot)) {
        self.shell.went_on(|host| {
            change(&mut host.world.slot);
            Change::Stay
        });
    }

    pub fn slot(&self) -> &Slot {
        &self.shell.app().world.slot
    }

    pub fn app(&self) -> &A {
        &self.shell.app().app
    }

    /// How often the person felt something that they did.
    pub fn felt(&self) -> u32 {
        self.shell.app().felt
    }

    /// Whether the keyboard is there.
    pub fn is_typing(&self) -> bool {
        self.shell.app().is_typing()
    }

    /// Whether the app closed.
    pub fn has_left(&self) -> bool {
        self.shell.app().has_left
    }

    pub fn is_lit(&self) -> bool {
        self.shell.is_lit()
    }

    pub fn draw(&self) -> Frame {
        self.shell.draw()
    }

    /// The picture, when there is another one for the display.
    pub fn picture(&mut self) -> Option<&Frame> {
        self.shell.picture()
    }

    /// The color of the light right now.
    pub fn light(&self) -> Option<Color> {
        self.shell.light()
    }
}
