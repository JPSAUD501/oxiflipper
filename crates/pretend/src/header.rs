// SPDX-License-Identifier: GPL-3.0-only

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, VecDeque};
use std::rc::Rc;
use std::task::{Context, Poll};

use oxiflipper_ports::{
    self as ports, BridgeNews, Broken, Connected, DoorCode, Drives, Fault, HeardByte, Holder, ModuleEnd, NoAnswer, Pin,
    PinSet, Pull, SerialLine, Supply, Taken, Use, WakerSlot,
};

/// The header, and what a test wires to it.
#[derive(Clone)]
pub struct Header {
    pub pins: Pins,
    pub power: Power,
    pub wires: Wires,
    pub bridge: Bridge,
    pub ear: SerialEar,
    pub reader: DoorReader,
    pub modules: Modules,
}

impl Default for Header {
    fn default() -> Self {
        let power = Power::default();
        let wired = Wired { is_low_rail_off: power.is_low_rail_off.clone(), ..Wired::default() };
        Self {
            pins: Pins(Rc::new(wired)),
            power,
            wires: Wires::default(),
            bridge: Bridge::default(),
            ear: SerialEar::default(),
            reader: DoorReader::default(),
            modules: Modules::default(),
        }
    }
}

impl Header {
    /// Whether nobody has any of its pins.
    pub fn is_free(&self) -> bool {
        let places = [&self.pins.0.place, &self.wires.0.place, &self.bridge.0.place];
        places.into_iter().chain([&self.ear.0.place, &self.reader.0.place]).all(|place| !place.is_taken.get())
    }
}

/// Who has a part of the header.
#[derive(Default)]
struct Place {
    /// Something else than a job.
    other: RefCell<Option<Taken>>,
    is_taken: Cell<bool>,
}

impl Place {
    fn take(&self, takes_over: bool) -> Result<(), Taken> {
        assert!(!self.is_taken.get(), "two have it at once");
        if takes_over {
            *self.other.borrow_mut() = None;
        }
        if let Some(other) = &*self.other.borrow() {
            return Err(other.clone());
        }
        self.is_taken.set(true);
        Ok(())
    }
}

/// Things that wait until a job takes them.
struct Queue<T> {
    things: RefCell<VecDeque<T>>,
    taker: WakerSlot,
}

impl<T> Default for Queue<T> {
    fn default() -> Self {
        Self { things: RefCell::default(), taker: WakerSlot::new() }
    }
}

impl<T> Queue<T> {
    fn put(&self, thing: T) {
        self.things.borrow_mut().push_back(thing);
        self.taker.wake();
    }

    fn poll(&self, cx: &mut Context<'_>) -> Poll<T> {
        self.taker.register(cx.waker());
        self.things.borrow_mut().pop_front().map_or(Poll::Pending, Poll::Ready)
    }
}

/// The pins one by one.
#[derive(Clone, Default)]
pub struct Pins(Rc<Wired>);

#[derive(Default)]
struct Wired {
    place: Place,
    taken: Cell<PinSet>,
    drives: Cell<[Option<Drives>; PINS]>,
    pulls: Cell<[Pull; PINS]>,
    outside: Cell<[Option<bool>; PINS]>,
    volts: Cell<u16>,
    changes: Cell<u32>,
    stays: RefCell<VecDeque<u32>>,
    /// 3.3 V is off.
    is_low_rail_off: Rc<Cell<bool>>,
}

const PINS: usize = Pin::ALL.len() + Pin::RESERVED.len();

impl Pins {
    /// Something else has them.
    pub fn use_by(&self, taken: Taken) {
        *self.0.place.other.borrow_mut() = Some(taken);
    }

    /// Something on the wire holds the pin at this level, whoever drives it.
    pub fn hold(&self, pin: Pin, level: Option<bool>) {
        let mut outside = self.0.outside.get();
        if outside[pin as usize] != level {
            self.0.changes.set(self.0.changes.get() + 1);
        }
        outside[pin as usize] = level;
        self.0.outside.set(outside);
    }

    /// The same, after so many microseconds at the other level.
    pub fn hold_after(&self, microseconds: u32, pin: Pin, level: bool) {
        self.hold(pin, Some(level));
        self.0.stays.borrow_mut().push_back(microseconds);
    }

