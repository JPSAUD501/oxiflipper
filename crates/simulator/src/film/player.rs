// SPDX-License-Identifier: GPL-3.0-only

//! Whoever plays a script: the fingers, and the loop that the firmware has around the shell.

use oxiflipper_catalog::System as Catalog;
use oxiflipper_design::{Frame, Key, STEP, Turn};
use oxiflipper_kit::App;
use oxiflipper_parts::keys::{BOUNCE, Closed, Contacts, KEYS};
use oxiflipper_stage::{Slot, Stage};
use oxiflipper_ui::{Language, Settings};
use oxiflipper_updating::{Reader, Rest, Shows};

use super::{
    Shell,
    reel::{Look, Reel},
    script::{Act, Event, Script},
    world::{Restart, Room, World},
};

/// How long the display has nothing on it while the device starts again, in milliseconds. Assumed: a chip that starts
/// needs less, and a display that is told how to work needs some of it.
const OFF: u32 = 400;
/// How often somebody looks at least, in milliseconds, because the world of a film does not say when it has news. While
/// the light goes, each of its steps is seen.
const LOOKS: u32 = 100;
/// When a script begins, in milliseconds after the device was on: by then the card was read and nothing moves.
const SETTLED: u32 = 1_000;
/// How long the updater takes in a film, and how long it says that it is done. It takes minutes on a device.
const UPDATES: u32 = 12_000;
const IS_UPDATED: u32 = 1_500;
/// The number that says that the first start is over, so that a film begins at home.
const START_IS_OVER: &str = "home.start: 6\n";

/// What a script is played with.
pub trait Hands {
    /// A finger goes on a key, as the person sees it, or off it.
    fn down(&mut self, key: Key);
    fn up(&mut self, key: Key);
    fn wait(&mut self, milliseconds: u32);
    fn now(&self) -> u32;
    fn screen(&mut self) -> String;
    fn reel(&mut self) -> &mut Reel;
    /// All that is not of a finger or of the time.
    fn does(&mut self, act: &Act) -> Result<(), String>;
    /// What went wrong since the last time, that nobody could say as it happened.
    fn problem(&mut self) -> Option<String> {
        None
    }
}

/// Plays all of it, and gives what there was to see. The error says the line.
pub fn play(script: &Script, turn: Turn, mut hands: impl Hands) -> Result<Reel, String> {
    let begin = hands.now();
    let mut from = begin;
    for line in script.lines.iter().filter(|line| line.is_for(turn)) {
        let now = hands.now();
        let done = match &line.act {
            Act::Down(key) => {
                let screen = hands.screen();
                hands.reel().down(*key, now, screen);
                hands.down(*key);
                Ok(())
            }
            Act::Up(key) => {
                hands.reel().up(*key, now);
                hands.up(*key);
                Ok(())
            }
            Act::Wait(milliseconds) => {
                hands.wait(*milliseconds);
                Ok(())
            }
            Act::Screen(name) => {
                let screen = hands.screen();
                if screen == *name { Ok(()) } else { Err(format!("{screen} is on, and not {name}")) }
            }
            Act::Film => {
                from = now;
                Ok(())
            }
            Act::App(_) => Ok(()),
            act => hands.does(act),
        };
        let done = done.and_then(|()| hands.problem().map_or(Ok(()), Err));
        done.map_err(|problem| format!("line {}, after {} ms: {problem}", line.number, now - begin))?;
    }
    let end = hands.now();
    hands.reel().goes_on_until(end);
    Ok(std::mem::take(hands.reel()).cut(from, end))
}

/// The device, with its keys and its light.
pub struct Device {
    shell: Shell,
    display: Frame,
    world: World,
    contacts: Contacts,
    closed: Closed,
    now: u32,
    /// When the loop goes on, unless a key goes down before.
    next: u32,
    /// What there is in the place of the shell.
    away: Option<Away>,
    /// What went wrong meanwhile, for the next line of the script.
    problem: Option<String>,
    reel: Reel,
}

/// The device while no shell runs on it.
#[derive(Clone, Copy)]
enum Away {
    /// The display is dark until this moment. After it the updater comes, if it is there, and else the shell.
    Off {
        until: u32,
        updater: Option<Updater>,
    },
    Updates {
        since: u32,
        updater: Updater,
    },
}

/// What the device wrote down for the updater, before it went off.
#[derive(Clone, Copy)]
struct Updater {
    rest: Rest,
    reader: Reader,
}

impl Device {
    /// At home, a while after it was turned on.
    pub fn new(room: &'static Room, language: Language, turn: Turn, others: &[String]) -> Result<Self, String> {
        let settings = Settings { sound: Some(true), ..Settings::new(language, turn) };
        let mut device = Self {
            shell: Shell::new(Catalog::default(), settings),
            display: Frame::new(),
            world: World::new(room),
            contacts: Contacts::default(),
            closed: 0,
            now: 0,
            next: 0,
            away: None,
            problem: None,
            reel: Reel::default(),
        };
        device.set(START_IS_OVER);
        for setting in others {
            device.set_one(setting)?;
        }
        device.world.greet(&mut device.shell);
        device.go(SETTLED);
        Ok(device)
    }

