// SPDX-License-Identifier: GPL-3.0-only

//! The parts of the device that `oxiflipper-pretend` has in another way, or not at all.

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
