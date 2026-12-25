// SPDX-License-Identifier: GPL-3.0-only

//! What the radios and the header take turns with. Each method lends what one of them needs and borrows the whole bench, so
//! a second one does not compile while the first is there. When it goes, its pins are at rest and nothing is sent.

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
    pub low_power_timer_2: Peri<'static, LPTIM2>,
    pub dma_1: Peri<'static, DMA2_CH1>,
    pub dma_2: Peri<'static, DMA2_CH2>,
    pub dma_3: Peri<'static, DMA2_CH3>,
    pub dma_4: Peri<'static, DMA2_CH4>,
    pub dma_5: Peri<'static, DMA2_CH5>,
    pub spi: Peri<'static, SPI1>,
    pub spi_clock: Peri<'static, PA5>,
    pub spi_in: Peri<'static, PB4>,
    pub spi_out: Peri<'static, PB5>,

    pub infrared_in: Peri<'static, PA0>,
    pub infrared_out: Peri<'static, PB9>,

    /// High while nobody talks to the CC1101.
    pub subghz_select: Output<'static>,
    pub subghz_data: Peri<'static, PA1>,
    pub subghz_antenna: Output<'static>,

    /// High while nobody talks to the ST25R3916.
    pub nfc_select: Output<'static>,

    /// The interrupt of the NFC chip, and what pulls the antenna of RFID.
    pub nfc_or_rfid: Peri<'static, PA2>,

    pub rfid_carrier: Peri<'static, PA15>,
    pub rfid_out: Peri<'static, PB13>,
    pub rfid_in: Peri<'static, PC5>,

    pub ibutton: Peri<'static, PB14>,

    pub header: HeaderPins,
}

/// By the names that are printed on the device.
pub struct HeaderPins {
    pub a7: Peri<'static, PA7>,
    pub a6: Peri<'static, PA6>,
    pub a4: Peri<'static, PA4>,
    pub b3: Peri<'static, PB3>,
    pub b2: Peri<'static, PB2>,
    pub c3: Peri<'static, PC3>,
    pub c1: Peri<'static, PC1>,
    pub c0: Peri<'static, PC0>,
}

pub struct Infrared<'b> {
    pub input: Peri<'b, PA0>,
    pub output: Peri<'b, PB9>,
    /// Measures what comes in, and times what goes out.
    pub pulses: Peri<'b, TIM2>,
    pub carrier: Peri<'b, TIM1>,
    pub dma: (Peri<'b, DMA2_CH1>, Peri<'b, DMA2_CH2>),
}

pub struct Rfid<'b> {
    pub carrier: Peri<'b, PA15>,
    pub output: Peri<'b, PB13>,
    pub input: Peri<'b, PC5>,
    pub pull: Peri<'b, PA2>,
    /// On the same antenna, so it has to be held.
    pub ibutton: Peri<'b, PB14>,
    pub carrier_timer: Peri<'b, TIM1>,
    pub pulses: Peri<'b, TIM2>,
    pub dma: (Peri<'b, DMA2_CH1>, Peri<'b, DMA2_CH2>),
}

pub struct IButton<'b> {
    pub contact: Peri<'b, PB14>,
    pub timer: Peri<'b, TIM1>,
}

/// The bus inside the device, which the CC1101 and the NFC chip share.
pub struct RadioBus<'b> {
    pub spi: Peri<'b, SPI1>,
    pub clock: Peri<'b, PA5>,
    pub input: Peri<'b, PB4>,
    pub output: Peri<'b, PB5>,
}

pub struct Nfc<'b> {
    pub bus: RadioBus<'b>,
    pub select: &'b mut Output<'static>,
    pub interrupt: Peri<'b, PA2>,
    pub timers: (Peri<'b, TIM1>, Peri<'b, TIM17>),
}

pub struct Subghz<'b> {
    pub bus: RadioBus<'b>,
    pub select: &'b mut Output<'static>,
    pub data: Peri<'b, PA1>,
    pub antenna: &'b mut Output<'static>,
    pub pulses: Peri<'b, TIM2>,
    pub dma: (Peri<'b, DMA2_CH1>, Peri<'b, DMA2_CH2>),
}