    /// Lines as those of the file of the settings. One that is not of this version is left out, as the device does.
    fn set(&mut self, lines: &str) {
        for (name, value) in lines.lines().filter_map(|line| line.split_once(": ")) {
            self.shell.bring_back(name, value);
        }
    }

    fn set_one(&mut self, line: &str) -> Result<(), String> {
        let (name, value) = line.split_once(": ").ok_or("a setting has a name and a value")?;
        let is_so = |shell: &Shell| {
            let mut now = None;
            shell.each_setting(&mut |group, setting| {
                if name.split_once('.') == Some((group, setting.key)) {
                    now = Some(setting.now == value);
                }
            });
            now
        };
        self.set(&format!("{line}\n"));
        match is_so(&self.shell) {
            Some(true) => Ok(()),
            Some(false) => Err(format!("{name} cannot be {value}")),
            None => Err(format!("no setting is called {name}")),
        }
    }

    /// The loop goes on until this moment.
    fn go(&mut self, to: u32) {
        while self.next <= to {
            self.now = self.next;
            self.turn_around();
        }
        self.now = to;
        self.reel.goes_on_until(to);
    }

    /// Once around the loop of the firmware, in `firmware/src/interface.rs`.
    fn turn_around(&mut self) {
        let now = self.now;
        match self.away {
            Some(Away::Off { until, .. }) if now < until => {
                self.next = until;
                return;
            }
            Some(Away::Off { updater: Some(updater), .. }) => return self.update(now, updater),
            Some(Away::Updates { since, updater }) if now < since + UPDATES + IS_UPDATED => {
                return self.update(since, updater);
            }
            Some(Away::Updates { updater, .. }) => return self.goes_off(updater.reader.turn, None),
            Some(Away::Off { updater: None, .. }) => {
                self.away = None;
                self.world.greet(&mut self.shell);
                self.shell.start_up(now);
                self.shell.welcome();
            }
            None => {}
        }
        match self.contacts.read(self.closed) {
            Some((key, true)) => self.shell.down(key, now),
            Some((key, false)) => self.shell.up(key, now),
            None => self.shell.tick(now),
        }
        self.world.go(now, &mut self.shell);
        if let Some(record) = self.shell.lock_to_keep() {
            self.shell.lock_is_kept(&record, true);
        }
        if self.shell.starts_again() {
            return self.restart(&Restart::Asked);
        }
        if let Some(why) = self.world.restarts() {
            return self.restart(&why);
        }

        let picture = self.shell.show_on(&mut self.display).then(|| self.display.clone());
        let started = self.shell.started().is_some();
        if started {
            self.reel.feels(now);
        }
        let is_busy = self.shell.says_now().is_some() || !self.contacts.is_at_rest() || self.world.is_busy();
        let (lamp, is_lit) = (self.shell.light(), self.shell.is_lit());
        self.reel.see(now, Look { picture, turn: self.shell.settings.turn, lamp, is_lit, keys: self.closed });
        self.next = now + self.shell.rests_for().clamp(1, if is_busy { BOUNCE } else { LOOKS });
    }

    /// The updater has the display since this moment, and its bar goes by the time.
    fn update(&mut self, since: u32, updater: Updater) {
        let (now, Updater { rest, reader }) = (self.now, updater);
        let age = now - since;
        let done = (age * 100 / UPDATES).min(100) as u8;
        let shows = if age < UPDATES { Shows::Going(rest.further(done)) } else { Shows::Installed };
        let mut frame = Frame::default();
        shows.draw(&mut frame, reader, age);
        let look = Look { picture: Some(frame), turn: reader.turn, lamp: None, is_lit: true, keys: self.closed };
        self.reel.see(now, look);
        (self.away, self.next) = (Some(Away::Updates { since, updater }), now + STEP);
    }

    fn goes_off(&mut self, turn: Turn, updater: Option<Updater>) {
        let blank = Look { picture: Some(Frame::default()), turn, lamp: None, is_lit: false, keys: self.closed };
        self.reel.see(self.now, blank);
        let until = self.now + OFF;
        (self.away, self.next) = (Some(Away::Off { until, updater }), until);
    }

    /// It is off for a moment, and what is kept in a file is what it comes back with.
    fn restart(&mut self, why: &Restart) {
        let mut kept = String::new();
        self.shell.each_setting(&mut |group, setting| kept += &format!("{group}.{}: {}\n", setting.key, setting.now));
        let Settings { language, turn, .. } = self.shell.settings;
        let settings = Settings { sound: Some(true), ..Settings::new(language, turn) };
        self.shell = Shell::new(Catalog::default(), settings);
        self.set(&kept);
        let updater = matches!(why, Restart::Install).then(|| {
            let asked = self.world.asked();
            Updater { rest: Rest::read(&asked), reader: Reader::read(&asked) }
        });
        if let Err(problem) = self.world.restart(why) {
            self.problem = Some(problem);
        }
        self.contacts = Contacts::default();
        self.goes_off(turn, updater);
    }

