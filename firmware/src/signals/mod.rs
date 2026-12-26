// SPDX-License-Identifier: GPL-3.0-only

//! Pulses from the pins of the radios, and pulses to them.
//!
//! A timer and DMA catch and make every edge, so none waits for the core. The core only has to come back before a ring is
//! full or empty, and when it does not, that is an error that somebody hears about. What the numbers in the registers
//! mean is in `crates/edges`, where a computer tests it.
//!
//! Each driver borrows its parts from the bench. Dropped at any point, it leaves its pin at rest and its timer off.
//!
//! What this rests on, and what the first test on a device has to show, is in docs/architecture/signals.md.

#![expect(dead_code, unused_imports, reason = "no service sends or hears yet")]

use core::{cell::Cell, sync::atomic::AtomicU32, task::Context};

use embassy_stm32::{
    Peri, PeripheralType,
    gpio::{Flex, Level, Pin, Speed},
    peripherals::{DMA2_CH1, DMA2_CH2, PA2},
    rcc::{self, RccPeripheral},
};
use embassy_time::{Duration, Instant};
use oxiflipper_ports::WakerSlot;

use crate::turns::{hold, reset};

mod carrier;
mod comparator;
pub mod ibutton;
pub mod infrared;
mod mirror;
mod player;
mod recorder;
pub mod rfid;
pub mod subghz;
mod wave;

pub use comparator::{Ear, Listener};
pub use mirror::Pin17;
pub use player::Stopped;
pub use recorder::Recorder;

/// The memory that DMA goes round in, one ring for each channel, as large as the job needs. What a ring holds is how long
/// nobody has to come: with infrared, 512 places last for seconds, and with a card that turns the phase of its field,
/// which needs one every 16 us, 1024 last for 16 ms.
///
/// The memory itself is there for ever, also when a driver is forgotten and DMA goes on. The lifetime says who has it.
pub struct Rings<'b> {
    first: &'b [AtomicU32],
    second: &'b [AtomicU32],
}

impl Rings<'static> {
    /// 8 bytes for each place.
    pub fn new<const LENGTH: usize>(memory: &'static mut [[AtomicU32; LENGTH]; 2]) -> Self {
        const {
            assert!(LENGTH.is_multiple_of(2), "DMA says when it is halfway");
            assert!(LENGTH >= 64, "a look takes 32 of them");
            assert!(LENGTH <= u16::MAX as usize, "DMA counts no further");
        }
        let [first, second] = memory;
        Self { first, second }
    }
}

impl Rings<'_> {
    pub fn reborrow(&mut self) -> Rings<'_> {
        Rings { first: self.first, second: self.second }
    }

    const fn length(&self) -> usize {
        self.first.len()
    }
}

/// The two channels that every signal of the bench goes through, in one direction at a time.
pub struct Dma<'b> {
    pub first: Peri<'b, DMA2_CH1>,
    pub second: Peri<'b, DMA2_CH2>,
    pub rings: Rings<'b>,
}

impl Dma<'_> {
    fn reborrow(&mut self) -> Dma<'_> {
        Dma { first: self.first.reborrow(), second: self.second.reborrow(), rings: self.rings.reborrow() }
    }
}

/// The same for two that are there at once, such as an ear and an emitter in the hands of one job. Whoever comes first
/// has it, until it rests.
pub struct Lane<'b> {
    dma: Dma<'b>,
    is_taken: Cell<bool>,
    waiting: WakerSlot,
}

impl<'b> Lane<'b> {
    pub fn new(dma: Dma<'b>) -> Self {
        Self { dma, is_taken: Cell::new(false), waiting: WakerSlot::new() }
    }

    /// None while the other one has it.
    ///
    /// # Safety
    ///
    /// The channels are not used any more when the second of the two is dropped.
    pub(crate) unsafe fn take(&self) -> Option<(Dma<'_>, Taken<'_>)> {
        if self.is_taken.replace(true) {
            return None;
        }
        let Dma { first, second, rings } = &self.dma;
        // SAFETY: nobody else has them while this is taken, and the caller sees to it that they are free after it.
        let (first, second) = unsafe { (first.clone_unchecked(), second.clone_unchecked()) };
        Some((Dma { first, second, rings: Rings { ..*rings } }, Taken(self)))
    }

    /// Wakes that one when it is free again.
    pub(crate) fn wake_when_free(&self, cx: &Context<'_>) {
        self.waiting.register(cx.waker());
    }
}

pub(crate) struct Taken<'l>(&'l Lane<'l>);

impl Drop for Taken<'_> {
    fn drop(&mut self) {
        self.0.is_taken.set(false);
        self.0.waiting.wake();
    }
}

/// The task is woken then, or before if something else wakes it.
pub(crate) fn wake_after(cx: &Context<'_>, time: Duration) {
    embassy_time_driver::schedule_wake((Instant::now() + time).as_ticks(), cx.waker());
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
