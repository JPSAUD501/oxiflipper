// SPDX-License-Identifier: GPL-3.0-only

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;
use std::task::{Context, Poll};

use oxiflipper_bluetooth::{Address, Beacon, Name};
use oxiflipper_design::Signal;
use oxiflipper_findmy::{PublicKey, Tag};
use oxiflipper_ports::{
    self as ports, Charge, Folder, LastingYes, Sign, Silent, Tone, Unkept,
    finding::{Finding, Finds, How, KeyRecord, Owner},
};
use oxiflipper_second_core::{BeaconOf, LeftOn, Me, Table};

use crate::Clock;

/// The settings, for as long as the program runs.
#[derive(Clone, Default)]
pub struct Store(Rc<Kept>);

#[derive(Default)]
struct Kept {
    texts: RefCell<BTreeMap<String, Vec<u8>>>,
    is_busy: Cell<bool>,
    is_failing: Cell<bool>,
    restored: Cell<u32>,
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

    /// How often the card got the settings of a copy.
    pub fn restored(&self) -> u32 {
        self.0.restored.get()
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

/// Nobody sets anything here behind the back of the store, so it always has all of it.
impl ports::Chosen for Store {
    fn keep_now(&self) {}

    fn poll_kept(&self, _: &mut Context<'_>) -> Poll<()> {
        Poll::Ready(())
    }

    fn restored(&self) {
        self.0.restored.update(|times| times + 1);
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

/// The beacons of Bluetooth: the one by which the person finds the device, which goes on by itself as on the device, and the
/// one of an app or a script, which goes first.
#[derive(Clone)]
pub struct Beacons(Rc<Air>);

struct Air {
    store: Store,
    clock: Clock,
    battery: Battery,
    table: RefCell<Table>,
    left_on: RefCell<LeftOn>,
    /// Why the radio has none for anybody.
    broken: Cell<Option<Silent>>,
}

impl Beacons {
    pub(crate) fn new(store: Store, clock: Clock, battery: Battery) -> Self {
        let me = Me { address: Address([0x80, 0xE1, 0x26, 1, 2, 3]), name: Name::new("Flipper"), case: None };
        let left_on = RefCell::new(LeftOn::read(&store));
        Self(Rc::new(Air {
            store,
            clock,
            battery,
            table: RefCell::new(Table::new(me)),
            left_on,
            broken: Cell::default(),
        }))
    }

    /// The device starts again, and goes on with what the person left on. No app is there any more.
    pub fn restart(&self) {
        self.0.table.borrow_mut().set_beacon(BeaconOf::App, None);
        self.0.left_on.replace(LeftOn::read(&self.0.store));
        self.look();
    }

    /// Another minute began: it can be the turn of the next key, and the battery can be at another level.
    pub async fn round(&self, files: &mut ports::Files<'_>) {
        let on_card = self.0.left_on.borrow_mut().go_on(&self.0.store, ports::Clock::date(&self.0.clock));
        if let Some(place) = on_card {
            let mut record = [0; KeyRecord::LENGTH];
            let path = Folder::new("apps_data/findmy").path(KeyRecord::FILE).expect("it is a name");
            let read = async {
                let mut file = files.open(path).await?;
                files.read(&mut file, place.at, &mut record).await
            };
            if read.await.is_ok() {
                self.0.left_on.borrow_mut().take(place, &record);
            }
        }
        self.look();
    }

    /// An app takes it, or lets go.
    pub fn set_app(&self, beacon: Option<Beacon>) {
        self.0.table.borrow_mut().set_beacon(BeaconOf::App, beacon);
    }

    /// The radio cannot do it from now on.
    pub fn set_broken(&self, why: Option<Silent>) {
        self.0.broken.set(why);
    }

    /// What goes out now.
    pub fn sent(&self) -> Option<Beacon> {
        self.0.table.borrow().beacon().filter(|_| self.0.broken.get().is_none())
    }

    fn change(&self, change: impl FnOnce(&mut LeftOn)) {
        change(&mut self.0.left_on.borrow_mut());
        self.look();
    }

    fn look(&self) {
        let mut left_on = self.0.left_on.borrow_mut();
        let level = oxiflipper_findmy::Battery::of_percent(self.0.battery.0.get().percent.unwrap_or(100));
        self.0.table.borrow_mut().set_beacon(BeaconOf::Find, left_on.beacon(level));
        // As on the device, it is tried again the next time.
        let _ = left_on.keep(&self.0.store);
    }
}

/// For an app or a script.
impl ports::Beacons for Beacons {
    fn send(&self, beacon: &Beacon, _: &LastingYes) {
        self.set_app(Some(*beacon));
    }

    fn rest(&self) {
        self.set_app(None);
    }

    fn silent(&self) -> Option<Silent> {
        self.0.broken.get()
    }
}

impl Finding for Beacons {
    fn finds(&self) -> Finds {
        self.0.left_on.borrow().finds().clone()
    }

    fn silent(&self) -> Option<Silent> {
        match self.0.broken.get() {
            None | Some(Silent::CannotDoIt) if self.0.table.borrow().has_app_beacon() => Some(Silent::InUse),
            broken => broken,
        }
    }

    fn set(&self, how: How) {
        self.change(|left_on| left_on.set(how));
    }

    fn begin(&self, owner: Owner, _: &LastingYes) {
        self.change(|left_on| left_on.begin(owner));
    }

    fn end(&self, comes_back: bool) {
        self.change(|left_on| left_on.end(comes_back));
    }

    fn keep_keys(&self, keys: &[PublicKey]) -> Result<(), Unkept> {
        LeftOn::keep_keys(&self.0.store, keys)
    }

    fn replace(&self, tag: Tag, keys: u32, card: u32) {
        self.change(|left_on| left_on.replace(tag, keys, card));
    }

    fn agrees(&self, card: u32) {
        self.change(|left_on| left_on.agrees(card));
    }
}
