// SPDX-License-Identifier: GPL-3.0-only

//! Which pin and which peripheral does what. This is the only place that takes the chip apart, and it does so once.

use embassy_stm32::{
    bind_interrupts,
    exti::{self, ExtiInput},
    gpio::{Level, Output, Pull, Speed},
    i2c::{self, I2c},
    peripherals,
    spi::{self, Spi},
    time::Hertz,
};
use embassy_time::Duration;
use oxiflipper_parts::identity::{self, Identity};

use crate::{
    bench::{Bench, HeaderPins},
    bus::Bus,
    clock,
    display::Wires,
    keys::Keys,
    speaker::Speaker,
};

bind_interrupts!(struct Interrupts {
    EXTI3 => exti::InterruptHandler<peripherals::EXTI3>;
    EXTI9_5 => exti::InterruptHandler<peripherals::EXTI6>;
    EXTI15_10 => exti::InterruptHandler<peripherals::EXTI10>, exti::InterruptHandler<peripherals::EXTI11>,
        exti::InterruptHandler<peripherals::EXTI12>, exti::InterruptHandler<peripherals::EXTI13>;
    I2C1_EV => i2c::EventInterruptHandler<peripherals::I2C1>;
    I2C1_ER => i2c::ErrorInterruptHandler<peripherals::I2C1>;
});

pub struct Board {
    pub identity: Identity,
    pub display: Wires,
    /// High, so that the SD card does not listen to what goes to the display on the same bus.
    pub card_select: Output<'static>,
    pub keys: Keys,
    pub bus: Bus,
    pub motor: Output<'static>,
    pub speaker: Speaker,
    pub bench: Bench,
}

impl Board {
    pub fn take() -> Self {
        let p = clock::start();
        let identity = read_identity();
        let high = Level::High;
        let low = Level::Low;

        let mut to_display = spi::Config::default();
        to_display.frequency = Hertz::mhz(4);

        let mut inside = i2c::Config::default();
        // Upstream slows down for the boards that came before.
        let is_early = identity.board.is_none_or(|board| board <= 10);
        inside.frequency = if is_early { Hertz::khz(100) } else { Hertz::khz(400) };
        inside.timeout = Duration::from_millis(50);

        let mut bench = Bench {
            timer_1: p.TIM1,
            timer_2: p.TIM2,
            timer_17: p.TIM17,
            low_power_timer_2: p.LPTIM2,
            dma_1: p.DMA2_CH1,
            dma_2: p.DMA2_CH2,
            dma_3: p.DMA2_CH3,
            dma_4: p.DMA2_CH4,
            dma_5: p.DMA2_CH5,
            spi: p.SPI1,
            spi_clock: p.PA5,
            spi_in: p.PB4,
            spi_out: p.PB5,
            infrared_in: p.PA0,
            infrared_out: p.PB9,
            subghz_select: Output::new(p.PD0, high, Speed::Low),
            subghz_data: p.PA1,
            subghz_antenna: Output::new(p.PC4, low, Speed::Low),
            nfc_select: Output::new(p.PE4, high, Speed::Low),
            nfc_or_rfid: p.PA2,
            rfid_carrier: p.PA15,
            rfid_out: p.PB13,
            rfid_in: p.PC5,
            ibutton: p.PB14,
            header: HeaderPins {
                a7: p.PA7,
                a6: p.PA6,
                a4: p.PA4,
                b3: p.PB3,
                b2: p.PB2,
                c3: p.PC3,
                c1: p.PC1,
                c0: p.PC0,
            },
        };
        bench.rest();

        Self {
            identity,
            card_select: Output::new(p.PC12, high, Speed::Low),
            display: Wires {
                spi: Spi::new_blocking_txonly(p.SPI2, p.PD1, p.PB15, to_display),
                select: Output::new(p.PC11, high, Speed::Low),
                data: Output::new(p.PB1, low, Speed::Low),
                reset: Output::new(p.PB0, low, Speed::Low),
            },
            // In the order of `oxiflipper_parts::keys::KEYS`, with the level that each has when it is pressed.
            keys: Keys::new([
                (ExtiInput::new_async(p.PB10, p.EXTI10, Pull::Up, Interrupts), low),
                (ExtiInput::new_async(p.PC6, p.EXTI6, Pull::Up, Interrupts), low),
                (ExtiInput::new_async(p.PB11, p.EXTI11, Pull::Up, Interrupts), low),
                (ExtiInput::new_async(p.PB12, p.EXTI12, Pull::Up, Interrupts), low),
                (ExtiInput::new_async(p.PH3, p.EXTI3, Pull::Down, Interrupts), high),
                (ExtiInput::new_async(p.PC13, p.EXTI13, Pull::Up, Interrupts), low),
            ]),
            bus: Bus::new(I2c::new_no_dma(p.I2C1, p.PA9, p.PA10, Interrupts, inside)),
            motor: Output::new(p.PA8, low, Speed::Low),
            speaker: Speaker::new(p.TIM16, p.PB8),
            bench,
        }
    }
}

fn read_identity() -> Identity {
    const FACTORY: *const [u8; identity::LENGTH] = 0x1fff_7000 as _;
    // SAFETY: the one-time memory is always there to read, and nothing here writes it.
    Identity::read(&unsafe { FACTORY.read_volatile() })
}
