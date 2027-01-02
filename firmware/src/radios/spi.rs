// SPDX-License-Identifier: GPL-3.0-only

//! SPI1 as each of the two chips inside wants it, and a CC1101 on the header. Those inside share the wires and nothing
//! else: the CC1101 has to be looked at between being selected and the first bit, so its driver has the bus and selects by
//! itself, and the ST25R3916 gets whole transactions. The one on the header has wires of its own.

use core::{cell::Cell, convert::Infallible, mem};

use cortex_m::peripheral::DWT;
use embassy_stm32::{
    Peri,
    gpio::{AfType, Flex, Output, OutputType, Pull, Speed},
    pac::{
        SPI1 as PART,
        spi::{regs::Cr1, vals},
    },
    peripherals::{PA5, PA6, PA7, PB3, PB4, PB5, SPI1},
    rcc,
};
use embedded_hal::{
    delay::DelayNs,
    spi::{ErrorType, Operation, SpiBus, SpiDevice},
};

use crate::turns::reset;

/// How a chip wants its bits. The part runs at 64 MHz.
#[derive(Clone, Copy)]
struct Manner {
    speed: vals::Br,
    samples: vals::Cpha,
}

/// 4 MHz. The bus has this and 8, and the CC1101 takes 6.5 at most.
const SUBGHZ: Manner = Manner { speed: vals::Br::Div16, samples: vals::Cpha::FirstEdge };
/// 8 MHz. The ST25R3916 takes 10, and this is the next lower one.
const NFC: Manner = Manner { speed: vals::Br::Div8, samples: vals::Cpha::SecondEdge };

pub struct Wires<'b> {
    pub spi: Peri<'b, SPI1>,
    pub clock: Peri<'b, PA5>,
    pub input: Peri<'b, PB4>,
    pub output: Peri<'b, PB5>,
}

impl<'b> Wires<'b> {
    pub fn for_subghz(self) -> Bus<'b> {
        self.open(SUBGHZ)
    }

    pub fn for_nfc(self) -> Bus<'b> {
        self.open(NFC)
    }

    fn open(mut self, manner: Manner) -> Bus<'b> {
        // Whoever had it before may have left it on.
        reset(&mut self.spi);
        let pins = [Flex::new(self.clock), Flex::new(self.output), Flex::new(self.input)];
        Bus::new(self.spi, pins, manner, false)
    }

    /// For the CC1101 inside and one on the header, in this order. One job has both, and talks to one at a time.
    #[expect(dead_code, reason = "no job uses the radio yet")]
    pub fn for_both(mut self, header: HeaderWires<'b>) -> (Bus<'b>, Bus<'b>) {
        // As in `open`.
        reset(&mut self.spi);
        // SAFETY: both have the same settings, and a chip is only let go after a flush, so none finds the other at work.
        let spi = unsafe { self.spi.clone_unchecked() };
        let inside = [Flex::new(self.clock), Flex::new(self.output), Flex::new(self.input)];
        let outside = [Flex::new(header.clock), Flex::new(header.output), Flex::new(header.input)];
        (Bus::new(spi, inside, SUBGHZ, true), Bus::new(self.spi, outside, SUBGHZ, true))
    }
}

pub struct HeaderWires<'b> {
    pub clock: Peri<'b, PB3>,
    pub output: Peri<'b, PA7>,
    pub input: Peri<'b, PA6>,
}

/// Without it the line from the chip goes anywhere when no chip answers, and a missing CC1101 could look ready.
const PULL: Pull = Pull::Up;

/// What the pins of both are to the part.
const SPI_1: u8 = 5;

/// The bytes go through the registers here. An answer of a card takes half a dozen short transfers in 86 microseconds, and
/// Embassy spends more on starting one than it takes on the wire.
///
/// One that sends is over as soon as the part has the last byte, as [`SpiBus`] allows. So the next one follows without a
/// gap on the wire, and `flush` waits for the end.
pub struct Bus<'b> {
    _spi: Peri<'b, SPI1>,
    _clock: Flex<'b>,
    _output: Flex<'b>,
    input: Flex<'b>,
    /// Another one is on SPI1 too. Two pins that lead into it at once would be mixed, so this one does only while its chip
    /// is talked to.
    is_shared: bool,
    /// For how many bytes that went out nobody took yet what came in.
    behind: usize,
}

