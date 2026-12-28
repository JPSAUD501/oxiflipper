// SPDX-License-Identifier: GPL-3.0-only

use core::{
    cell::Cell,
    future::poll_fn,
    task::{Context, Poll},
};

use oxiflipper_ports::WakerSlot;

use crate::Tally;

/// What the device itself has to say to the pins, on its way to the adapter.
pub struct Own {
    said: Cell<Option<Said>>,
    /// An adapter works, so whatever comes goes out.
    is_open: Cell<bool>,
    came: WakerSlot,
    /// There is room again.
    left: WakerSlot,
}

#[derive(Clone, Copy)]
struct Said {
    bytes: [u8; Own::MOST],
    count: usize,
}

impl Default for Own {
    fn default() -> Self {
        Self::new()
    }
}

impl Own {
    /// They leave in one piece.
    pub const MOST: usize = 64;

    pub const fn new() -> Self {
        Self { said: Cell::new(None), is_open: Cell::new(false), came: WakerSlot::new(), left: WakerSlot::new() }
    }

    /// Takes the next ones, and says how many. While no adapter works it takes none.
    pub fn poll_say(&self, context: &mut Context<'_>, bytes: &[u8]) -> Poll<usize> {
        if !self.is_open.get() || self.said.get().is_some() {
            self.left.register(context.waker());
            return Poll::Pending;
        }
        let mut said = Said { bytes: [0; _], count: 0 };
        for (place, byte) in said.bytes.iter_mut().zip(bytes) {
            *place = *byte;
            said.count += 1;
        }
        if said.count > 0 {
            self.said.set(Some(said));
            self.came.wake();
        }
        Poll::Ready(said.count)
    }

    pub(crate) async fn next(&self, room: &mut [u8; Self::MOST]) -> usize {
        let Said { bytes, count } = poll_fn(|context| match self.said.take() {
            Some(said) => Poll::Ready(said),
            None => {
                self.came.register(context.waker());
                Poll::Pending
            }
        })
        .await;
        *room = bytes;
        self.left.wake();
        count
    }

    /// For as long as an adapter works.
    pub(crate) fn open<'o>(&'o self, tally: &'o Tally) -> Open<'o> {
        self.is_open.set(true);
        self.left.wake();
        Open { own: self, tally }
    }
}

pub(crate) struct Open<'o> {
    own: &'o Own,
    tally: &'o Tally,
}

impl Drop for Open<'_> {
    fn drop(&mut self) {
        self.own.is_open.set(false);
        if let Some(Said { count, .. }) = self.own.said.take() {
            self.tally.lost_to_pin(count as u32);
        }
    }
}
