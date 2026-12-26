// SPDX-License-Identifier: GPL-3.0-only

//! Every part that more than one driver uses, each with its own turns.

#![expect(dead_code, reason = "no driver yet for the radios and the header")]

use core::sync::atomic::AtomicBool;

use embassy_stm32::{
    Peri,
    gpio::{AfType, Flex, Level, Output, OutputOpenDrain, OutputType, Pin, Pull, Speed},
    pac::{self, vrefbuf::vals::Hiz},
    peripherals::*,
};

use crate::{
    bench::{Bench, Silent},
    bluetooth::Bluetooth,
    bus::Bus,
    flash::Flash,
    random::Random,
    second_core::SecondCore,
    secrets::Secrets,
    turns::{Rest, Turns, close, hold, reset, stop},
    usb::Cable,
};

/// Whoever needs two of them at once takes them from the top down, so that no two wait for each other.
pub struct Shared {
    pub bench: Turns<Bench>,
    pub header: Turns<HeaderPins>,
    pub cable: Cable,
    pub serial: Turns<Serial>,
    pub low_power_serial: Turns<LowPowerSerial>,
    pub probe: Turns<Probe>,
    pub speaker: Turns<Speaker>,
    pub motor: Turns<Motor>,
    pub supply: Turns<Supply>,
    pub display_and_card: Turns<DisplayAndCard>,
    pub secrets: Secrets,
    pub flash: Flash,
    pub random: Random,
    pub second_core: SecondCore,
    /// Apart, because it is most of what has to be moved to its place while the device starts.
    pub bluetooth: &'static Bluetooth,
    pub bus: Bus,
    /// It is true from before the app or the script can write a file, until it can write no more.
    pub has_open_app: AtomicBool,
}

/// The pins of the header that no serial port and no probe has, by the names that are printed on the device, and what only
/// they have. Apart from the bench, so that one can stay high while a radio works. Edges on B2, pulses on A7 and SPI take
/// the bench as well, and edges on A7 the serial port. A6, B3 and C3 have no interrupt, because their lines are the keys'.
pub struct HeaderPins {
    pub a7: Peri<'static, PA7>,
    pub a6: Peri<'static, PA6>,
    pub a4: Peri<'static, PA4>,
    pub line_4: Peri<'static, EXTI4>,
    pub b3: Peri<'static, PB3>,
    pub b2: Peri<'static, PB2>,
    pub c3: Peri<'static, PC3>,

    /// Makes the pulses on A4.
    pub low_power_timer_2: Peri<'static, LPTIM2>,
    pub converter: Peri<'static, ADC1>,
    /// The voltage that the converter compares with.
    pub reference: Peri<'static, VREFBUF>,
}

impl Rest for HeaderPins {
    fn rest(&mut self) {
        close([4]);
        reset(&mut self.low_power_timer_2);
        reset(&mut self.converter);
        pac::VREFBUF.csr().write(|w| {
            w.set_envr(false);
            w.set_hiz(Hiz::HighZ);
        });
    }
}

/// TX and RX of the header, with what it takes to use both at once. Apart from the bench, so that a GPS can tell a radio
/// where it is.
pub struct Serial {
    pub tx: Peri<'static, PB6>,
    pub rx: Peri<'static, PB7>,
    /// For RX, or for A7, which has the same number. TX has none, because its line is a key's.
    pub line_7: Peri<'static, EXTI7>,
    pub port: Peri<'static, USART1>,
    pub tx_dma: Peri<'static, DMA1_CH5>,
    pub rx_dma: Peri<'static, DMA1_CH6>,
}

impl Rest for Serial {
    fn rest(&mut self) {
        stop(pac::DMA1, [4, 5]);
        reset(&mut self.port);
        close([7]);
    }
}

/// C1 and C0 of the header, as TX and RX of a serial port, or as the data and the clock of I2C.
pub struct LowPowerSerial {
    pub c1: Peri<'static, PC1>,
    pub line_1: Peri<'static, EXTI1>,
    pub c0: Peri<'static, PC0>,
    pub line_0: Peri<'static, EXTI0>,
    pub port: Peri<'static, LPUART1>,
    pub i2c: Peri<'static, I2C3>,
    pub tx_dma: Peri<'static, DMA1_CH1>,
    pub rx_dma: Peri<'static, DMA1_CH7>,
}

impl Rest for LowPowerSerial {
    fn rest(&mut self) {
        stop(pac::DMA1, [0, 6]);
        reset(&mut self.port);
        reset(&mut self.i2c);
        close([0, 1]);
    }
}

/// SWC and SIO of the header, which are a debug probe's while nobody has this. It loses the chip then, so this is only for
/// a person who asked for these pins.
pub struct Probe {
    pub clock: Peri<'static, PA14>,
    pub data: Peri<'static, PA13>,
}

impl Rest for Probe {
    fn rest(&mut self) {
        // As after a reset, and as upstream's debug mode has them.
        const DEBUG: u8 = 0;
        let mut clock = Flex::new(self.clock.reborrow());
        clock.set_as_af_unchecked(DEBUG, AfType::input(Pull::Down));
        let mut data = Flex::new(self.data.reborrow());
        data.set_as_af_unchecked(DEBUG, AfType::output_pull(OutputType::PushPull, Speed::VeryHigh, Pull::Up));
        core::mem::forget((clock, data));
    }
}

/// No current goes through it while the pin is low.
pub struct Speaker {
    pub timer: Peri<'static, TIM16>,
    /// Brings it samples, or the pulses that a radio hears.
    pub dma: Peri<'static, DMA1_CH2>,
    pub pin: Silent<PB8>,
}

impl Rest for Speaker {
    fn rest(&mut self) {
        stop(pac::DMA1, [1]);
        reset(&mut self.timer);
        self.pin.rest();
    }
}

/// It vibrates while the pin is high. With LEDs of any color behind the display, the pin is their wire instead.
pub struct Motor(pub Flex<'static>);

impl Motor {
    pub fn new(pin: Peri<'static, impl Pin>) -> Self {
        let mut motor = Self(Flex::new(pin));
        motor.rest();
        motor
    }
}

impl Rest for Motor {
    fn rest(&mut self) {
        self.0.set_low();
        self.0.set_as_output(Speed::Low);
    }
}

/// The 3.3 V of the header and of the SD card, which are on unless somebody has this.
pub struct Supply(pub OutputOpenDrain<'static>);

impl Rest for Supply {
    fn rest(&mut self) {
        self.0.set_high();
    }
}

/// SPI2, with its wires. Each of the two makes of them what it needs when its turn comes, and holds its own select low
/// while it talks. The card can also pull all of them low, to be without any power for a while.
pub struct DisplayAndCard {
    pub spi: Peri<'static, SPI2>,
    pub spi_clock: Peri<'static, PD1>,
    pub spi_in: Peri<'static, PC2>,
    pub spi_out: Peri<'static, PB15>,
    pub in_dma: Peri<'static, DMA1_CH3>,
    pub out_dma: Peri<'static, DMA1_CH4>,
    pub display: Output<'static>,
    pub card: Output<'static>,
}

impl Rest for DisplayAndCard {
    fn rest(&mut self) {
        self.display.set_high();
        self.card.set_high();
        stop(pac::DMA1, [2, 3]);
        reset(&mut self.spi);
        // The display and the card always listen to these two.
        hold(self.spi_clock.reborrow(), Level::Low);
        hold(self.spi_out.reborrow(), Level::Low);
    }
}
