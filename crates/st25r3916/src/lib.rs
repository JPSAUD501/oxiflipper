// SPDX-License-Identifier: GPL-3.0-only

//! The ST25R3916, the NFC chip of the Flipper: a [`Reader`](oxiflipper_nfc::Reader) or a
//! [`Card`](oxiflipper_nfc::Card) talks through it, or somebody waits for the field of another reader.
//!
//! None of it was tried on a device. What the chip does was read in its data sheet, DS12484 revision 8, and in Momentum,
//! whose driver runs on many of them. What only ST's own library says about it is marked where it is used.
//!
//! # What the board gives
//!
//! - The SPI, in mode 1 and at 10 MHz or less, as a [`SpiDevice`]. It is the blocking one on purpose. A transfer takes a
//!   few microseconds, less than a task needs to go to sleep and wake up, and 300 for the longest one. A future that is
//!   dropped then never leaves a transfer halfway, and dropping it can still tell the chip to rest. Waiting for the chip
//!   is what takes long, and that is asynchronous.
//! - The interrupt line and a clock, as a [`Line`].
//! - For cards, both lines as plain wires, as [`Wires`].
//!
//! # Rest
//!
//! Between two jobs the chip rests: the field is off, and so are the oscillator and the receiver. A job that ends, that
//! fails or that is dropped halfway puts it back there.
//!
//! # Time
//!
//! A card of type A answers 86 microseconds after the question, and the chip keeps that moment by itself when the answer
//! is in its FIFO by then. So a [`Radio::emulate`] belongs where nothing keeps it waiting for long, such as an executor
//! that runs in an interrupt. What comes too late goes out at the next moment that the standard allows. A reader, and
//! the wait for a field, can run anywhere.

#![no_std]
#![forbid(unsafe_code)]

mod bus;
mod card;
mod doors;
mod field;
mod load;
mod reader;
mod registers;
mod settings;
mod v;

use core::fmt;

use embedded_hal::spi::SpiDevice;
use oxiflipper_nfc::frame::LONGEST_STREAM;
use oxiflipper_nfc::{Cycles, Frame};

use bus::{Bus, Waiting};
use registers::{Command, Interrupts, Register, display, operation};

pub use doors::{Line, Moment, Wires};
pub use field::{Shining, Watching};
pub use load::Load;
/// What the chip has to know about a card before a reader comes. There is none of type B, because the chip cannot be one.
pub use oxiflipper_nfc::Front as Guise;
pub use reader::Reading;

/// Why the chip cannot go on. Whatever goes wrong with a card is not here: the reader is told about that.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fault {
    Bus,
    /// Something else answers, or nothing. It is what [`IDENTITY`] would be.
    WrongChip(u8),
    /// The crystal does not start.
    Oscillator,
    /// The chip does not say that it did what it was told to.
    Stuck,
}

/// For a log.
impl fmt::Display for Fault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Bus => "its bus does not work",
            Self::WrongChip(says) => return write!(f, "another chip says {says:#04x}"),
            Self::Oscillator => "its crystal does not start",
            Self::Stuck => "it does not do what it is told",
        })
    }
}

/// What the register of the identity says, without its last three bits, which are the revision.
pub const IDENTITY: u8 = 0b00101 << 3;
const REVISION: u8 = 0b111;

/// When the supply is below this, the regulators have to know that it is not the 5 V one. It is 3.6 V, in steps of
/// 23.4 mV.
const LOW_SUPPLY: u8 = 154;

/// The longest that the chip takes for a measurement. The data sheet says 5 ms.
const MEASURED_WITHIN: Cycles = Cycles::millis(100);
const STARTS_WITHIN: Cycles = Cycles::millis(10);

/// How often whoever waits for a reader looks whether the chip is still there. One that is gone or broken pulls no line.
const LOOK: Cycles = Cycles::millis(1000);

/// How often the line can be high with nothing to tell, before it is not the chip that holds it.
const RIDDLES: usize = 8;

/// The chip, at rest.
pub struct Radio<S: SpiDevice, L: Line> {
    bus: Bus<S>,
    line: L,
    /// The last frame that was heard.
    frame: Frame,
    /// For what goes to the FIFO and comes from it.
    room: [u8; LONGEST_STREAM],
    is_set_up: bool,
}

/// What the line rose for.
#[derive(Clone, Copy)]
struct Event<R> {
    happened: Interrupts,
    at: R,
    waiting: Waiting,
}

impl<S: SpiDevice, L: Line> Radio<S, L> {
    /// Says nothing to the chip yet.
    pub const fn new(spi: S, line: L) -> Self {
        Self { bus: Bus::new(spi), line, frame: Frame::new(), room: [0; LONGEST_STREAM], is_set_up: false }
    }

