// SPDX-License-Identifier: GPL-3.0-only

//! Runs an external app on a computer, inside the real shell, with a card in memory, a speaker that writes down what it
//! is given, and a clock that only moves when it is told to. It is for the tests of the apps and for their pictures.
//!
//! It is in the place of the platform, which will run them on the device. So what a person sees of it, the list of
//! files and the keyboard, is only as good as the tests of an app need. When the platform is there, this crate is all
//! that changes: no app knows it.

#![forbid(unsafe_code)]

mod bench;
mod body;
mod computer;
mod host;
mod opened;
mod slot;
mod speaker;

use std::{
    any::Any,
    marker::PhantomData,
    ops::{Deref, DerefMut},
};

use host::{Host, World};
use oxiflipper_design::{Color, DELAY, Frame, HOLD, Key, Pattern, REPEAT, Touch, Turn};
use oxiflipper_kit::{
    App, Card, Clock, DateTime, Deed, Hours, Language, Led, LogLevel, News, Next, Order, Part, Rgb, Rights, Scene,
    Step, Stroke, Through, nfc, signal::Pulse,
};
use oxiflipper_ui::{Change, Settings, Shell, settings::LockAfter};

pub use bench::{Act, Bench, Done};
pub use body::{Body, Shaken, Still};
pub use slot::Slot;
pub use speaker::{Heard, Silence};

/// How often the clock ticks, as the shell asks for while a key is down.
const TICK: u32 = 10;
/// How long a finger is on a key, and then off it before the next one.
const TAP: u32 = 60;
const APART: u32 = 60;
/// After this the shell takes any key again, also for what cannot be taken back: the person had the time to read it.
const LOOK: u32 = 700;
/// Nobody reads one screen for longer than this: the light goes off.
const READ: u32 = 30_000;
/// The light goes off 30 seconds after the last thing that happened.
const LIGHT: u32 = 10_000;
/// When every app opens: 25/12/2026, 14:32.
const START: DateTime = DateTime::from_seconds(1_798_209_120);
/// What the clock says then, in milliseconds. It is not zero, because no app may count on that.
const START_TICK: u32 = u32::MAX - 3_000;
pub const CLOCK: Clock = Clock { time: START, millisecond: 0, hours: Hours::Day, order: Order::DayMonthYear };

/// A [`Flipper`] with this app open.
pub struct Stage<A> {
    flipper: Flipper,
    app: PhantomData<A>,
}

/// The device in which an app is open. It does not know which one, so that it is built once, and not again for each app.
pub struct Flipper {
    shell: Shell<Host>,
    display: Frame,
    now: u32,
    lit: u32,
    /// The keys that a game knows to be down.
    held: Vec<Held>,
    said: Vec<Pattern>,
}

/// What an app says of the card in this file without being opened, as the device asks it after a reading.
pub fn explain<A: App>(mut slot: Slot, file: &str, language: Language) -> Vec<(String, String)> {
    slot.give_to(A::ABOUT.folder);
    World::new(slot, Body::default(), CLOCK, 0, language, Turn::Landscape).explain::<A>(file)
}

struct Held {
    key: Key,
    /// When it says again that it is down.
    next: u32,
}

impl<A: App + 'static> Stage<A> {
    /// Opens the app from the list of apps.
    pub fn new(slot: Slot, language: Language, turn: Turn) -> Self {
        Self::start(slot, Body::default(), None, language, turn)
    }

    /// Opens it on a device with this battery, and with these bytes from the chip.
    pub fn with_body(slot: Slot, body: Body, language: Language, turn: Turn) -> Self {
        Self::start(slot, body, None, language, turn)
    }

    /// Opens it with a file that the person chose elsewhere.
    pub fn with_file(slot: Slot, file: &str, language: Language, turn: Turn) -> Self {
        Self::start(slot, Body::default(), Some(file), language, turn)
    }

    /// The person types a line for the app in the terminal while it is not open. The device opens it for that, and closes it
    /// when the answer is whole. An app that has none after a minute is still open.
    pub fn answer(slot: Slot, line: &str) -> Self {
        let mut stage = Self::new(slot, Language::English, Turn::Landscape);
        assert!(stage.news(News::Command(line)), "the app has no command");
        let is_done = |stage: &Self| stage.done().iter().any(|done| done.act == Act::IsDone);
        let end = stage.now.wrapping_add(60_000);
        while !is_done(&stage) && stage.now != end {
            stage.wait(TICK);
        }
        if is_done(&stage) {
            stage.shell.went_on(Host::leave);
        }
        stage
    }

    /// Goes through a scene, and stays at its end.
    pub fn play(scene: &Scene, language: Language, turn: Turn) -> Self {
        let mut stage = Self::new(Slot::new(scene.card), language, turn);
        stage.go_through(scene.steps);
        stage
    }

    fn start(slot: Slot, body: Body, file: Option<&str>, language: Language, turn: Turn) -> Self {
        let host = Host::new::<A>(World::new(slot, body, CLOCK, START_TICK, language, turn), file);
        Self { flipper: Flipper::new(host, language, turn), app: PhantomData }
    }

    pub fn app(&self) -> &A {
        let app: &dyn Any = &*self.shell.app().app;
        app.downcast_ref().expect("it is the one that was opened")
    }
}

