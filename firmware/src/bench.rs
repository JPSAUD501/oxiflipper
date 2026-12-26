// SPDX-License-Identifier: GPL-3.0-only

//! What the radios and most of the header work with. One job has all of it at a time, and each driver in that job borrows
//! only the parts that it needs, by their fields. So two that want the same part do not compile together, and two that
//! share nothing can work at once. Who needs what is in docs/architecture/hardware.md.

#![expect(dead_code, reason = "no radio has a driver yet")]

use embassy_stm32::{
    Peri,
    gpio::{Level, Output, Pin},
    interrupt::typelevel as vector,
    pac::{self, vrefbuf::vals::Hiz},
    peripherals::*,
};

use crate::{
    interrupts::Direct,
    turns::{Rest, close, hold, reset, stop},
    urgent::Urgent,
};

pub struct Bench {
    pub timer_1: Peri<'static, TIM1>,
    /// Its counter went round. The speaker's timer is here too.
    pub timer_1_round: Direct<vector::TIM1_UP_TIM16>,
    /// It took a time, or got to one.
    pub timer_1_match: Direct<vector::TIM1_CC>,
    pub timer_2: Peri<'static, TIM2>,
    pub timer_2_interrupt: Direct<vector::TIM2>,
    pub timer_17: Peri<'static, TIM17>,
    pub timer_17_interrupt: Direct<vector::TIM1_TRG_COM_TIM17>,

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

    /// The interrupt of the NFC chip, and what pulls the antenna of RFID. High while nobody has it, as upstream leaves it.
    pub nfc_or_rfid: Peri<'static, PA2>,
    /// For that pin or for B2, which have the same number.
    pub line_2: Peri<'static, EXTI2>,
    pub line_2_interrupt: Direct<vector::EXTI2>,

    pub rfid_carrier: Peri<'static, PA15>,
    pub rfid_out: Silent<PB13>,
    pub rfid_in: Peri<'static, PC5>,
    /// Makes edges of what comes in on that pin.
    pub rfid_comparator: Peri<'static, COMP1>,

    /// On the antenna of RFID, which has to hold it.
    pub ibutton: Peri<'static, PB14>,
    pub line_14: Peri<'static, EXTI14>,
    pub line_14_interrupt: Direct<vector::EXTI15_10>,

    /// What cannot wait for a task runs in an interrupt of its own.
    pub urgent: Urgent,

    pub header: Header,
}

/// The pins that a person can reach, by the names that are printed on the device, and what only they have. The four with
/// serial ports have turns of their own, in `shared.rs`. A6, B3 and C3 have no interrupt, because their lines are the
/// keys', and the one of A7 is with RX.
pub struct Header {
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

impl Rest for Bench {
    fn rest(&mut self) {
        stop(pac::DMA2, 0..7);
        for generator in 0..4 {
            pac::DMAMUX1.rgcr(generator).write_value(Default::default());
        }
        reset(&mut self.timer_1);
        reset(&mut self.timer_2);
        reset(&mut self.timer_17);
        reset(&mut self.spi);
        pac::COMP1.csr().write_value(Default::default());
        // The ones with a pin, and the one of the comparator.
        close([2, 4, 14, 20]);

        self.infrared_out.rest();
        self.rfid_out.rest();
        self.subghz_select.set_high();
        self.subghz_antenna.set_low();
        self.nfc_select.set_high();
        hold(self.nfc_or_rfid.reborrow(), Level::High);

        reset(&mut self.header.low_power_timer_2);
        reset(&mut self.header.converter);
        pac::VREFBUF.csr().write(|w| {
            w.set_envr(false);
            w.set_hiz(Hiz::HighZ);
        });
    }
}

/// A pin that sends, or takes current, when it is high, which is what an open one can turn into. It is low from the
/// start, and again as soon as nobody has it.
pub struct Silent<P: Pin>(Peri<'static, P>);

impl<P: Pin> Silent<P> {
    pub fn new(pin: Peri<'static, P>) -> Self {
        Self(pin)
    }

    pub fn lend(&mut self) -> LentPin<'_, P> {
        LentPin(self.0.reborrow())
    }
}

impl<P: Pin> Rest for Silent<P> {
    fn rest(&mut self) {
        hold(self.0.reborrow(), Level::Low);
    }
}

/// A driver borrows the pin from this, so it is gone when this lets the pin rest.
pub struct LentPin<'b, P: Pin>(Peri<'b, P>);

impl<P: Pin> LentPin<'_, P> {
    pub fn pin(&mut self) -> Peri<'_, P> {
        self.0.reborrow()
    }
}

impl<P: Pin> Drop for LentPin<'_, P> {
    fn drop(&mut self) {
        hold(self.0.reborrow(), Level::Low);
    }
}
