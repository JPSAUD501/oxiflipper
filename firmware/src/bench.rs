// SPDX-License-Identifier: GPL-3.0-only

//! What the radios and the header take turns with. A driver borrows each part that it needs by its field, and nothing
//! else. So two that want the same part do not compile together, and two that share nothing can work at once. Who needs
//! what is in docs/architecture/hardware.md.

#![expect(dead_code, reason = "no radio has a driver yet")]

use embassy_stm32::{
    Peri,
    gpio::{Level, Output, Pin, Speed},
    peripherals::*,
};

pub struct Bench {
    pub timer_1: Peri<'static, TIM1>,
    pub timer_2: Peri<'static, TIM2>,
    pub timer_17: Peri<'static, TIM17>,

    pub dma1_channel_1: Peri<'static, DMA1_CH1>,
    pub dma1_channel_2: Peri<'static, DMA1_CH2>,
    pub dma1_channel_6: Peri<'static, DMA1_CH6>,
    pub dma1_channel_7: Peri<'static, DMA1_CH7>,
    pub dma2_channel_1: Peri<'static, DMA2_CH1>,
    pub dma2_channel_2: Peri<'static, DMA2_CH2>,
    pub dma2_channel_3: Peri<'static, DMA2_CH3>,
    pub dma2_channel_4: Peri<'static, DMA2_CH4>,
    pub dma2_channel_5: Peri<'static, DMA2_CH5>,
    pub dma2_channel_6: Peri<'static, DMA2_CH6>,
    pub dma2_channel_7: Peri<'static, DMA2_CH7>,

    /// It reaches the radios inside through the three pins below, and one outside through the header.
    pub spi: Peri<'static, SPI1>,
    pub spi_clock: Peri<'static, PA5>,
    pub spi_in: Peri<'static, PB4>,
    pub spi_out: Peri<'static, PB5>,

    pub infrared_in: Peri<'static, PA0>,
    pub infrared_out: Silent<PB9>,

    /// High while nobody talks to the CC1101.
    pub subghz_select: Output<'static>,
    pub subghz_data: Peri<'static, PA1>,
    pub subghz_antenna: Output<'static>,

    /// High while nobody talks to the ST25R3916.
    pub nfc_select: Output<'static>,

    /// The interrupt of the NFC chip, and what pulls the antenna of RFID.
    pub nfc_or_rfid: Peri<'static, PA2>,

    pub rfid_carrier: Peri<'static, PA15>,
    pub rfid_out: Silent<PB13>,
    pub rfid_in: Peri<'static, PC5>,

    /// On the antenna of RFID, which has to hold it.
    pub ibutton: Peri<'static, PB14>,

    pub header: Header,
}

/// The pins that a person can reach, by the names that are printed on the device, and what only they have.
pub struct Header {
    pub a7: Peri<'static, PA7>,
    pub a6: Peri<'static, PA6>,
    pub a4: Peri<'static, PA4>,
    pub b3: Peri<'static, PB3>,
    pub b2: Peri<'static, PB2>,
    pub c3: Peri<'static, PC3>,
    pub c1: Peri<'static, PC1>,
    pub c0: Peri<'static, PC0>,
    pub tx: Peri<'static, PB6>,
    pub rx: Peri<'static, PB7>,

    /// The serial port on TX and RX.
    pub serial: Peri<'static, USART1>,
    /// The other one, on C1 and C0.
    pub low_power_serial: Peri<'static, LPUART1>,
    /// Also on C1 and C0.
    pub i2c: Peri<'static, I2C3>,
    /// Makes the pulses on A4.
    pub low_power_timer_2: Peri<'static, LPTIM2>,
}

/// A pin that sends when it is high, which is what an open one can turn into. It is low from the start, and again as
/// soon as nobody has it.
pub struct Silent<P: Pin>(Peri<'static, P>);

impl<P: Pin> Silent<P> {
    pub fn new(pin: Peri<'static, P>) -> Self {
        let mut silent = Self(pin);
        hold_low(silent.0.reborrow());
        silent
    }

    pub fn lend(&mut self) -> Lent<'_, P> {
        Lent(self.0.reborrow())
    }
}

/// A driver borrows the pin from this, so it is gone when this lets the pin rest.
pub struct Lent<'b, P: Pin>(Peri<'b, P>);

impl<P: Pin> Lent<'_, P> {
    pub fn pin(&mut self) -> Peri<'_, P> {
        self.0.reborrow()
    }
}

impl<P: Pin> Drop for Lent<'_, P> {
    fn drop(&mut self) {
        hold_low(self.0.reborrow());
    }
}

/// The pin stays like this after the borrow ends, because nothing lets go of it.
fn hold_low(pin: Peri<'_, impl Pin>) {
    core::mem::forget(Output::new(pin, Level::Low, Speed::Low));
}