    /// In hundredths of a volt, on every pin that can be measured.
    pub fn set_volts(&self, volts: u16) {
        self.0.volts.set(volts);
    }

    pub fn drives(&self, pin: Pin) -> Option<Drives> {
        self.0.drives.get()[pin as usize]
    }
}

impl ports::Pins for Pins {
    fn uses(&self) -> [Use; Pin::PLACES] {
        let mut uses = [Use::Free; Pin::PLACES];
        for ground in [8, 11, 18] {
            uses[ground - 1] = Use::Ground;
        }
        uses[9 - 1] = if self.0.is_low_rail_off.get() { Use::Off } else { Use::On };
        for pin in Pin::ALL.into_iter().chain(Pin::RESERVED) {
            uses[usize::from(pin.number()) - 1] = match self.drives(pin) {
                None if self.0.place.other.borrow().is_some() => Use::InUse,
                None => Use::Free,
                Some(Drives::High) => Use::High,
                Some(Drives::Low) => Use::Low,
                Some(Drives::Wave { .. }) => Use::Wave,
            };
        }
        uses
    }

    fn user(&self) -> Option<Holder> {
        self.0.place.other.borrow().as_ref().map(|taken| taken.by.clone())
    }

    fn take(&mut self, pins: PinSet, takes_over: bool) -> Result<(), Taken> {
        self.0.place.take(takes_over)?;
        self.0.taken.set(pins);
        Ok(())
    }

    fn drive(&mut self, pin: Pin, to: Drives) {
        assert!(self.0.taken.get() & pin.bit() != 0, "nobody took this pin");
        let mut drives = self.0.drives.get();
        drives[pin as usize] = Some(to);
        self.0.drives.set(drives);
    }

    fn listen(&mut self, pin: Pin, pull: Pull) {
        assert!(self.0.taken.get() & pin.bit() != 0, "nobody took this pin");
        let mut pulls = self.0.pulls.get();
        pulls[pin as usize] = pull;
        self.0.pulls.set(pulls);
        self.0.changes.set(0);
        self.0.stays.borrow_mut().clear();
    }

    fn is_high(&self, pin: Pin) -> bool {
        let driven = match self.drives(pin) {
            Some(Drives::High) => true,
            Some(Drives::Low | Drives::Wave { .. }) => false,
            None => self.0.pulls.get()[pin as usize] == Pull::Up,
        };
        self.0.outside.get()[pin as usize].unwrap_or(driven)
    }

    fn changes(&self, _: Pin) -> u32 {
        self.0.changes.get()
    }

    fn stays(&mut self, _: Pin, into: &mut [u32]) -> usize {
        let mut stays = self.0.stays.borrow_mut();
        let count = into.len().min(stays.len());
        into.iter_mut().zip(stays.drain(..count)).for_each(|(place, stay)| *place = stay);
        count
    }

    fn poll_volts(&mut self, _: &mut Context<'_>, pin: Pin) -> Poll<Option<u16>> {
        Poll::Ready(pin.measures().then_some(self.0.volts.get()))
    }

    fn rest(&mut self) {
        self.0.place.is_taken.set(false);
        self.0.taken.set(0);
        self.0.drives.set([None; PINS]);
        self.0.pulls.set([Pull::None; PINS]);
    }
}

/// 5 V on pin 1, and 3.3 V on pin 9.
#[derive(Clone, Default)]
pub struct Power {
    /// 5 V, and what is wrong with it.
    supply: Rc<Cell<(Supply, Option<Fault>)>>,
    is_low_rail_off: Rc<Cell<bool>>,
    turns: Rc<Cell<u32>>,
}

impl Power {
    /// What is wrong from now on. It goes off when it is on.
    pub fn fail(&self, fault: Option<Fault>) {
        let supply = match (self.supply.get().0, fault) {
            (Supply::On, Some(fault)) => Supply::Failed(fault),
            (supply, _) => supply,
        };
        self.supply.set((supply, fault));
    }

    pub fn has_low_rail(&self) -> bool {
        !self.is_low_rail_off.get()
    }

    pub fn is_on(&self) -> bool {
        self.supply.get().0 == Supply::On
    }

