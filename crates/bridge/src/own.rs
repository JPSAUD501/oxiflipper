// SPDX-License-Identifier: GPL-3.0-only

use core::{
    cell::Cell,
    future::poll_fn,
    task::{Context, Poll},
};

use oxiflipper_ports::WakerSlot;

/// What the device itself sends to the pin, between what the computer sends there. It is said once the message before it
/// is on the wire, so it is never in the middle of one that has at most [`MOST`](crate::MOST) bytes.
pub struct Own {
    bytes: Cell<[u8; ROOM]>,
    count: Cell<usize>,
    /// There is an adapter that takes them to the pin.
    is_on: Cell<bool>,
    room: WakerSlot,
    more: WakerSlot,
}

const ROOM: usize = 64;

impl Default for Own {
    fn default() -> Self {
        Self::new()
    }
}

impl Own {
    pub const fn new() -> Self {
        Self {
            bytes: Cell::new([0; ROOM]),
            count: Cell::new(0),
            is_on: Cell::new(false),
            room: WakerSlot::new(),
            more: WakerSlot::new(),
        }
    }

    /// Takes the bytes that go out next, at least one, as soon as those before are on their way. While there is no adapter
    /// it takes none.
    pub fn poll_put(&self, cx: &mut Context<'_>, bytes: &[u8]) -> Poll<usize> {
        if !self.is_on.get() || self.count.get() > 0 {
            self.room.register(cx.waker());
            return Poll::Pending;
        }
        let mut kept = [0; ROOM];
        let count = kept.iter_mut().zip(bytes).map(|(kept, byte)| *kept = *byte).count();
        self.bytes.set(kept);
        self.count.set(count);
        self.more.wake();
        Poll::Ready(count)
    }

    /// An adapter begins, or it ends. It gives how many of them no pin gets any more.
    pub(crate) fn is_on(&self, is_on: bool) -> usize {
        self.is_on.set(is_on);
        self.room.wake();
        self.count.take()
    }

    /// Puts them at the start of the room, and says how many they are.
    pub(crate) fn take(&self, room: &mut [u8]) -> usize {
        let count = self.count.take();
        room.iter_mut().zip(self.bytes.get()).take(count).for_each(|(room, byte)| *room = byte);
        self.room.wake();
        count
    }

    pub(crate) async fn arrive(&self) {
        poll_fn(|cx| {
            self.more.register(cx.waker());
            if self.count.get() > 0 { Poll::Ready(()) } else { Poll::Pending }
        })
        .await;
    }
}
