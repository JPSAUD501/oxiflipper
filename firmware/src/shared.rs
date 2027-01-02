// SPDX-License-Identifier: GPL-3.0-only

//! Every part that more than one driver uses, each with its own turns.

use core::{cell::RefCell, ops::Deref, sync::atomic::AtomicBool};

use cortex_m::peripheral::{SCB, scb::VectActive};
use embassy_stm32::{
    Peri,
    gpio::{Flex, Level, Output, OutputOpenDrain, Speed},
    interrupt, pac,
    peripherals::*,
};
use embassy_sync::blocking_mutex::CriticalSectionMutex;

use crate::{
    bench::{Bench, Silent},
    bluetooth::Bluetooth,
    bus::Bus,
    flash::Flash,
    random::Random,
    second_core::SecondCore,
    secrets::Secrets,
    turns::{Rest, Turn, Turns, hold, reset, stop},
    usb::Cable,
};

/// Inside of this, so that a trial which has these parts needs nothing else.
#[path = "link.rs"]
mod link;

pub use link::{exchange, no_faster_than};

/// Whoever needs two of them at once takes them from the top down, so that no two wait for each other. The pins on top of
/// the device are lent one by one, by `header::owner`.
pub struct Shared {
    pub bench: Turns<Bench>,
    pub cable: Cable,
    pub speaker: Turns<Speaker>,
    pub motor: Turns<Motor>,
    pub supply: Turns<Supply>,
    pub display_and_card: Turns<DisplayAndCard>,
    pub secrets: Secrets,
    pub flash: Flash,
    pub random: Random,
    pub second_core: SecondCore,
    /// Apart, because it is most of what has to be moved to its place while the device starts.
    pub bluetooth: &'static OfTheTasks<Bluetooth>,
    pub bus: Bus,
    /// It is true from before the app or the script can write a file, until it can write no more.
    pub has_open_app: AtomicBool,
}

/// What only the tasks can look at. They take turns in one interrupt, so what is in here needs no lock.
pub struct OfTheTasks<T>(T);

impl<T> OfTheTasks<T> {
    pub const fn new(it: T) -> Self {
        Self(it)
    }
}

// SAFETY: whoever looks is in the interrupt of the tasks. It does not interrupt itself, and what they get cannot leave it.
unsafe impl<T> Sync for OfTheTasks<T> {}

impl<T> Deref for OfTheTasks<T> {
    type Target = T;

    fn deref(&self) -> &T {
        let now = SCB::vect_active();
        defmt::assert!(matches!(now, VectActive::Interrupt { irqn } if irqn == interrupt::LCD as u8));
        &self.0
    }
}

impl Shared {
    /// Whether something on the header lives from the 3.3 V: it has the turn with them. So has the card for a moment, while
    /// it is the one that turns them off.
    pub fn needs_low_rail(&'static self) -> bool {
        LOW_RAIL.lock(|rail| rail.borrow().is_none()) && self.supply.try_take().is_none()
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
    /// `strip.rs` knows the pin by its number.
    pub fn new(pin: Peri<'static, PA8>) -> Self {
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

/// They are off for as long as this has them, for the person or for an app. The next job may be the one that turns them on
/// again.
pub static LOW_RAIL: CriticalSectionMutex<RefCell<Option<Turn<'static, Supply>>>> =
    CriticalSectionMutex::new(RefCell::new(None));

impl Rest for Supply {
    fn rest(&mut self) {
        self.0.set_high();
    }
}

/// SPI2, with its wires. Each of the two opens it as it needs it when its turn comes, and holds its own select low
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
        // It lets go of this one.
        drop(Flex::new(self.spi_in.reborrow()));
    }
}
