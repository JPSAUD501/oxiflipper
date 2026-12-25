// SPDX-License-Identifier: GPL-3.0-only

//! Which pin and which peripheral does what. This is the only place that takes the chip apart, and it does so once.
//! What nobody uses yet waits here for its driver.

use embassy_stm32::{
    Peri,
    gpio::{Level, Output, OutputOpenDrain, Speed},
    peripherals::*,
    time::Hertz,
};
use oxiflipper_parts::identity::{self, Identity};

use crate::{
    bench::{Bench, Header, Silent},
    bus::{self, Bus},
    clock, display,
    interrupts::{self, Direct},
    keys, restart,
    shared::{DisplayAndCard, LowPowerSerial, Serial, Shared, Speaker, Supply},
    time,
    turns::Turns,
    watch,
};

pub struct Board {
    pub identity: Identity,
    pub shared: Shared,
    pub display: display::Wires,
    pub keys: keys::Wires,
    pub motor: Output<'static>,
    #[expect(dead_code, reason = "no driver yet")]
    pub card: Card,
    #[expect(dead_code, reason = "no driver yet")]
    pub usb: Usb,
    #[expect(dead_code, reason = "no driver yet")]
    pub second_core: SecondCore,
    #[expect(dead_code, reason = "no driver yet")]
    pub secrets: Secrets,
    pub services: Services,
    /// For who writes the flash. Reading it needs nobody's leave.
    #[expect(dead_code, reason = "no driver yet")]
    pub flash: Peri<'static, FLASH>,
    /// `crash.rs` has its two highest regions, and the others are for who runs an app, to keep it to its own memory.
    pub memory_protection: cortex_m::peripheral::MPU,
}

/// What the SD card has for itself. The rest it takes turns with, as [`DisplayAndCard`] and [`Supply`].
#[expect(dead_code, reason = "no driver yet")]
pub struct Card {
    /// Low while there is a card. Its line is the one of Up, so somebody has to look.
    pub detect: Peri<'static, PC10>,
}

#[expect(dead_code, reason = "no driver yet")]
pub struct Usb {
    pub usb: Peri<'static, USB>,
    pub minus: Peri<'static, PA11>,
    pub plus: Peri<'static, PA12>,
}

#[expect(dead_code, reason = "no driver yet")]
pub struct SecondCore {
    /// How the two cores call each other.
    pub mailbox: Peri<'static, IPCC>,
}

/// The second core uses the first two as well, so `semaphore.rs` comes before them.
#[expect(dead_code, reason = "no driver yet")]
pub struct Secrets {
    pub random: Peri<'static, RNG>,
    pub public_key: Peri<'static, PKA>,
    pub aes: Peri<'static, AES1>,
}

pub struct Services {
    /// The date, the alarm, and what is kept with the device off.
    pub clock: Peri<'static, RTC>,
    /// What was kept, when the slow crystal had to start from nothing.
    pub saved: Option<clock::Saved>,
    pub watchdog: Peri<'static, IWDG>,
    /// How deep the core sleeps.
    pub core: cortex_m::peripheral::SCB,
}

