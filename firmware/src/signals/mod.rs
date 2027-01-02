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

#![expect(dead_code, reason = "no service sends or hears yet")]
#![allow(unused_imports, reason = "an example takes only the drivers that it tries")]

use core::{cell::Cell, mem, ptr::slice_from_raw_parts, sync::atomic::AtomicU32, task::Context};

use embassy_stm32::{
    Peri,
    dma::{Channel, Request, Transfer, TransferOptions},
    gpio::{Flex, Level, Pin, Speed},
    pac::common::{RW, Reg},
    peripherals::{DMA2_CH1, DMA2_CH2, PA2},
};
use embassy_time::{Duration, Instant};
use oxiflipper_edges::Width;
use oxiflipper_ports::WakerSlot;

use crate::turns::{Clocked, hold};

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

pub use comparator::{Comparator, Ear, Listener};
pub use mirror::Pin17;
pub use player::Stopped;
pub(crate) use player::now;
pub use recorder::Recorder;

/// The memory that DMA goes round in, one ring for each channel, as large as the job needs. What a ring holds is how long
/// nobody has to come: with infrared, 512 places last for seconds, and with a card that turns the phase of its field,
/// which needs one every 16 us, 1024 with two in each last for 32 ms.
///
/// The memory itself is there for ever, also when a driver is forgotten and DMA goes on. The lifetime says who has it.
pub struct Rings<'b> {
    first: &'b [AtomicU32],
    second: &'b [AtomicU32],
}

impl Rings<'static> {
    /// 8 bytes for each place.
    pub fn new<const LENGTH: usize>(memory: &'static mut [[AtomicU32; LENGTH]; 2]) -> Self {
        Self::again(memory)
    }

    /// For memory that somebody has for good, and that is lent again and again. Whoever does that sees to it that only one
    /// of them is there at a time, or both hear nonsense.
    pub fn again<const LENGTH: usize>(memory: &'static [[AtomicU32; LENGTH]; 2]) -> Self {
        const { Self::fits(LENGTH) }
        let [first, second] = memory;
        Self { first, second }
    }

    const fn fits(length: usize) {
        assert!(length.is_multiple_of(8), "DMA says when it is halfway, and an answer of NFC is made in eighths");
        assert!(length >= 64, "a look takes 32 of them");
        assert!(length <= u16::MAX as usize / 2, "DMA counts no further");
    }
}

impl<'b> Rings<'b> {
    /// For memory that somebody else has after this, and that is free again only once the DMA stands still.
    ///
    /// # Safety
    /// Whoever has a driver with them drops it, and never forgets it: the DMA would go on in memory of somebody else.
    pub unsafe fn lent<const LENGTH: usize>(memory: &'b mut [[AtomicU32; LENGTH]; 2]) -> Self {
        const { Rings::fits(LENGTH) }
        let [first, second] = memory;
        Self { first, second }
    }

    pub fn reborrow(&mut self) -> Rings<'_> {
        Rings { first: self.first, second: self.second }
    }

    const fn length(&self) -> usize {
        self.first.len()
    }

    /// The one of the first channel.
    pub(crate) const fn first(&self) -> &'b [AtomicU32] {
        self.first
    }
}

/// The two channels that every signal of the bench goes through, in one direction at a time.
pub struct Dma<'b> {
    pub first: Peri<'b, DMA2_CH1>,
    pub second: Peri<'b, DMA2_CH2>,
    pub rings: Rings<'b>,
}

impl<'b> Dma<'b> {
    pub(crate) fn reborrow(&mut self) -> Dma<'_> {
        Dma { first: self.first.reborrow(), second: self.second.reborrow(), rings: self.rings.reborrow() }
    }

    /// # Safety
    ///
    /// Only one of the two is used at a time.
    pub(crate) unsafe fn clone_unchecked(&self) -> Self {
        // SAFETY: the caller sees to it.
        let (first, second) = unsafe { (self.first.clone_unchecked(), self.second.clone_unchecked()) };
        Self { first, second, rings: Rings { ..self.rings } }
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
        // SAFETY: nobody else has them while this is taken, and the caller sees to it that they are free after it.
        Some((unsafe { self.dma.clone_unchecked() }, Taken(self)))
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

/// Brings what is in a ring to a register, in numbers of this width.
///
/// # Safety
///
/// Only for whoever has the memory, which has to be there for as long as DMA goes on, and for a register that is written
/// in this way.
unsafe fn write<'b>(
    mut channel: Channel<'b>,
    request: Request,
    from: &'b [AtomicU32],
    width: Width,
    to: Reg<u32, RW>,
    options: TransferOptions,
) -> Transfer<'b> {
    let (from, length, to) = (from.as_ptr(), from.len(), to.as_ptr());
    // SAFETY: the caller sees to it, and two halves are as large as a whole and need no more alignment. The transfer has the
    // channel itself and no reference to the variable, which ends here.
    unsafe {
        let transfer = match width {
            Width::ThirtyTwo => {
                channel.write_raw(request, slice_from_raw_parts(from.cast::<u32>(), length), to, options)
            }
            Width::Sixteen => {
                channel.write_raw(request, slice_from_raw_parts(from.cast::<u16>(), 2 * length), to, options)
            }
        };
        mem::transmute::<Transfer<'_>, Transfer<'b>>(transfer)
    }
}

/// # Safety
///
/// As with [`write`], for a register that loses nothing when it is read.
pub(crate) unsafe fn read<'b>(
    mut channel: Channel<'b>,
    request: Request,
    from: Reg<u32, RW>,
    to: &'b [AtomicU32],
    options: TransferOptions,
) -> Transfer<'b> {
    let to: *mut [u32] = core::ptr::slice_from_raw_parts_mut(to.as_ptr().cast_mut().cast(), to.len());
    // SAFETY: as there, and an atomic number can be written to.
    unsafe {
        let transfer = channel.read_raw(request, from.as_ptr(), to, options);
        mem::transmute::<Transfer<'_>, Transfer<'b>>(transfer)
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
