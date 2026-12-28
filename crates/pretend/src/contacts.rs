// SPDX-License-Identifier: GPL-3.0-only

use std::cell::{RefCell, RefMut};
use std::convert::Infallible;
use std::future::{pending, poll_fn};
use std::rc::Rc;
use std::task::Poll;

use oxiflipper_ibutton::{Dallas, Exchange, Host, Job, Key, Rom, Slave, Speed};
use oxiflipper_ports::{self as ports, Answering, Contact, Fault, Hold, Late, Permit, contact::Pull};
use oxiflipper_signal::{Level, Pulse};

use crate::Ear;

/// The pins for contact keys. A test holds keys to them, and is the reader when the device is a key.
///
/// Nothing on the wire takes any time, so what waits is only what the jobs wait for by the clock.
#[derive(Clone)]
pub struct Contacts {
    pins: Rc<RefCell<AtPins>>,
    /// The keys that talk by themselves are heard with the same ear as light.
    ear: Ear,
}

/// What is at the pins, and what came of it.
#[derive(Default)]
pub struct AtPins {
    pub keys: Vec<HeldKey>,
    /// The keys are taken away after so many more pulls.
    pub leaves_after: Option<usize>,
    /// The ones that were taken away like that.
    pub taken: Vec<HeldKey>,
    /// A reader asks the device for its number that often.
    pub asks: usize,
    /// What a reader got.
    pub read: Vec<Rom>,
    /// What went out by itself.
    pub said: Vec<Pulse>,
    /// What talks by itself runs dry after so many more pulses, as if something had held up the processor.
    pub late_after: Option<usize>,
    /// Why there are no 5 V.
    pub fault: Option<Fault>,
    is_key: bool,
}

/// Something that is held to the pins and answers there.
pub struct HeldKey {
    slave: Slave<'static>,
    /// It takes the number that is written as onto an RW1990: 0xD5, and then each bit upside down.
    is_blank: bool,
    bits: Vec<bool>,
}

impl HeldKey {
    /// # Panics
    ///
    /// When the memory is not as much as a key with this number has.
    pub fn new(rom: Rom, memory: &[u8]) -> Self {
        let memory: &'static mut [u8] = Box::leak(memory.into());
        Self {
            slave: Slave::new(Dallas::of(rom), memory).expect("all of its memory"),
            is_blank: false,
            bits: Vec::new(),
        }
    }

    /// It has this number until another one is written.
    ///
    /// # Panics
    ///
    /// When a key with this number has a memory.
    pub fn blank(rom: Rom) -> Self {
        Self { is_blank: true, ..Self::new(rom, &[]) }
    }

    pub fn rom(&self) -> Rom {
        let Key::Dallas(key) = self.slave.key() else { unreachable!("it was made of one") };
        key.rom
    }

    pub const fn memory(&self) -> &[u8] {
        self.slave.memory()
    }
}

impl Answering for HeldKey {
    fn answer(&self) -> Option<u32> {
        self.slave.answer()
    }

    fn rose(&mut self, low: u32) -> Option<Hold> {
        const RESET: u32 = 136;
        // What it says itself after that.
        const PRESENCE: u32 = 100;
        if low >= RESET {
            self.bits.clear();
        } else if low < PRESENCE {
            self.bits.push(low <= 20);
        }
        let hold = self.slave.rose(low);
        let bytes: Vec<u8> =
            self.bits.chunks(8).map(|bits| bits.iter().rev().fold(0, |byte, bit| byte << 1 | u8::from(*bit))).collect();
        if let ([0xD5, rom @ ..], true, 72) = (bytes.as_slice(), self.is_blank, self.bits.len()) {
            let rom: [u8; 8] = rom.try_into().expect("eight of them");
            *self = Self::blank(Rom(rom.map(|byte| !byte)));
        }
        hold
    }

    fn missed(&mut self) {
        self.slave.missed();
    }