impl Board {
    pub fn take() -> Self {
        restart::obey();
        let mut core = defmt::unwrap!(cortex_m::Peripherals::take());
        // It counts for everybody, through `DWT::cycle_count`.
        core.DCB.enable_trace();
        core.DWT.enable_cycle_counter();
        let (p, saved) = clock::start();
        interrupts::rank(&core.NVIC);
        time::start(p.LPTIM1, watch::look);
        let identity = read_identity();

        Self {
            shared: Shared {
                bench: Turns::new(Bench {
                    timer_1: p.TIM1,
                    timer_1_round: Direct::new(),
                    timer_1_match: Direct::new(),
                    timer_2: p.TIM2,
                    timer_2_interrupt: Direct::new(),
                    timer_17: p.TIM17,
                    timer_17_interrupt: Direct::new(),
                    dma2_channel_1: p.DMA2_CH1,
                    dma2_channel_2: p.DMA2_CH2,
                    dma2_channel_3: p.DMA2_CH3,
                    dma2_channel_4: p.DMA2_CH4,
                    dma2_channel_5: p.DMA2_CH5,
                    dma2_channel_6: p.DMA2_CH6,
                    dma2_channel_7: p.DMA2_CH7,
                    spi: p.SPI1,
                    spi_clock: p.PA5,
                    spi_in: p.PB4,
                    spi_out: p.PB5,
                    infrared_in: p.PA0,
                    infrared_out: Silent::new(p.PB9),
                    subghz_select: Output::new(p.PD0, Level::High, Speed::Low),
                    subghz_data: p.PA1,
                    subghz_antenna: Output::new(p.PC4, Level::Low, Speed::Low),
                    nfc_select: Output::new(p.PE4, Level::High, Speed::Low),
                    nfc_or_rfid: p.PA2,
                    line_2: p.EXTI2,
                    line_2_interrupt: Direct::new(),
                    rfid_carrier: p.PA15,
                    rfid_out: Silent::new(p.PB13),
                    rfid_in: p.PC5,
                    rfid_comparator: p.COMP1,
                    ibutton: p.PB14,
                    line_14: p.EXTI14,
                    line_14_interrupt: Direct::new(),
                    header: Header {
                        a7: p.PA7,
                        a6: p.PA6,
                        a4: p.PA4,
                        line_4: p.EXTI4,
                        b3: p.PB3,
                        b2: p.PB2,
                        c3: p.PC3,
                        low_power_timer_2: p.LPTIM2,
                        converter: p.ADC1,
                        reference: p.VREFBUF,
                    },
                }),
                serial: Turns::new(Serial {
                    tx: p.PB6,
                    rx: p.PB7,
                    line_7: p.EXTI7,
                    port: p.USART1,
                    tx_dma: p.DMA1_CH5,
                    rx_dma: p.DMA1_CH6,
                }),
                low_power_serial: Turns::new(LowPowerSerial {
                    c1: p.PC1,
                    line_1: p.EXTI1,
                    c0: p.PC0,
                    line_0: p.EXTI0,
                    port: p.LPUART1,
                    i2c: p.I2C3,
                    tx_dma: p.DMA1_CH1,
                    rx_dma: p.DMA1_CH7,
                }),
                speaker: Turns::new(Speaker { timer: p.TIM16, pin: Silent::new(p.PB8) }),
                supply: Turns::new(Supply(OutputOpenDrain::new(p.PA3, Level::High, Speed::Low))),
                display_and_card: Turns::new(DisplayAndCard {
                    spi: p.SPI2,
                    spi_clock: p.PD1,
                    spi_in: p.PC2,
                    spi_out: p.PB15,
                    in_dma: p.DMA1_CH3,
                    out_dma: p.DMA1_CH4,
                    display: Output::new(p.PC11, Level::High, Speed::Low),
                    card: Output::new(p.PC12, Level::High, Speed::Low),
                }),
                bus: Bus::new(bus::Wires { i2c: p.I2C1, clock: p.PA9, data: p.PA10 }, bus_speed(&identity)),
            },
            identity,
            display: display::Wires {
                data: Output::new(p.PB1, Level::Low, Speed::Low),
                reset: Output::new(p.PB0, Level::Low, Speed::Low),
            },
            keys: keys::Wires {
                up: (p.PB10, p.EXTI10),
                down: (p.PC6, p.EXTI6),
                left: (p.PB11, p.EXTI11),
                right: (p.PB12, p.EXTI12),
                ok: (p.PH3, p.EXTI3),
                back: (p.PC13, p.EXTI13),
            },
            motor: Output::new(p.PA8, Level::Low, Speed::Low),
            card: Card { detect: p.PC10 },
            usb: Usb { usb: p.USB, minus: p.PA11, plus: p.PA12 },
            second_core: SecondCore { mailbox: p.IPCC },
            secrets: Secrets { random: p.RNG, public_key: p.PKA, aes: p.AES1 },
            services: Services { clock: p.RTC, saved, watchdog: p.IWDG, core: core.SCB },
            flash: p.FLASH,
            memory_protection: core.MPU,
        }
    }
}

/// Upstream slows down for the boards that came before.
fn bus_speed(identity: &Identity) -> Hertz {
    let is_early = identity.board.is_none_or(|board| board <= 10);
    if is_early { Hertz::khz(100) } else { Hertz::khz(400) }
}

fn read_identity() -> Identity {
    const FACTORY: *const [u8; identity::LENGTH] = 0x1fff_7000 as _;
    const SERIAL: *const [u8; 8] = 0x1fff_7580 as _;
    // SAFETY: the one-time memory and the number of the chip are always there to read, and nothing here writes them.
    unsafe { Identity::read(&FACTORY.read_volatile(), identity::Serial(SERIAL.read_volatile())) }
}