    /// How often it was turned on.
    pub fn turns(&self) -> u32 {
        self.turns.get()
    }
}

impl ports::Power for Power {
    fn supply(&self) -> Supply {
        self.supply.get().0
    }

    fn poll_on(&mut self, _: &mut Context<'_>) -> Poll<Result<(), Fault>> {
        let (_, fault) = self.supply.get();
        self.turns.set(self.turns.get() + 1);
        self.supply.set((fault.map_or(Supply::On, Supply::Failed), fault));
        Poll::Ready(fault.map_or(Ok(()), Err))
    }

    fn turn_off(&mut self) {
        self.supply.set((Supply::Off, self.supply.get().1));
    }

    fn poll_volts(&mut self, _: &mut Context<'_>) -> Poll<Option<u16>> {
        Poll::Ready(Some(if self.is_on() { 508 } else { 0 }))
    }

    fn set_low_rail(&mut self, is_on: bool) {
        self.is_low_rail_off.set(!is_on);
    }
}

/// The two wires of I2C, with chips that are all registers.
#[derive(Clone, Default)]
pub struct Wires(Rc<Chips>);

#[derive(Default)]
struct Chips {
    place: Place,
    /// By their addresses, with the register where each of them is.
    chips: RefCell<BTreeMap<u8, (usize, Vec<u8>)>>,
    is_low: Cell<bool>,
}

impl Wires {
    pub fn plug(&self, address: u8, registers: impl Into<Vec<u8>>) {
        self.0.chips.borrow_mut().insert(address, (0, registers.into()));
    }

    pub fn unplug(&self, address: u8) {
        self.0.chips.borrow_mut().remove(&address);
    }

    /// Nothing pulls them up.
    pub fn set_low(&self, is_low: bool) {
        self.0.is_low.set(is_low);
    }

    pub fn registers(&self, address: u8) -> Option<Vec<u8>> {
        self.0.chips.borrow().get(&address).map(|(_, registers)| registers.clone())
    }
}

impl ports::Wires for Wires {
    fn take(&mut self, takes_over: bool) -> Result<(), Taken> {
        self.0.place.take(takes_over)
    }

    fn poll_talk(
        &mut self,
        _: &mut Context<'_>,
        address: u8,
        gives: &[u8],
        into: &mut [u8],
    ) -> Poll<Result<(), NoAnswer>> {
        if self.0.is_low.get() {
            return Poll::Ready(Err(NoAnswer::LinesLow));
        }
        let mut chips = self.0.chips.borrow_mut();
        let Some((at, registers)) = chips.get_mut(&address) else { return Poll::Ready(Err(NoAnswer::Nobody)) };
        // A large memory takes two bytes for the number of a register.
        let (number, bytes) = gives.split_at(gives.len().min(if registers.len() > 256 { 2 } else { 1 }));
        if !number.is_empty() {
            *at = number.iter().fold(0, |at, byte| at << 8 | usize::from(*byte));
        }
        let count = registers.len();
        for byte in bytes {
            registers[*at % count] = *byte;
            *at += 1;
        }
        for byte in into {
            *byte = registers[*at % count];
            *at += 1;
        }
        Poll::Ready(Ok(()))
    }

    fn rest(&mut self) {
        self.0.place.is_taken.set(false);
    }
}

/// The adapter from serial to USB.
#[derive(Clone, Default)]
pub struct Bridge(Rc<Adapter>);

#[derive(Default)]
struct Adapter {
    place: Place,
    how: Cell<Option<ports::Bridge>>,
    news: Queue<BridgeNews>,
    sent: RefCell<Vec<u8>>,
}

impl Bridge {
    pub fn use_by(&self, taken: Taken) {
        *self.0.place.other.borrow_mut() = Some(taken);
    }

    /// Something went through, or the computer changed.
    pub fn say(&self, news: BridgeNews) {
        self.0.news.put(news);
    }

    /// All that the device itself sent to the pin.
    pub fn sent(&self) -> Vec<u8> {
        self.0.sent.borrow().clone()
    }

    /// How it works, while it does.
    pub fn how(&self) -> Option<ports::Bridge> {
        self.0.how.get()
    }
}