    /// Checks that the chip is there, and gets it ready for what the supply gives now. The first job does it when nobody
    /// did before. It takes a few milliseconds, so each app that needs the chip can have a radio of its own, as the
    /// battery gets low.
    pub async fn start(&mut self) -> Result<(), Fault> {
        Job(self).prepare().await
    }

    /// Waits for one of the interrupts that pull the line. Nothing is when the other moment came first.
    async fn next(&mut self, until: Moment) -> Result<Option<Event<L::Rise>>, Fault> {
        for _ in 0..RIDDLES {
            let Some(at) = self.line.rise(until).await else { return Ok(None) };
            let (happened, waiting) = self.bus.interrupts()?;
            if happened != Interrupts::NONE {
                return Ok(Some(Event { happened, at, waiting }));
            }
        }
        Err(Fault::Stuck)
    }

    /// The same for whoever waits for a reader, which may never come. Nothing is when the chip is there and had nothing to
    /// tell for a while.
    async fn attend(&mut self) -> Result<Option<Event<L::Rise>>, Fault> {
        let event = self.next(self.line.now().plus(LOOK)).await?;
        if event.is_none() {
            self.bus.identify()?;
        }
        Ok(event)
    }

    /// Starts the oscillator and whatever else is asked for.
    async fn turn_on(&mut self, parts: u8) -> Result<(), Fault> {
        self.bus.listen_for(Interrupts::OSCILLATOR)?;
        self.bus.write(Register::Operation, &[operation::ON | parts])?;
        // As a card, the chip starts it by itself when a field comes. It can have said so together with that, and says it
        // only once. What it says first can also be about the job before, which was dropped while this went on.
        let until = self.line.now().plus(STARTS_WITHIN);
        while !self.is_running()? {
            if self.next(until).await?.is_none() && !self.is_running()? {
                return Err(Fault::Oscillator);
            }
        }
        Ok(())
    }

    fn is_running(&mut self) -> Result<bool, Fault> {
        Ok(self.display()? & display::OSCILLATOR != 0)
    }

    fn display(&mut self) -> Result<u8, Fault> {
        let [display] = self.bus.read(Register::Display)?;
        Ok(display)
    }

    async fn measure(&mut self, command: Command) -> Result<(), Fault> {
        self.bus.command(command)?;
        let until = self.line.now().plus(MEASURED_WITHIN);
        self.next(until).await?.map(drop).ok_or(Fault::Stuck)
    }
}

/// Stops the chip when nobody knows what it was doing, such as after the processor started again in the middle of a job.
/// Between two jobs it rests by itself. It needs only the SPI, and takes a few microseconds.
pub fn rest(spi: impl SpiDevice) -> Result<(), Fault> {
    let mut bus = Bus::new(spi);
    bus.rest()?;
    bus.identify()?;
    let [operation] = bus.read(Register::Operation)?;
    if operation == 0 { Ok(()) } else { Err(Fault::Stuck) }
}

/// The chip at work. It rests again when this goes, whatever the reason.
struct Job<'a, S: SpiDevice, L: Line>(&'a mut Radio<S, L>);

impl<S: SpiDevice, L: Line> Job<'_, S, L> {
    /// What every job begins with. One that was dropped in here leaves it to the next.
    async fn prepare(&mut self) -> Result<(), Fault> {
        if self.0.is_set_up {
            return self.0.bus.identify();
        }
        self.set_up().await?;
        self.0.bus.rest()?;
        self.0.is_set_up = true;
        Ok(())
    }

    async fn set_up(&mut self) -> Result<(), Fault> {
        let radio = &mut *self.0;
        radio.bus.command(Command::SetDefault)?;
        radio.bus.write(Register::Operation, &[0])?;
        radio.bus.allow_full_heat()?;
        // No clock for the processor, which has its own. The pins of the chip are strong, because the wires are fast.
        const STRONG: u8 = 0x04;
        radio.bus.write(Register::Pins, &[0x07, STRONG])?;
        radio.bus.identify()?;
        settings::prepare(&mut radio.bus)?;
        radio.bus.interrupts()?;

        radio.turn_on(0).await?;
        radio.bus.listen_for(Interrupts::DONE)?;
        radio.measure(Command::MeasureSupply).await?;
        let [supply] = radio.bus.read(Register::Converter)?;
        radio.bus.write(Register::Pins, &[0x07, STRONG | u8::from(supply < LOW_SUPPLY) << 7])?;
        // The chip only looks for the best voltage after somebody else set one.
        radio.bus.write(Register::Regulators, &[0x80])?;
        radio.bus.write(Register::Regulators, &[0x00])?;
        radio.measure(Command::AdjustRegulators).await
    }
}

impl<S: SpiDevice, L: Line> Drop for Job<'_, S, L> {
    fn drop(&mut self) {
        // Nobody is left who could do something about a bus that fails now. The next job finds out.
        let _ = self.0.bus.rest();
    }
}