    fn is_fast(&self) -> bool {
        self.slave.is_fast()
    }
}

/// Pulls the wire once, with all of these on it.
fn pull(keys: &mut [&mut dyn Answering], Pull { low, look, .. }: Pull) -> bool {
    if low == 0 {
        return true;
    }
    let is_low_for = keys.iter().filter_map(|key| key.answer()).fold(low, u32::max);
    let holds: Vec<_> = keys.iter_mut().filter_map(|key| key.rose(is_low_for)).collect();
    let from = is_low_for + holds.iter().map(|hold| hold.after).min().unwrap_or(0);
    let to = is_low_for + holds.iter().map(|hold| hold.after + hold.low).max().unwrap_or(0);
    if to > from {
        keys.iter_mut().for_each(|key| assert_eq!(key.rose(to - from), None));
    }
    let look = low + look.unwrap_or(0);
    look >= is_low_for && !(from..to).contains(&look)
}

/// A reader talks to the key that the device is, and to all that are held to the same pins.
fn run<J: Job>(host: &mut Host<J>, key: &mut impl Answering, held: &mut [HeldKey]) {
    while let Some(slot) = host.slot() {
        let mut keys: Vec<&mut dyn Answering> = vec![&mut *key];
        keys.extend(held.iter_mut().map(|key| key as _));
        let is_high = pull(&mut keys, Pull { low: slot.low, look: slot.look, rest: slot.rest });
        host.saw(if is_high { Level::High } else { Level::Low });
    }
}

impl Contacts {
    pub(crate) fn new(ear: Ear) -> Self {
        Self { pins: Rc::default(), ear }
    }

    pub fn pins(&self) -> RefMut<'_, AtPins> {
        self.pins.borrow_mut()
    }

    /// Whether the device is a key for a reader now.
    pub fn is_key(&self) -> bool {
        self.pins.borrow().is_key
    }

    fn be_key(&self) -> Being {
        self.pins().is_key = true;
        Being(self.pins.clone())
    }
}

struct Being(Rc<RefCell<AtPins>>);

impl Drop for Being {
    fn drop(&mut self) {
        self.0.borrow_mut().is_key = false;
    }
}

impl Contact for Contacts {
    async fn pull(&mut self, now: Pull) -> bool {
        let pins = &mut *self.pins();
        if let Some(left) = &mut pins.leaves_after {
            match left.checked_sub(1) {
                Some(less) => *left = less,
                None => {
                    pins.taken = std::mem::take(&mut pins.keys);
                    pins.leaves_after = None;
                }
            }
        }
        let mut keys: Vec<&mut dyn Answering> = pins.keys.iter_mut().map(|key| key as _).collect();
        pull(&mut keys, now)
    }

    async fn be<K: Answering + Send>(&mut self, _: &impl Permit, key: &mut K) -> Infallible {
        let _being = self.be_key();
        poll_fn(|_| {
            let mut pins = self.pins();
            for _ in 0..std::mem::take(&mut pins.asks) {
                let mut host = Host::new(Exchange::new(Speed::Regular).send(&[0x33]).read(8));
                run(&mut host, key, &mut pins.keys);
                let got = host.outcome().and_then(Option::as_ref).expect("it answers");
                pins.read.push(Rom(*got.first_chunk().expect("eight bytes")));
            }
            Poll::Pending
        })
        .await
    }

    async fn talk(&mut self, _: &impl Permit, pulses: &mut impl Iterator<Item = Pulse>) -> Result<(), Late> {
        let _being = self.be_key();
        let late_after = self.pins().late_after.take();
        self.pins().said.extend(pulses.take(late_after.unwrap_or(200)));
        match late_after {
            Some(_) => Err(Late),
            None => pending().await,
        }
    }

    fn ear(&mut self) -> &mut dyn ports::Ear {
        &mut self.ear
    }

    fn fault(&self) -> Option<Fault> {
        self.pins.borrow().fault
    }
}