    /// The part of the device that a key is on, whichever way it is held.
    fn bit(&self, key: Key) -> Closed {
        let key = self.shell.settings.turn.pressed(key);
        KEYS.iter().position(|other| *other == key).map_or(0, |at| 1 << at)
    }

    /// What the works did not do, as the device cannot yet either.
    pub fn undone(&self) -> impl Iterator<Item = &str> {
        self.world.undone.iter().map(String::as_str)
    }
}

impl Hands for &mut Device {
    fn down(&mut self, key: Key) {
        self.closed |= self.bit(key);
        // A contact that closes wakes the chip.
        if self.contacts.is_at_rest() && self.away.is_none() {
            self.next = self.next.min(self.now);
        }
        let now = self.now;
        self.go(now);
    }

    fn up(&mut self, key: Key) {
        // The picture may have turned since it went down.
        let bit = self.bit(key);
        self.closed &= if self.closed & bit == 0 { 0 } else { !bit };
    }

    fn wait(&mut self, milliseconds: u32) {
        let end = self.now + milliseconds;
        self.go(end);
    }

    fn now(&self) -> u32 {
        self.now
    }

    fn screen(&mut self) -> String {
        self.shell.look(0).name().to_owned()
    }

    fn reel(&mut self) -> &mut Reel {
        &mut self.reel
    }

    fn problem(&mut self) -> Option<String> {
        self.problem.take()
    }

    fn does(&mut self, act: &Act) -> Result<(), String> {
        match act {
            Act::Set(name, value) => self.set_one(&format!("{name}: {value}"))?,
            Act::Open(what) => {
                let (screen, file) =
                    if what.starts_with('/') { ("", Some(what.as_str())) } else { (what.as_str(), None) };
                self.shell.open(screen, file).map_err(|problem| format!("{what} does not open: {problem:?}"))?;
            }
            Act::Start => self.shell.start_up(self.now),
            Act::Welcome => {
                self.shell.settings.home.start = oxiflipper_ui::options::Number::near(0);
                self.shell.welcome();
            }
            Act::Event(event) => self.world.happens(event, &mut self.shell)?,
            _ => {}
        }
        // The loop hears of it now, and not when its pause is over.
        self.next = self.next.min(self.now);
        let now = self.now;
        self.go(now);
        Ok(())
    }
}

/// An app of the store, which the platform will run on the device. Until then it has a stage of its own.
pub struct Store<A: App> {
    stage: Stage<A>,
    now: u32,
    turn: Turn,
    keys: Closed,
    reel: Reel,
}

impl<A: App + 'static> Store<A> {
    pub fn new(language: Language, turn: Turn) -> Self {
        let language = match language {
            Language::English => oxiflipper_kit::Language::English,
            Language::Portuguese => oxiflipper_kit::Language::Portuguese,
        };
        let stage = Stage::new(Slot::new(oxiflipper_kit::Card::In(&[])), language, turn);
        let mut store = Self { stage, now: 0, turn, keys: 0, reel: Reel::default() };
        store.see();
        store
    }

    fn bit(&self, key: Key) -> Closed {
        let key = self.turn.pressed(key);
        KEYS.iter().position(|other| *other == key).map_or(0, |at| 1 << at)
    }

    fn see(&mut self) {
        let picture = self.stage.picture().cloned();
        let (lamp, is_lit) = (self.stage.signal(), self.stage.is_lit());
        self.reel.see(self.now, Look { picture, turn: self.turn, lamp, is_lit, keys: self.keys });
    }
}

impl<A: App + 'static> Hands for Store<A> {
    fn down(&mut self, key: Key) {
        self.keys |= self.bit(key);
        self.stage.down(key);
        self.see();
    }

    fn up(&mut self, key: Key) {
        self.keys &= !self.bit(key);
        self.stage.up(key);
        self.see();
    }

    fn wait(&mut self, milliseconds: u32) {
        const STEP: u32 = 10;
        for _ in 0..milliseconds / STEP {
            self.stage.wait(STEP);
            self.now += STEP;
            self.see();
        }
    }

    fn now(&self) -> u32 {
        self.now
    }

    fn screen(&mut self) -> String {
        A::ABOUT.id.to_owned()
    }

    fn reel(&mut self) -> &mut Reel {
        &mut self.reel
    }

    fn does(&mut self, act: &Act) -> Result<(), String> {
        match act {
            Act::Event(Event::Time(_)) => Ok(()),
            _ => Err("an app of the store has only keys and time".into()),
        }
    }
}
