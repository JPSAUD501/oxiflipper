// SPDX-License-Identifier: GPL-3.0-only

//! SPI1 as each of the two chips inside wants it, and a CC1101 on the header. Those inside share the wires and nothing
//! else: the CC1101 has to be looked at between being selected and the first bit, so its driver has the bus and selects by
//! itself, and the ST25R3916 gets whole transactions. The one on the header has wires of its own.

use core::{cell::Cell, convert::Infallible, marker::PhantomData, mem};

use cortex_m::peripheral::DWT;
use embassy_stm32::{
    Peri,
    gpio::{AfType, Flex, Output, Pull},
    mode::Blocking,
    pac,
    peripherals::{PA5, PA6, PA7, PB3, PB4, PB5, SPI1},
    spi::{self, MosiPin, SckPin, Spi, mode::Master},
    time::Hertz,
};
use embassy_time::{Duration, Timer};
use embedded_hal::{
    delay::DelayNs,
    digital::{self, InputPin},
    spi::{ErrorType, Operation, SpiBus, SpiDevice},
};

use crate::turns::reset;

/// The bus has 4 MHz and 8, and the CC1101 takes 6.5 at most.
const SUBGHZ: Hertz = Hertz(4_000_000);
/// The ST25R3916 takes 10 MHz, and this is the next lower one that comes out of 64 MHz.
const NFC: Hertz = Hertz(8_000_000);

pub struct Wires<'b> {
    pub spi: Peri<'b, SPI1>,
    pub clock: Peri<'b, PA5>,
    pub input: Peri<'b, PB4>,
    pub output: Peri<'b, PB5>,
}

impl<'b> Wires<'b> {
    pub fn for_subghz(self) -> Bus<'b> {
        self.open(spi::MODE_0, SUBGHZ)
    }

    pub fn for_nfc(self) -> Bus<'b> {
        self.open(spi::MODE_1, NFC)
    }

    fn open(mut self, mode: spi::Mode, frequency: Hertz) -> Bus<'b> {
        // Whoever had it before may have left it on.
        reset(&mut self.spi);
        let config = config(mode, frequency);
        Bus::new(Spi::new_blocking(self.spi, self.clock, self.output, self.input, config), None)
    }

    /// For the CC1101 inside and one on the header, in this order. One job has both, and talks to one at a time.
    #[expect(dead_code, reason = "no job uses the radio yet")]
    pub fn for_both(mut self, header: HeaderWires<'b>) -> (Bus<'b>, Bus<'b>) {
        let HeaderWires { clock, output, input } = header;
        // As in `open`.
        reset(&mut self.spi);
        // SAFETY: both have the same settings, and a chip is only let go after a flush, so none finds the other at work.
        let spi = unsafe { self.spi.clone_unchecked() };
        let inside = Bus::shared(spi, self.clock, self.output, Flex::new(self.input));
        let outside = Bus::shared(self.spi, clock, output, Flex::new(input));
        (inside, outside)
    }
}

pub struct HeaderWires<'b> {
    pub clock: Peri<'b, PB3>,
    pub output: Peri<'b, PA7>,
    pub input: Peri<'b, PA6>,
}

/// Without it the line from the chip goes anywhere when no chip answers, and a missing CC1101 could look ready.
const PULL: Pull = Pull::Up;

fn config(mode: spi::Mode, frequency: Hertz) -> spi::Config {
    let mut config = spi::Config::default();
    config.mode = mode;
    config.frequency = frequency;
    config.input_pull = PULL;
    config
}

/// The bytes go through the registers here. An answer of a card takes half a dozen short transfers in 86 microseconds, and
/// Embassy spends more on starting one than it takes on the wire.
///
/// One that sends is over as soon as the part has the last byte, as [`SpiBus`] allows. So the next one follows without a
/// gap on the wire, and `flush` waits for the end.
pub struct Bus<'b> {
    /// It keeps the clock of the part and the pins.
    _spi: Spi<'b, Blocking, Master>,
    /// When another one shares SPI1. Two pins that lead into it at once would be mixed, so this one does only while its
    /// chip is talked to.
    input: Option<Flex<'b>>,
    /// For how many bytes that went out nobody took yet what came in.
    behind: usize,
}

impl<'b> Bus<'b> {
    fn new(spi: Spi<'b, Blocking, Master>, input: Option<Flex<'b>>) -> Self {
        // Embassy only does it with the first transfer.
        pac::SPI1.cr1().modify(|w| w.set_spe(true));
        Self { _spi: spi, input, behind: 0 }
    }

    fn shared(
        spi: Peri<'b, SPI1>,
        clock: Peri<'b, impl SckPin<SPI1>>,
        output: Peri<'b, impl MosiPin<SPI1>>,
        mut input: Flex<'b>,
    ) -> Self {
        input.set_as_input(PULL);
        Self::new(Spi::new_blocking_txonly(spi, clock, output, config(spi::MODE_0, SUBGHZ)), Some(input))
    }

    /// Sends one byte for each that it takes in, without a gap in between.
    fn pass(&mut self, length: usize, next: impl Fn(usize) -> u8, mut take: impl FnMut(usize, u8)) {
        /// The same for both pins.
        const SPI_1: u8 = 5;
        if let Some(input) = &mut self.input {
            input.set_as_af_unchecked(SPI_1, AfType::input(PULL));
        }
        let behind = mem::take(&mut self.behind);
        let (mut sent, mut taken) = (0, 0);
        while taken < behind + length {
            let state = pac::SPI1.sr().read();
            if sent < length && behind + sent - taken < ROOM {
                pac::SPI1.dr8().write_value(next(sent));
                sent += 1;
            }
            if state.rxne() {
                let byte = pac::SPI1.dr8().read();
                if let Some(at) = taken.checked_sub(behind) {
                    take(at, byte);
                }
                taken += 1;
            }
        }
        if let Some(input) = &mut self.input {
            input.set_as_input(PULL);
        }
    }

    /// Only sends, and is over when the part has the last byte.
    fn send(&mut self, bytes: &[u8]) {
        for byte in bytes {
            while self.behind == ROOM {
                self.catch_up();
            }
            pac::SPI1.dr8().write_value(*byte);
            self.behind += 1;
            self.catch_up();
        }
    }

    /// Throws away what came in for a byte that was only sent, if it is there.
    fn catch_up(&mut self) {
        if pac::SPI1.sr().read().rxne() {
            pac::SPI1.dr8().read();
            self.behind -= 1;
        }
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
        while pac::SPI1.sr().read().bsy() {}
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

/// What the driver of the CC1101 inside has.
pub struct Inside<'b>(PhantomData<&'b ()>);

impl<'b> oxiflipper_cc1101::Board for Inside<'b> {
    type Bus = Bus<'b>;
    type Output = &'b mut Output<'static>;
    type Input = Ready;
    type Delay = Pause;
}

/// The data line from the chips. The bus has the pin, and a pin can be read whoever has it.
pub struct Ready;

impl digital::ErrorType for Ready {
    type Error = Infallible;
}

impl InputPin for Ready {
    fn is_high(&mut self) -> Result<bool, Infallible> {
        Ok(pac::GPIOB.idr().read().idr(4) == pac::gpio::vals::Idr::High)
    }

    fn is_low(&mut self) -> Result<bool, Infallible> {
        self.is_high().map(|high| !high)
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

impl embedded_hal_async::delay::DelayNs for Pause {
    async fn delay_ns(&mut self, time: u32) {
        // A tick is 30 us, and the first one can be over at once.
        Timer::after(Duration::from_nanos(time.into()) + Duration::from_ticks(1)).await;
    }
}
