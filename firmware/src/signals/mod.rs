// SPDX-License-Identifier: GPL-3.0-only

//! Pulses from the pins of the radios, and pulses to them.
//!
//! A timer and DMA catch and make every edge, so none waits for the core. The core only has to come back before a ring is
//! full or empty, and when it does not, that is an error that somebody hears about. What the numbers in the registers
//! mean is in `crates/edges`, where a computer tests it.
//!
//! Each driver borrows its parts from the bench. Dropped at any point, it leaves its pin at rest and its timer off.

#![expect(dead_code, unused_imports, reason = "no service sends or hears yet")]

use core::sync::atomic::AtomicU32;

use embassy_stm32::{
    Peri, PeripheralType,
    gpio::{Flex, Level, Pin, Speed},
    peripherals::{DMA2_CH1, DMA2_CH2, PA2},
    rcc::{self, RccPeripheral},
};

use crate::turns::{hold, reset};

mod carrier;
mod comparator;
pub mod ibutton;
pub mod infrared;
mod player;
mod recorder;
pub mod rfid;
pub mod subghz;
mod wave;

pub use comparator::{Ear, Listener};
pub use player::Stopped;
pub use recorder::Recorder;

/// How many places each ring has. A card that turns the phase needs a new one every 16 us, so half of a ring lasts 4 ms
/// with it. That is longer than the display takes for a picture, which no other task gets a turn in.
const LENGTH: usize = 512;

/// One for each channel below. Whoever has the channels has these.
pub(crate) static RINGS: [[AtomicU32; LENGTH]; 2] = [const { [const { AtomicU32::new(0) }; LENGTH] }; 2];

/// The two channels that every signal of the bench goes through, in one direction at a time.
pub struct Dma<'b> {
    pub first: Peri<'b, DMA2_CH1>,
    pub second: Peri<'b, DMA2_CH2>,
}

impl Dma<'_> {
    fn reborrow(&mut self) -> Dma<'_> {
        Dma { first: self.first.reborrow(), second: self.second.reborrow() }
    }
}

/// A timer that starts from nothing, and is off again when this is dropped.
struct Clocked<'b, T: PeripheralType + RccPeripheral>(Peri<'b, T>);

impl<'b, T: PeripheralType + RccPeripheral> Clocked<'b, T> {
    fn new(mut timer: Peri<'b, T>) -> Self {
        reset(&mut timer);
        rcc::enable_and_reset::<T>();
        Self(timer)
    }
}

impl<T: PeripheralType + RccPeripheral> Drop for Clocked<'_, T> {
    fn drop(&mut self) {
        reset(&mut self.0);
    }
}

/// What pulls at the antenna while it is high. It is low while somebody uses the antenna, and high again afterwards, as
/// the bench has it.
struct Pull<'b>(Peri<'b, PA2>);

impl<'b> Pull<'b> {
    fn off(pin: Peri<'b, PA2>) -> Self {
        let mut pull = Self(pin);
        pull.set(Level::Low);
        pull
    }

    fn set(&mut self, level: Level) {
        hold(self.0.reborrow(), level);
    }
}

impl Drop for Pull<'_> {
    fn drop(&mut self) {
        self.set(Level::High);
    }
}

/// The contact of the iButton while RFID works. It is on the same antenna, and has to be low there.
fn ground<'b>(contact: Peri<'b, impl Pin>) -> Flex<'b> {
    let mut contact = Flex::new(contact);
    contact.set_low();
    contact.set_as_input_output(Speed::Low);
    contact
}
