// SPDX-License-Identifier: GPL-3.0-only

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

use oxiflipper_bluetooth::Beacon;
use oxiflipper_design::Signal;
use oxiflipper_ports::{self as ports, Charge, LastingYes, Sign, Silent, Tone, Unkept};

/// The settings, for as long as the program runs.
#[derive(Clone, Default)]
pub struct Store(Rc<Kept>);

#[derive(Default)]
struct Kept {
    texts: RefCell<BTreeMap<String, Vec<u8>>>,
    is_busy: Cell<bool>,
    is_failing: Cell<bool>,
}

impl Store {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// Whether what is there is to be written down before anything new has room.
    pub fn set_busy(&self, is_busy: bool) {
        self.0.is_busy.set(is_busy);
    }

    /// Whether the flash takes nothing anymore. What is kept counts all the same, until the device turns off.
    pub fn set_failing(&self, is_failing: bool) {
        self.0.is_failing.set(is_failing);
    }

    /// The text that has this name.
    pub fn get(&self, name: &str) -> Option<Vec<u8>> {
        self.0.texts.borrow().get(name).cloned()
    }

    /// What another firmware left here.
    pub fn put(&self, name: &str, text: impl Into<Vec<u8>>) {
        self.0.texts.borrow_mut().insert(name.to_owned(), text.into());
    }
}

impl ports::Store for Store {
    fn show(&self, name: &str, text: &mut dyn FnMut(&[u8])) {
        if let Some(kept) = self.get(name) {
            text(&kept);
        }
    }

    fn keep(&self, name: &str, fill: &mut dyn FnMut(&mut [u8]) -> usize) -> Result<(), Unkept> {
        if self.0.is_busy.get() {
            return Err(Unkept::NotYet);
        }
        let mut text = Vec::new();
        let mut room = [0; 64];
        while let count @ 1.. = fill(&mut room) {
            text.extend_from_slice(&room[..count]);
        }
        self.put(name, text);
        Ok(())
    }

    fn free(&self) -> usize {
        12 * 1024
    }

    fn is_failing(&self) -> bool {
        self.0.is_failing.get()
    }
}

/// Keeps what was played, and the silence after it.
#[derive(Clone, Default)]
pub struct Speaker(Rc<RefCell<Vec<Option<Tone>>>>);

impl Speaker {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    pub fn played(&self) -> Vec<Option<Tone>> {
        self.0.borrow().clone()
    }

    pub fn is_sounding(&self) -> bool {
        matches!(self.0.borrow().last(), Some(Some(_)))
    }
}

impl ports::Speaker for Speaker {
    fn play(&mut self, tone: Option<Tone>) {
        self.0.borrow_mut().push(tone);
    }
}

/// Three lights with colors, and what they show.
#[derive(Clone, Default)]
pub struct Backlight(Rc<Cell<[[u8; 3]; 3]>>);

impl Backlight {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    pub fn now(&self) -> [[u8; 3]; 3] {
        self.0.get()
    }
}

impl ports::Backlight for Backlight {
    fn show(&self, colors: [[u8; 3]; 3]) {
        self.0.set(colors);
    }
}

/// Numbers that look like chance, and are the same each time, so that a test that failed fails again.
#[derive(Clone)]
pub struct Random(Rc<Cell<u64>>);

impl Random {
    pub(crate) fn new() -> Self {
        Self(Rc::new(Cell::new(1)))
    }

    /// Starts another row of numbers.
    pub fn set_seed(&self, seed: u64) {
        self.0.set(seed);
    }
}

impl ports::Random for Random {
    fn fill(&self, bytes: &mut [u8]) -> Result<(), ports::NoneLeft> {
        for bytes in bytes.chunks_mut(8) {
            // SplitMix64, by Sebastiano Vigna.
            self.0.set(self.0.get().wrapping_add(0x9e37_79b9_7f4a_7c15));
            let mut number = self.0.get();
            number = (number ^ number >> 30).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            number = (number ^ number >> 27).wrapping_mul(0x94d0_49bb_1331_11eb);
            number ^= number >> 31;
            bytes.copy_from_slice(&number.to_le_bytes()[..bytes.len()]);
        }
        Ok(())
    }
}

/// Notes every signal that the person would get.
#[derive(Clone, Default)]
pub struct Person(Rc<RefCell<Vec<Said>>>);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Said {
    Signal(Signal),
    Own(Sign),
    Quiet,
}

impl Person {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// What was said since the last time.
    pub fn take(&self) -> Vec<Said> {
        self.0.take()
    }
}

impl ports::Person for Person {
    fn signal(&self, signal: Signal) {
        self.0.borrow_mut().push(Said::Signal(signal));
    }

    fn own(&self, sign: Sign) {
        self.0.borrow_mut().push(Said::Own(sign));
    }

    fn quiet(&self) {
        self.0.borrow_mut().push(Said::Quiet);
    }
}

#[derive(Clone)]
pub struct Battery(Rc<Cell<Charge>>);

impl Battery {
    pub(crate) fn new() -> Self {
        Self(Rc::new(Cell::new(Charge { percent: Some(80), is_charging: false })))
    }

    pub fn set(&self, charge: Charge) {
        self.0.set(charge);
    }
}

impl ports::Battery for Battery {
    fn charge(&self) -> Charge {
        self.0.get()
    }
}

/// Notes the beacon that goes out.
#[derive(Clone, Default)]
pub struct Beacons(Rc<Air>);

#[derive(Default)]
struct Air {
    given: Cell<Option<Beacon>>,
    silent: Cell<Option<Silent>>,
}

impl Beacons {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// What the radio cannot do from now on, or that an app has it.
    pub fn set_silent(&self, silent: Option<Silent>) {
        self.0.silent.set(silent);
    }

    /// What goes out now.
    pub fn sent(&self) -> Option<Beacon> {
        self.0.given.get().filter(|_| self.0.silent.get().is_none())
    }
}

impl ports::Beacons for Beacons {
    fn send(&self, beacon: &Beacon, _: &LastingYes) {
        self.0.given.set(Some(*beacon));
    }

    fn rest(&self) {
        self.0.given.set(None);
    }

    fn silent(&self) -> Option<Silent> {
        self.0.silent.get()
    }
}
