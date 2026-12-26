// SPDX-License-Identifier: GPL-3.0-only

//! SPI1 as each of the two chips inside wants it. They share the wires and nothing else: the CC1101 has to be looked at
//! between being selected and the first bit, so its driver has the bus and selects by itself, and the ST25R3916 gets
//! whole transactions.

use core::{convert::Infallible, marker::PhantomData};

use cortex_m::peripheral::DWT;
use embassy_stm32::{
    Peri,
    gpio::{self, Output},
    mode::Blocking,
    pac,
    peripherals::{PA5, PB4, PB5, SPI1},
    spi::{self, Spi, mode::Master},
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
        let mut config = spi::Config::default();
        config.mode = mode;
        config.frequency = frequency;
        // Without it the line goes anywhere when no chip answers, and a missing CC1101 could look ready.
        config.input_pull = gpio::Pull::Up;
        Bus(Spi::new_blocking(self.spi, self.clock, self.output, self.input, config))
    }
}

/// Embassy's, except that `flush` waits for the last edge of the clock, which a chip has to see before it is let go.
pub struct Bus<'b>(Spi<'b, Blocking, Master>);

impl ErrorType for Bus<'_> {
    type Error = spi::Error;
}

impl SpiBus for Bus<'_> {
    fn read(&mut self, bytes: &mut [u8]) -> Result<(), spi::Error> {
        self.0.blocking_read(bytes)
    }

    fn write(&mut self, bytes: &[u8]) -> Result<(), spi::Error> {
        self.0.blocking_write(bytes)
    }

    fn transfer(&mut self, read: &mut [u8], write: &[u8]) -> Result<(), spi::Error> {
        self.0.blocking_transfer(read, write)
    }

    fn transfer_in_place(&mut self, bytes: &mut [u8]) -> Result<(), spi::Error> {
        self.0.blocking_transfer_in_place(bytes)
    }

    fn flush(&mut self) -> Result<(), spi::Error> {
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
    type Error = spi::Error;
}

impl SpiDevice for Selected<'_> {
    fn transaction(&mut self, operations: &mut [Operation<'_, u8>]) -> Result<(), spi::Error> {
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
