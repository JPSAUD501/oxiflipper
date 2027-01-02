// SPDX-License-Identifier: GPL-3.0-only

//! The slot of the SD card, for a program that has the wires for itself and nothing else to do while it waits.

use oxiflipper_storage::{
    Fault,
    sd::{self, Pace},
};
use stm32_metapac::{RCC, gpio::vals::Pupdr, spi::vals::Br};

use crate::{
    clock::{halvings, wait},
    pins::{self, CARD_CONTACT, CARD_POWER, CARD_SELECT, DISPLAY_RESET, DISPLAY_SELECT, SPI_CLOCK, SPI_IN, SPI_OUT},
    port::{self, ON_ITS_PINS, swap},
};

pub fn has_card() -> bool {
    pins::wake();
    CARD_CONTACT.listen(Pupdr::PullUp);
    wait(50);
    !CARD_CONTACT.is_high()
}

/// Nothing goes through it before [`open_slot`].
pub struct Slot;

/// The display is on the same wires. It goes dark, because it would show what was there before.
pub fn open_slot() {
    pins::wake();
    DISPLAY_SELECT.drive(true);
    DISPLAY_RESET.drive(false);
    CARD_POWER.drive_low_only(true);
    CARD_CONTACT.listen(Pupdr::PullUp);
    RCC.apb1enr1().modify(|w| w.set_spi2en(true));
    RCC.apb1rstr1().modify(|w| w.set_spi2rst(true));
    RCC.apb1rstr1().modify(|w| w.set_spi2rst(false));
    connect();
}

fn connect() {
    CARD_SELECT.drive(true);
    for pin in [SPI_CLOCK, SPI_IN, SPI_OUT] {
        pin.lend(ON_ITS_PINS);
    }
    set_pace(Pace::Slow);
}

fn set_pace(pace: Pace) {
    set_speed(match pace {
        Pace::Slow => 400,
        // One that can go faster does not have to, and there is little to read here.
        Pace::Fast | Pace::High => 25_000,
    });
}

/// In kHz.
pub(crate) fn set_speed(kilohertz: u32) {
    port::set_speed(Br::from_bits(halvings(kilohertz)));
}

impl sd::Slot for Slot {
    const IS_SHARED: bool = false;

    fn select(&mut self, pace: Pace) -> Result<(), Fault> {
        set_pace(pace);
        CARD_SELECT.set(false);
        Ok(())
    }

    fn let_go(&mut self) {
        CARD_SELECT.set(true);
        // The card lets go of its wire with these clocks.
        swap(0xff);
    }

    fn write(&mut self, bytes: &[u8]) -> Result<(), Fault> {
        for byte in bytes {
            swap(*byte);
        }
        Ok(())
    }

    fn read(&mut self, into: &mut [u8]) -> Result<(), Fault> {
        for byte in into {
            *byte = swap(0xff);
        }
        Ok(())
    }

    fn wake(&mut self) -> Result<(), Fault> {
        set_pace(Pace::Slow);
        for _ in 0..10 {
            swap(0xff);
        }
        Ok(())
    }

    /// The card has no power only when none comes through its wires either.
    fn power_cycle(&mut self) -> Result<(), Fault> {
        for pin in [CARD_SELECT, SPI_CLOCK, SPI_IN, SPI_OUT] {
            pin.drive(false);
        }
        CARD_CONTACT.drive_low_only(false);
        CARD_POWER.set(false);
        wait(250_000);
        CARD_POWER.set(true);
        CARD_CONTACT.listen(Pupdr::PullUp);
        connect();
        wait(100_000);
        Ok(())
    }

    fn wait(&mut self, micros: u32) -> Result<(), Fault> {
        wait(micros);
        if CARD_CONTACT.is_high() { Err(Fault::Gone) } else { Ok(()) }
    }

    /// There is no log here, and no room for one.
    fn went_wrong(&mut self, _: &sd::Cause) {}
}