impl<A> Deref for Stage<A> {
    type Target = Flipper;

    fn deref(&self) -> &Flipper {
        &self.flipper
    }
}

impl<A> DerefMut for Stage<A> {
    fn deref_mut(&mut self) -> &mut Flipper {
        &mut self.flipper
    }
}

impl Flipper {
    fn new(host: Host, language: Language, turn: Turn) -> Self {
        let spoken = match language {
            Language::English => oxiflipper_ui::Language::English,
            Language::Portuguese => oxiflipper_ui::Language::Portuguese,
        };
        let mut settings = Settings::new(spoken, turn);
        settings.lock.after = LockAfter::Never;
        // What a key does by itself is not what an app is tried for.
        settings.vibration.ticks = false;
        let (now, shell) = (START_TICK, Shell::begun(host, settings, START_TICK));
        let mut flipper = Self { shell, display: Frame::new(), now, lit: now, held: Vec::new(), said: Vec::new() };
        flipper.shell.tick(now);
        flipper.shell.went_on(|_| Change::Opened);
        flipper.wait(LOOK);
        flipper
    }

    fn go_through(&mut self, steps: &[Step]) {
        for step in steps {
            match *step {
                Step::Press(key) => self.press(key),
                Step::Hold(key) => self.hold(key, HOLD + TICK),
                Step::Wait(time) => self.wait(time),
                Step::Type(text) => self.type_text(text),
                Step::News(news) => assert!(self.news(news), "the app does not listen to {news:?}"),
                Step::Answers(replies) => self.change_bench(|bench| bench.answers = bench::answers_of(replies)),
                Step::Level(pin, level) => self.change_bench(|bench| bench.set_level(pin, level)),
                Step::Millivolts(pin, millivolts) => self.change_bench(|bench| {
                    bench.millivolts.insert(pin, millivolts);
                }),
                Step::PullCard => self.put_card(Slot::new(Card::Out)),
            }
        }
    }

