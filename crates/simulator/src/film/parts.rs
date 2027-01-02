// SPDX-License-Identifier: GPL-3.0-only

//! The parts of the device that `oxiflipper-pretend` has in another way, or not at all.

use std::cell::RefCell;

use oxiflipper_codes::Cipher;
use oxiflipper_ports as ports;
use oxiflipper_pretend as pretend;
use oxiflipper_rescue::{Flash, NotWritten, PAGE, Page, Piece, Torn};
use oxiflipper_storage::{Block, Blocks, Fault};

/// How long a card takes to begin with something, and then for each block, in microseconds. Assumed: a card that is
/// neither good nor bad, on a bus of 16 MHz.
const BEGINS: u32 = 600;
const READS: u32 = 300;
/// The same to write.
const BEGINS_TO_WRITE: u32 = 3_000;
const WRITES: u32 = 400;

thread_local! {
    /// What the last call took in microseconds, and the clock that it is waited for with.
    static OWED: RefCell<Option<(pretend::Clock, u32)>> = const { RefCell::new(None) };
}

/// The card of the device, at the speed of a real one. A call is done at once, and what it took is waited for before the
/// next one.
pub struct Slow {
    card: pretend::Card,
}

impl Slow {
    /// From here on it is this clock that a card is waited for with: each film has its own.
    pub fn new(card: pretend::Card, clock: pretend::Clock) -> Self {
        OWED.set(Some((clock, 0)));
        Self { card }
    }

    fn take(microseconds: u32) {
        OWED.with_borrow_mut(|owed| {
            if let Some((_, owed)) = owed {
                *owed += microseconds;
            }
        });
    }
}

impl Blocks for Slow {
    async fn run(work: &mut dyn FnMut()) {
        // The clock counts milliseconds, and most of what a card does takes less.
        let owed = OWED.with_borrow_mut(|owed| {
            owed.as_mut().map(|(clock, owed)| (clock.clone(), core::mem::replace(owed, *owed % 1_000) / 1_000))
        });
        if let Some((clock, owed @ 1..)) = owed {
            let clock: &dyn ports::Clock = &clock;
            clock.sleep(owed.into()).await;
        }
        work();
    }

    fn start(&mut self) -> Result<(), Fault> {
        Self::take(BEGINS);
        self.card.start()
    }

    fn count(&self) -> u32 {
        self.card.count()
    }

    fn read(&mut self, first: u32, into: &mut [Block]) -> Result<(), Fault> {
        Self::take(BEGINS + READS * into.len() as u32);
        self.card.read(first, into)
    }

    fn write(&mut self, first: u32, from: &[Block]) -> Result<(), Fault> {
        Self::take(BEGINS_TO_WRITE + WRITES * from.len() as u32);
        self.card.write(first, from)
    }

    fn zero(&mut self, first: u32, count: u32) -> Result<(), Fault> {
        Self::take(BEGINS_TO_WRITE + WRITES * count);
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
