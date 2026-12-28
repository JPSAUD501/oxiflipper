// SPDX-License-Identifier: GPL-3.0-only

//! The parts of the device that `oxiflipper-pretend` has in another way, or not at all.

use std::cell::Cell;

use oxiflipper_codes::Cipher;
use oxiflipper_ports as ports;
use oxiflipper_pretend as pretend;
use oxiflipper_rescue::{Flash, NotWritten, PAGE, Page, Piece, Torn};
use oxiflipper_storage::{Block, Blocks, Error, Fault};

/// How long a card takes to begin with something, and then for each block, in microseconds. Assumed: a card that is
/// neither good nor bad, on a bus of 16 MHz.
const BEGINS: u32 = 600;
const READS: u32 = 300;
/// The same to write.
const BEGINS_TO_WRITE: u32 = 3_000;
const WRITES: u32 = 400;

/// The card of the device, at the speed of a real one. A call is done at once, and what it took is waited for before the
/// next one.
pub struct Slow {
    card: pretend::Card,
    clock: pretend::Clock,
    /// In microseconds.
    owed: Cell<u32>,
}

impl Slow {
    pub const fn new(card: pretend::Card, clock: pretend::Clock) -> Self {
        Self { card, clock, owed: Cell::new(0) }
    }

    fn take(&self, microseconds: u32) {
        self.owed.set(self.owed.get() + microseconds);
    }
}

impl Blocks for Slow {
    fn lend(&self) -> impl Future<Output = Result<impl Sized + use<>, Error>> + use<> {
        // The clock counts milliseconds, and most of what a card does takes less.
        let owed = self.owed.get();
        self.owed.set(owed % 1_000);
        let clock = self.clock.clone();
        async move {
            if owed >= 1_000 {
                let clock: &dyn ports::Clock = &clock;
                clock.sleep(u64::from(owed / 1_000)).await;
            }
            Ok(())
        }
    }

    fn start(&mut self) -> Result<(), Fault> {
        self.take(BEGINS);
        self.card.start()
    }

    fn count(&self) -> u32 {
        self.card.count()
    }

    fn read(&mut self, first: u32, into: &mut [Block]) -> Result<(), Fault> {
        self.take(BEGINS + READS * into.len() as u32);
        self.card.read(first, into)
    }

    fn write(&mut self, first: u32, from: &[Block]) -> Result<(), Fault> {
        self.take(BEGINS_TO_WRITE + WRITES * from.len() as u32);
        self.card.write(first, from)
    }

    fn zero(&mut self, first: u32, count: u32) -> Result<(), Fault> {
        self.take(BEGINS_TO_WRITE + WRITES * count);
        self.card.zero(first, count)
    }
}

/// The card here has no keys of makers.
pub struct NoKeys;

impl Cipher for NoKeys {
    fn decrypt(&mut self, block: [u32; 4]) -> [u32; 4] {
        block
    }

    fn encrypt(&mut self, block: [u32; 4]) -> [u32; 4] {
        block
    }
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