impl ports::SerialBridge for Bridge {
    fn begin(&mut self, how: &ports::Bridge, takes_over: bool) -> Result<(), Taken> {
        self.0.place.take(takes_over)?;
        self.0.how.set(Some(*how));
        Ok(())
    }

    fn poll_news(&mut self, cx: &mut Context<'_>) -> Poll<BridgeNews> {
        self.0.news.poll(cx)
    }

    /// It takes a few at a time, as a real one does.
    fn poll_send(&mut self, _: &mut Context<'_>, bytes: &[u8]) -> Poll<usize> {
        let count = bytes.len().min(16);
        self.0.sent.borrow_mut().extend(&bytes[..count]);
        Poll::Ready(count)
    }

    fn rest(&mut self) {
        self.0.place.is_taken.set(false);
        self.0.how.set(None);
    }
}

/// A serial port of the header.
#[derive(Clone, Default)]
pub struct SerialEar(Rc<Serial>);

#[derive(Default)]
struct Serial {
    place: Place,
    line: Cell<Option<SerialLine>>,
    heard: Queue<Result<Vec<u8>, Broken>>,
    sent: RefCell<Vec<u8>>,
}

impl SerialEar {
    /// The other side sends these.
    pub fn say(&self, bytes: &[u8]) {
        self.0.heard.put(Ok(bytes.to_vec()));
    }

    pub fn spoil(&self, broken: Broken) {
        self.0.heard.put(Err(broken));
    }

    pub fn line(&self) -> Option<SerialLine> {
        self.0.line.get()
    }

    /// All that the device sent.
    pub fn sent(&self) -> Vec<u8> {
        self.0.sent.borrow().clone()
    }
}

impl ports::SerialEar for SerialEar {
    fn begin(&mut self, line: &SerialLine, takes_over: bool) -> Result<(), Taken> {
        self.0.place.take(takes_over)?;
        self.0.line.set(Some(*line));
        Ok(())
    }

    fn poll_hear(&mut self, cx: &mut Context<'_>, into: &mut [u8]) -> Poll<HeardByte> {
        self.0.heard.poll(cx).map(|heard| match heard {
            Err(broken) => HeardByte::Broken(broken),
            Ok(mut bytes) => {
                let count = bytes.len().min(into.len());
                into[..count].copy_from_slice(&bytes[..count]);
                bytes.drain(..count);
                if !bytes.is_empty() {
                    self.0.heard.things.borrow_mut().push_front(Ok(bytes));
                }
                HeardByte::Bytes(count)
            }
        })
    }

    fn poll_send(&mut self, _: &mut Context<'_>, bytes: &[u8]) -> Poll<usize> {
        self.0.sent.borrow_mut().extend(bytes);
        Poll::Ready(bytes.len())
    }

    fn rest(&mut self) {
        self.0.place.is_taken.set(false);
        self.0.line.set(None);
    }
}

/// A reader of doors.
#[derive(Clone, Default)]
pub struct DoorReader(Rc<Door>);

#[derive(Default)]
struct Door {
    place: Place,
    codes: Queue<DoorCode>,
}

impl DoorReader {
    /// Somebody shows it a card.
    pub fn show(&self, code: DoorCode) {
        self.0.codes.put(code);
    }
}

impl ports::DoorReader for DoorReader {
    fn begin(&mut self, takes_over: bool) -> Result<(), Taken> {
        self.0.place.take(takes_over)
    }

    fn poll_code(&mut self, cx: &mut Context<'_>) -> Poll<DoorCode> {
        self.0.codes.poll(cx)
    }

    fn rest(&mut self) {
        self.0.place.is_taken.set(false);
    }
}

/// The expansion modules.
#[derive(Clone, Default)]
pub struct Modules(Rc<Cell<(Option<Connected>, Option<ModuleEnd>)>>);

impl Modules {
    pub fn connect(&self, module: Connected) {
        self.0.set((Some(module), self.0.get().1));
    }

    pub fn end(&self, why: ModuleEnd) {
        self.0.set((None, Some(why)));
    }
}

impl ports::Modules for Modules {
    fn connected(&self) -> Option<Connected> {
        self.0.get().0
    }

    fn last_end(&self) -> Option<ModuleEnd> {
        self.0.get().1
    }
}
