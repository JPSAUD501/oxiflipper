// SPDX-License-Identifier: GPL-3.0-only

use core::{cell::Cell, future::poll_fn, task::Poll};

use oxiflipper_ports::WakerSlot;

/// Tells who has the shell that an app did something. It also tells one who only looks later.
#[derive(Debug, Default)]
pub struct Bell {
    has_rung: Cell<bool>,
    shell: WakerSlot,
}

impl Bell {
    pub const fn new() -> Self {
        Self { has_rung: Cell::new(false), shell: WakerSlot::new() }
    }

    pub fn ring(&self) {
        self.has_rung.set(true);
        self.shell.wake();
    }

    /// Comes back when it rang since the last time.
    pub async fn rung(&self) {
        poll_fn(|cx| {
            self.shell.register(cx.waker());
            if self.has_rung.take() { Poll::Ready(()) } else { Poll::Pending }
        })
        .await;
    }
}