/// The pins that a person can reach, with what can drive them. A radio on the header is lent this too.
pub struct Header<'b> {
    pub pins: &'b mut HeaderPins,
    pub spi: Peri<'b, SPI1>,
    pub timers: (Peri<'b, TIM1>, Peri<'b, TIM17>, Peri<'b, LPTIM2>),
    pub dma: (Peri<'b, DMA2_CH3>, Peri<'b, DMA2_CH4>, Peri<'b, DMA2_CH5>),
}

impl Bench {
    pub fn infrared(&mut self) -> Infrared<'_> {
        Infrared {
            input: self.infrared_in.reborrow(),
            output: self.infrared_out.reborrow(),
            pulses: self.timer_2.reborrow(),
            carrier: self.timer_1.reborrow(),
            dma: (self.dma_1.reborrow(), self.dma_2.reborrow()),
        }
    }

    pub fn rfid(&mut self) -> Rfid<'_> {
        Rfid {
            carrier: self.rfid_carrier.reborrow(),
            output: self.rfid_out.reborrow(),
            input: self.rfid_in.reborrow(),
            pull: self.nfc_or_rfid.reborrow(),
            ibutton: self.ibutton.reborrow(),
            carrier_timer: self.timer_1.reborrow(),
            pulses: self.timer_2.reborrow(),
            dma: (self.dma_1.reborrow(), self.dma_2.reborrow()),
        }
    }

    pub fn ibutton(&mut self) -> IButton<'_> {
        IButton { contact: self.ibutton.reborrow(), timer: self.timer_1.reborrow() }
    }

    pub fn nfc(&mut self) -> Nfc<'_> {
        Nfc {
            bus: RadioBus {
                spi: self.spi.reborrow(),
                clock: self.spi_clock.reborrow(),
                input: self.spi_in.reborrow(),
                output: self.spi_out.reborrow(),
            },
            select: &mut self.nfc_select,
            interrupt: self.nfc_or_rfid.reborrow(),
            timers: (self.timer_1.reborrow(), self.timer_17.reborrow()),
        }
    }

    pub fn subghz(&mut self) -> Subghz<'_> {
        Subghz {
            bus: RadioBus {
                spi: self.spi.reborrow(),
                clock: self.spi_clock.reborrow(),
                input: self.spi_in.reborrow(),
                output: self.spi_out.reborrow(),
            },
            select: &mut self.subghz_select,
            data: self.subghz_data.reborrow(),
            antenna: &mut self.subghz_antenna,
            pulses: self.timer_2.reborrow(),
            dma: (self.dma_1.reborrow(), self.dma_2.reborrow()),
        }
    }

    pub fn header(&mut self) -> Header<'_> {
        Header {
            pins: &mut self.header,
            spi: self.spi.reborrow(),
            timers: (self.timer_1.reborrow(), self.timer_17.reborrow(), self.low_power_timer_2.reborrow()),
            dma: (self.dma_3.reborrow(), self.dma_4.reborrow(), self.dma_5.reborrow()),
        }
    }

    /// For the pins that send when they are high, which is what an open one can turn into.
    pub fn rest(&mut self) {
        hold_low(self.infrared_out.reborrow());
        hold_low(self.rfid_out.reborrow());
    }
}

impl Drop for Infrared<'_> {
    fn drop(&mut self) {
        hold_low(self.output.reborrow());
    }
}

impl Drop for Rfid<'_> {
    fn drop(&mut self) {
        hold_low(self.output.reborrow());
    }
}

impl Drop for Nfc<'_> {
    fn drop(&mut self) {
        self.select.set_high();
    }
}

impl Drop for Subghz<'_> {
    fn drop(&mut self) {
        self.select.set_high();
    }
}

/// The pin stays like this after the borrow ends, because nothing lets go of it.
fn hold_low(pin: Peri<'_, impl Pin>) {
    core::mem::forget(Output::new(pin, Level::Low, Speed::Low));
}