    /// Time goes by, and the app is woken when it asked for it.
    pub fn wait(&mut self, time: u32) {
        for _ in 0..time.div_ceil(TICK) {
            self.now = self.now.wrapping_add(TICK);
            self.shell.tick(self.now);
            let now = self.now;
            self.repeat();
            if self.shell.app().app.wakes().is_some_and(|then| (now.wrapping_sub(then) as i32) >= 0) && !self.has_left()
            {
                self.shell.went_on(|host| {
                    host.world.now = now;
                    host.wake()
                });
            }
            if self.shell.app().world.speaker.is_streaming() {
                self.shell.went_on(|host| {
                    host.world.now = now;
                    host.feed();
                    Change::Stay
                });
            }
            if self.shell.app().world.bench.is_making() {
                self.shell.went_on(|host| {
                    host.world.now = now;
                    host.make();
                    Change::Stay
                });
            }
            let may_send = self.shell.may_send();
            self.shell.went_on(|host| {
                host.world.now = now;
                host.type_on(may_send)
            });
            let is_locked = self.shell.is_locked();
            self.shell.went_on(|host| {
                host.world.now = now;
                host.work_on(is_locked)
            });
            if self.shell.app().app.keeps_light() && now.wrapping_sub(self.lit) >= LIGHT {
                self.lit = now;
                self.shell.went_on(|_| Change::Progress);
            }
            self.said.extend(self.shell.started());
            // The display shows it, and what the person saw there decides what the next key does.
            self.shell.show_on(&mut self.display);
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

    /// Waits until all that OK is for went by, as who reads a long text before saving it.
    pub fn read(&mut self) {
        let end = self.now.wrapping_add(READ);
        while self.draw().is_too_soon(Touch::Press(Key::Ok)) && self.now != end {
            self.wait(TICK);
        }
        // The last line is only there now.
        self.wait(LOOK);
    }

    /// Puts this in the keyboard that is there, or in the place of the number, and saves it.
    pub fn type_text(&mut self, text: &str) {
        self.shell.went_on(|host| {
            host.type_text(text);
            Change::Opened
        });
        self.wait(LOOK);
        let [way @ .., save] = self.shell.app().way_to_save() else { return };
        way.iter().for_each(|key| self.press(*key));
        self.read();
        self.press(*save);
    }

    /// Somebody sets the clock, or the person writes the time in another way.
    pub fn set_clock(&mut self, change: impl FnOnce(&mut Clock)) {
        let now = self.now;
        self.shell.went_on(|host| {
            host.world.now = now;
            host.set_clock(change)
        });
    }

    /// Somebody puts another card in, or takes it out, and the app hears of it.
    pub fn put_card(&mut self, slot: Slot) {
        let now = self.now;
        self.shell.went_on(|host| {
            host.world.now = now;
            host.put_card(slot)
        });
    }

    /// The person gives the app these rights, and no others. Until then it has all that it asks for.
    pub fn allow(&mut self, rights: Rights) {
        self.shell.went_on(|host| {
            host.world.rights = rights;
            Change::Stay
        });
    }

    /// Lets a test look at the card, and change what it does.
    pub fn change_slot(&mut self, change: impl FnOnce(&mut Slot)) {
        self.shell.went_on(|host| {
            change(&mut host.world.slot);
            host.world.slot.give_to(host.app.folder());
            Change::Stay
        });
    }

    /// Lets a test look at the battery, and change what the chip gives.
    pub fn change_body(&mut self, change: impl FnOnce(&mut Body)) {
        self.shell.went_on(|host| {
            change(&mut host.world.body);
            Change::Stay
        });
    }

    /// Gives the app what came from outside: a signal, a card, a pin that changed. False is that the app does not listen
    /// to it right now, and then it hears nothing.
    pub fn news(&mut self, news: News<'_>) -> bool {
        let now = self.now;
        let mut is_heard = false;
        let hear = |host: &mut Host| {
            host.world.now = now;
            let (heard, change) = host.hear(news);
            is_heard = heard;
            change
        };
        match news {
            // What it sends has to begin with a press, and this one never gets to the app of a locked device.
            News::Led(Led::Press(_) | Led::Tap(_)) => _ = self.shell.press_in_app(hear),
            _ => self.shell.went_on(hear),
        }
        is_heard
    }

    /// A reader says this to the card that the app is, frame by frame, and gets this from it. The app hears of it as it
    /// does on the device: only what comes after it was chosen.
    pub fn reader_says(&mut self, frame: &nfc::Frame) -> Option<nfc::Frame> {
        let mut answer = None;
        self.change_bench(|bench| answer = bench.hears_reader(frame));
        let answer = answer?;
        if let Some(news) = answer.news {
            self.news(news);
        }
        if answer.is_told {
            self.news(News::Frame(frame));
        }
        answer.answer
    }

    /// A reader finds the card of ISO 14443 A that the app is, and says no more to it. None is that it does not answer.
    pub fn reader_chooses(&mut self) -> Option<nfc::a::Identity> {
        use nfc::Reader as _;

        let mut reader: nfc::Session<nfc::a::Choosing, ()> = nfc::Session::new(());
        while reader.identity().is_none() {
            let sent = match reader.next() {
                nfc::Step::Send(send) => send.frame.clone(),
                nfc::Step::Reset(_) | nfc::Step::Wait(_) => continue,
                nfc::Step::Over => return None,
            };
            let answer = self.reader_says(&sent);
            reader.heard(answer.as_ref().map_or(nfc::Heard::Silence, nfc::Heard::Frame));
        }
        reader.identity().cloned()
    }

    /// Lets a test plug something in, or change what is there.
    pub fn change_bench(&mut self, change: impl FnOnce(&mut Bench)) {
        self.shell.went_on(|host| {
            change(&mut host.world.bench);
            Change::Stay
        });
    }

    /// All that the app did with the hardware, and when.
    pub fn done(&self) -> &[Done] {
        self.shell.app().world.bench.done()
    }

    /// All that the app printed in the terminal.
    pub fn printed(&self) -> String {
        let prints = |done: &Done| if let Act::Prints(text) = &done.act { Some(text.clone()) } else { None };
        self.done().iter().filter_map(prints).collect()
    }

    /// The person types this on the computer, with a program that controls the device.
    pub fn type_on_computer(&mut self, text: &str) {
        for letter in text.chars() {
            self.news(News::Typed(letter));
        }
        self.wait(TICK);
    }

    /// Whether the app has something to do with this part right now.
    pub fn uses(&self, part: Part) -> bool {
        self.shell.app().world.bench.uses(part)
    }

    /// Somebody locks the device.
    pub fn lock(&mut self) {
        self.shell.lock();
    }

    /// Whether there is a computer to type on. The app opens without one.
    pub fn connect(&mut self, through: Through, is_there: bool) {
        self.shell.went_on(|host| {
            let computer = &mut host.world.computer;
            match through {
                Through::Cable => computer.has_cable = is_there,
                Through::Bluetooth => computer.has_bluetooth = is_there,
            }
            Change::Stay
        });
    }

    /// All that was typed on the computer.
    pub fn typed(&self) -> &[Stroke] {
        self.shell.app().world.computer.typed()
    }

    /// The color that the app gives to the light of the device right now. None is that the light is the firmware's.
    pub fn light(&self) -> Option<Rgb> {
        let world = &self.shell.app().world;
        world.body.light(self.now.wrapping_sub(world.opened)).filter(|_| self.shell.app().is_on())
    }

    /// Whether the battery may not charge right now.
    pub fn holds_charge(&self) -> bool {
        self.shell.app().is_on() && self.shell.app().world.body.holds_charge()
    }

    /// How bright the app makes the display right now. None is that it is as the person chose.
    pub fn backlight(&self) -> Option<u8> {
        self.shell.app().world.body.backlight().filter(|_| self.shell.app().is_on())
    }

    /// When the app made the device vibrate, and when it will when nothing stops it.
    pub fn shaken(&self) -> &[Shaken] {
        self.shell.app().world.body.shaken()
    }

    /// What the app told the dolphin.
    pub fn deeds(&self) -> &[Deed] {
        self.shell.app().world.body.deeds()
    }

    pub fn slot(&self) -> &Slot {
        &self.shell.app().world.slot
    }

    /// How often the person would feel something that they did. The shell has no vibration without a light and a sound yet,
    /// so this only counts what the app asked for.
    pub fn felt(&self) -> u32 {
        self.shell.app().felt
    }

    /// What the shell gave to the light, the vibration and the speaker, from the first on. It is not what the app said:
    /// something may be in between.
    pub fn said(&self) -> &[Pattern] {
        &self.said
    }

    /// The notes that were heard, and those that will be when nothing stops them.
    pub fn heard(&self) -> &[Heard] {
        self.shell.app().world.speaker.heard()
    }

    /// All samples that the app gave.
    pub fn samples(&self) -> &[i16] {
        self.shell.app().world.speaker.samples()
    }

    /// All pulses of the signals that the app made while they went out.
    pub fn made(&self) -> &[Pulse] {
        self.shell.app().world.bench.pulses()
    }

    /// Whether a note or a stream goes on.
    pub fn is_sounding(&self) -> bool {
        let world = &self.shell.app().world;
        world.speaker.is_sounding(self.now.wrapping_sub(world.opened))
    }

    /// Whether the keyboard is there.
    pub fn is_typing(&self) -> bool {
        self.shell.app().is_typing()
    }

    /// Whether the app closed.
    pub fn has_left(&self) -> bool {
        self.shell.app().has_left
    }

    /// What the firmware opens after the app, which has closed. None is that there is nothing, that the app may not read
    /// it, or that it is not there.
    pub fn next(&self) -> Option<&Next> {
        self.shell.app().next.as_ref()
    }

    /// What the app put in the log.
    pub fn log(&self) -> &[(LogLevel, String)] {
        self.shell.app().world.body.log()
    }

    pub fn is_lit(&self) -> bool {
        self.shell.is_lit()
    }

    pub fn draw(&self) -> Frame {
        self.shell.draw()
    }

    /// The picture, when there is another one for the display.
    pub fn picture(&mut self) -> Option<&Frame> {
        self.shell.show_on(&mut self.display).then_some(&self.display)
    }

    /// The color that the firmware gives to the light right now. The app may give another one: see [`Stage::light`].
    pub fn signal(&self) -> Option<Color> {
        self.shell.light()
    }
}