impl<'b> Bus<'b> {
    fn new(spi: Peri<'b, SPI1>, pins: [Flex<'b>; 3], manner: Manner, is_shared: bool) -> Self {
        let [mut clock, mut output, input] = pins;
        // It rests low, also while nobody drives it.
        clock.set_as_af_unchecked(SPI_1, AfType::output_pull(OutputType::PushPull, Speed::VeryHigh, Pull::Down));
        output.set_as_af_unchecked(SPI_1, AfType::output(OutputType::PushPull, Speed::VeryHigh));
        let mut bus = Self { _spi: spi, _clock: clock, _output: output, input, is_shared, behind: 0 };
        bus.hear(!is_shared);
        rcc::enable_and_reset::<SPI1>();
        PART.cr2().modify(|w| {
            w.set_frxth(vals::Frxth::Quarter);
            w.set_ds(vals::Ds::Bits8);
            w.set_ssoe(true);
        });
        let mut control = Cr1(0);
        control.set_cpha(manner.samples);
        control.set_br(manner.speed);
        control.set_mstr(vals::Mstr::Master);
        control.set_ssi(true);
        control.set_ssm(true);
        control.set_spe(true);
        PART.cr1().write_value(control);
        bus
    }

    /// Whether what its chip says leads into the part.
    fn hear(&mut self, it: bool) {
        if it {
            self.input.set_as_af_unchecked(SPI_1, AfType::input(PULL));
        } else {
            self.input.set_as_input(PULL);
        }
    }

    /// Sends one byte for each that it takes in, without a gap in between.
    fn pass(&mut self, length: usize, next: impl Fn(usize) -> u8, mut take: impl FnMut(usize, u8)) {
        if self.is_shared {
            self.hear(true);
        }
        let behind = mem::take(&mut self.behind);
        let (mut sent, mut taken) = (0, 0);
        while taken < behind + length {
            let state = PART.sr().read();
            if sent < length && behind + sent - taken < ROOM {
                PART.dr8().write_value(next(sent));
                sent += 1;
            }
            if state.rxne() {
                let byte = PART.dr8().read();
                if let Some(at) = taken.checked_sub(behind) {
                    take(at, byte);
                }
                taken += 1;
            }
        }
        if self.is_shared {
            self.hear(false);
        }
    }

    /// Only sends, and is over when the part has the last byte.
    fn send(&mut self, bytes: &[u8]) {
        for byte in bytes {
            while self.behind == ROOM {
                self.catch_up();
            }
            PART.dr8().write_value(*byte);
            self.behind += 1;
            self.catch_up();
        }
    }

    /// Throws away what came in for a byte that was only sent, if it is there.
    fn catch_up(&mut self) {
        if PART.sr().read().rxne() {
            PART.dr8().read();
            self.behind -= 1;
        }
    }
}

impl Drop for Bus<'_> {
    fn drop(&mut self) {
        rcc::disable::<SPI1>();
    }
}

/// How many bytes the part keeps, both of those that go out and of those that come in. With no more than these on their way,
/// there is always a place for the next one.
const ROOM: usize = 4;

impl ErrorType for Bus<'_> {
    type Error = Infallible;
}

impl SpiBus for Bus<'_> {
    fn read(&mut self, bytes: &mut [u8]) -> Result<(), Infallible> {
        self.pass(bytes.len(), |_| 0, |at, byte| bytes[at] = byte);
        Ok(())
    }

    fn write(&mut self, bytes: &[u8]) -> Result<(), Infallible> {
        self.send(bytes);
        Ok(())
    }

    fn transfer(&mut self, read: &mut [u8], write: &[u8]) -> Result<(), Infallible> {
        let next = |at| write.get(at).copied().unwrap_or(0);
        self.pass(read.len().max(write.len()), next, |at, byte| {
            if let Some(room) = read.get_mut(at) {
                *room = byte;
            }
        });
        Ok(())
    }

    fn transfer_in_place(&mut self, bytes: &mut [u8]) -> Result<(), Infallible> {
        let bytes = Cell::from_mut(bytes).as_slice_of_cells();
        self.pass(bytes.len(), |at| bytes[at].get(), |at, byte| bytes[at].set(byte));
        Ok(())
    }

    /// Waits for the last edge of the clock, which a chip has to see before it is let go.
    fn flush(&mut self) -> Result<(), Infallible> {
        while self.behind > 0 {
            self.catch_up();
        }
        while PART.sr().read().bsy() {}
        Ok(())
    }
}

/// The ST25R3916 on the bus.
pub struct Selected<'b> {
    pub bus: Bus<'b>,
    pub select: &'b mut Output<'static>,
}

impl ErrorType for Selected<'_> {
    type Error = Infallible;
}

impl SpiDevice for Selected<'_> {
    fn transaction(&mut self, operations: &mut [Operation<'_, u8>]) -> Result<(), Infallible> {
        self.select.set_low();
        let done = operations.iter_mut().try_for_each(|operation| match operation {
            Operation::Read(bytes) => self.bus.read(bytes),
            Operation::Write(bytes) => self.bus.write(bytes),
            Operation::Transfer(read, write) => self.bus.transfer(read, write),
            Operation::TransferInPlace(bytes) => self.bus.transfer_in_place(bytes),
            Operation::DelayNs(time) => {
                self.bus.flush()?;
                DelayNs::delay_ns(&mut Pause, *time);
                Ok(())
            }
        });
        let flushed = self.bus.flush();
        self.select.set_high();
        done.and(flushed)
    }
}

/// By the cycle counter. The loop of `asm::delay` takes two or three times as long as it is asked to, and a driver that waits
/// for a chip that is gone would keep all others waiting for that.
pub struct Pause;

impl DelayNs for Pause {
    fn delay_ns(&mut self, time: u32) {
        /// Of the core, in a microsecond.
        const BEATS: u64 = 64;
        let start = DWT::cycle_count();
        let beats = (u64::from(time) * BEATS).div_ceil(1_000) as u32;
        while DWT::cycle_count().wrapping_sub(start) < beats {}
    }
}
