// SPDX-License-Identifier: GPL-3.0-only

use core::{cell::RefCell, future::poll_fn, task::Poll};

use oxiflipper_ports::WakerSlot;
use oxiflipper_signal::Pulse;

use crate::place::{pack, unpack};

/// Pulses on their way to a file or from one, while the SD card is slow. One puts them in, and another one of the same
/// task takes them.
pub(crate) struct Fifo<'p> {
    inside: RefCell<Inside<'p>>,
    changed: WakerSlot,
}

struct Inside<'p> {
    places: &'p mut [[u8; 4]],
    first: usize,
    count: usize,
    is_closed: bool,
}

/// It was full, so what came after it is lost.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Full;

impl<'p> Fifo<'p> {
    pub fn new(memory: &'p mut [u8]) -> Self {
        let inside = Inside { places: memory.as_chunks_mut().0, first: 0, count: 0, is_closed: false };
        Self { inside: RefCell::new(inside), changed: WakerSlot::new() }
    }

    pub fn push(&self, pulse: Pulse) -> Result<(), Full> {
        let inside = &mut *self.inside.borrow_mut();
        let size = inside.places.len();
        if inside.count == size {
            return Err(Full);
        }
        inside.places[(inside.first + inside.count) % size] = pack(pulse);
        inside.count += 1;
        self.changed.wake();
        Ok(())
    }

    pub fn pop(&self) -> Option<Pulse> {
        let inside = &mut *self.inside.borrow_mut();
        if inside.count == 0 {
            return None;
        }
        let pulse = unpack(inside.places[inside.first]);
        inside.first = (inside.first + 1) % inside.places.len();
        inside.count -= 1;
        self.changed.wake();
        Some(pulse)
    }

    /// Nothing more comes.
    pub fn close(&self) {
        self.inside.borrow_mut().is_closed = true;
        self.changed.wake();
    }

    /// Waits until it has something, or never will.
    pub async fn filled(&self) {
        self.until(|inside| inside.count > 0 || inside.is_closed).await;
    }

    /// Waits until there is room for so many, or it is closed and has all that ever comes.
    pub async fn has_room(&self, count: usize) {
        self.until(|inside| inside.count + count <= inside.places.len()).await;
    }

    /// Waits until it is half full, or has all that ever comes.
    pub async fn half(&self) {
        self.until(|inside| 2 * inside.count >= inside.places.len() || inside.is_closed).await;
    }

    pub fn is_over(&self) -> bool {
        let inside = self.inside.borrow();
        inside.count == 0 && inside.is_closed
    }

    async fn until(&self, is_so: impl Fn(&Inside<'_>) -> bool) {
        poll_fn(|cx| {
            if is_so(&self.inside.borrow()) {
                return Poll::Ready(());
            }
            self.changed.register(cx.waker());
            Poll::Pending
        })
        .await;
    }
}
