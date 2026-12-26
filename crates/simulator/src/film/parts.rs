// SPDX-License-Identifier: GPL-3.0-only

//! The parts of the device that `oxiflipper-pretend` has in another way, or not at all.

use std::cell::{Cell, RefCell};
use std::convert::Infallible;
use std::future::{pending, poll_fn};
use std::task::Poll;

use oxiflipper_ibutton::{Dallas, Exchange, Host, Job, Rom, Slave, Speed};
use oxiflipper_ports::{self as ports, Answering, Contact, Ear, Late, WakerSlot, contact::Pull};
use oxiflipper_pretend as pretend;
use oxiflipper_rescue::{Flash, NotWritten, PAGE, Page, Piece, Torn};
use oxiflipper_signal::{Level, Pulse};
use oxiflipper_storage::{Block, Blocks, Fault};
use oxiflipper_subghz::Cipher;

/// How long a card takes to begin with something, and then for each block, in microseconds. Assumed: a card that is
/// neither good nor bad, on a bus of 16 MHz.
const BEGINS: u32 = 600;
const READS: u32 = 300;
/// The same to write.
const BEGINS_TO_WRITE: u32 = 3_000;
const WRITES: u32 = 400;

/// The card of the device, at the speed of a real one.
pub struct Slow {
    card: pretend::Card,
    clock: pretend::Clock,
    /// The clock counts milliseconds, and most of what a card does takes less.
    owed: u32,
}

impl Slow {
    pub const fn new(card: pretend::Card, clock: pretend::Clock) -> Self {
        Self { card, clock, owed: 0 }
    }

    async fn take(&mut self, microseconds: u32) {
        self.owed += microseconds;
        let whole = u64::from(self.owed / 1_000);
        self.owed %= 1_000;
        if whole > 0 {
            let clock: &dyn ports::Clock = &self.clock;
            clock.sleep(whole).await;
        }
    }
}

impl Blocks for Slow {
    async fn start(&mut self) -> Result<(), Fault> {
        self.take(BEGINS).await;
        self.card.start().await
    }

    fn count(&self) -> u32 {
        self.card.count()
    }

    async fn read(&mut self, first: u32, into: &mut [Block]) -> Result<(), Fault> {
        self.take(BEGINS + READS * into.len() as u32).await;
        self.card.read(first, into).await
    }

    async fn write(&mut self, first: u32, from: &[Block]) -> Result<(), Fault> {
        self.take(BEGINS_TO_WRITE + WRITES * from.len() as u32).await;
        self.card.write(first, from).await
    }

    async fn zero(&mut self, first: u32, count: u32) -> Result<(), Fault> {
        self.take(BEGINS_TO_WRITE + WRITES * count).await;
        self.card.zero(first, count).await
    }
}

/// The card here has no keys of makers.
pub struct NoKeys;

impl Cipher for NoKeys {
    fn decrypt(&mut self, block: [u32; 4]) -> [u32; 4] {
        block
    }
}

/// A key that somebody holds to the pins.
struct Held(Slave<'static>);

impl Answering for Held {
    fn answer(&self) -> Option<u32> {
        self.0.answer()
    }

    fn rose(&mut self, low: u32) -> Option<(u32, u32)> {
        self.0.rose(low).map(|hold| (hold.after, hold.low))
    }

    fn is_fast(&self) -> bool {
        self.0.is_fast()
    }
}

/// What is held to the pins for contact keys.
#[derive(Default)]
pub struct Pins {
    key: RefCell<Option<Held>>,
    /// A reader asks the device for its number.
    asks: Cell<bool>,
    waker: WakerSlot,
}

impl Pins {
    /// Puts a key there that has only a number, or takes away what is there.
    pub fn hold(&self, rom: Option<Rom>) -> Result<(), String> {
        let slave = rom.map(|rom| Slave::new(Dallas::of(rom), &mut []).ok_or("this kind of key has a memory, too"));
        *self.key.borrow_mut() = slave.transpose()?.map(Held);
        Ok(())
    }

    pub fn ask(&self) {
        self.asks.set(true);
        self.waker.wake();
    }
}

/// The wire between both, for one work at a time.
pub struct Wire<'p> {
    pub pins: &'p Pins,
    pub ear: pretend::Ear,
}

impl Contact for Wire<'_> {
    async fn pull(&mut self, now: Pull) -> bool {
        match &mut *self.pins.key.borrow_mut() {
            Some(key) => pull(key, now),
            None => true,
        }
    }

    async fn be<K: Answering + Send>(&mut self, _: &impl ports::Permit, key: &mut K) -> Infallible {
        poll_fn(|cx| {
            self.pins.waker.register(cx.waker());
            if self.pins.asks.take() {
                // What a door does first: which key is there?
                const WHO: u8 = 0x33;
                let mut host = Host::new(Exchange::new(Speed::Regular).send(&[WHO]).read(8));
                ask(&mut host, key);
            }
            Poll::Pending
        })
        .await
    }

    async fn talk(&mut self, _: &impl ports::Permit, _: &mut impl Iterator<Item = Pulse>) -> Result<(), Late> {
        pending().await
    }

    fn ear(&mut self) -> &mut dyn Ear {
        &mut self.ear
    }
}

fn ask<J: Job>(host: &mut Host<J>, key: &mut impl Answering) {
    while let Some(slot) = host.slot() {
        let is_high = pull(key, Pull { low: slot.low, look: slot.look, rest: slot.rest });
        host.saw(if is_high { Level::High } else { Level::Low });
    }
}

/// Pulls the wire once with this key on it, and says whether it was high at the look.
fn pull(key: &mut impl Answering, Pull { low, look, .. }: Pull) -> bool {
    if low == 0 {
        return true;
    }
    let is_low_for = key.answer().unwrap_or(0).max(low);
    let held = key.rose(is_low_for).map(|(after, low)| is_low_for + after..is_low_for + after + low);
    if let Some(held) = &held {
        key.rose(held.end - held.start);
    }
    let look = low + look.unwrap_or(0);
    look >= is_low_for && held.is_none_or(|held| !held.contains(&look))
}

/// The flash of the chip, for the updater.
pub struct Chip(Vec<u8>);

impl Chip {
    pub fn new(image: &[u8]) -> Self {
        let mut bytes = image.to_vec();
        bytes.resize(usize::from(Page::COUNT) * PAGE, 0xff);
        Self(bytes)
    }

    fn place(page: Page) -> usize {
        (page.address() - Page::START) as usize
    }
}

impl Flash for Chip {
    fn end(&self) -> u8 {
        Page::COUNT
    }

    fn read(&mut self, page: Page, from: usize, into: &mut [u8]) -> Result<(), Torn> {
        let at = Self::place(page) + from;
        into.copy_from_slice(&self.0[at..at + into.len()]);
        Ok(())
    }

    fn erase(&mut self, page: Page) -> Result<(), NotWritten> {
        let at = Self::place(page);
        self.0[at..at + PAGE].fill(0xff);
        Ok(())
    }

    fn write(&mut self, page: Page, piece: usize, bytes: &Piece) -> Result<(), NotWritten> {
        let at = Self::place(page) + piece * bytes.len();
        self.0[at..at + bytes.len()].copy_from_slice(bytes);
        Ok(())
    }
}
