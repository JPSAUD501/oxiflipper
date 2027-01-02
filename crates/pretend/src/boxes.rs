// SPDX-License-Identifier: GPL-3.0-only

use std::{cell::Cell, future::poll_fn, rc::Rc, task::Poll};

use oxiflipper_ports::WakerSlot;
use oxiflipper_shortcuts::Places;

/// The memory of this computer, for what goes between the files and the first screens. It can be full.
#[derive(Clone, Default)]
pub struct Boxes(Rc<State>);

#[derive(Default)]
struct State {
    is_full: Cell<bool>,
    waits: WakerSlot,
}

impl Boxes {
    pub fn set_full(&self, is_full: bool) {
        self.0.is_full.set(is_full);
        self.0.waits.wake();
    }
}

impl Places for Boxes {
    type Place<T: Unpin> = Box<T>;

    fn place<T: Unpin>(&self, make: impl FnOnce() -> T) -> Option<Box<T>> {
        (!self.0.is_full.get()).then(|| Box::new(make()))
    }

    async fn wait(&self) {
        poll_fn(|cx| {
            self.0.waits.register(cx.waker());
            if self.0.is_full.get() { Poll::Pending } else { Poll::Ready(()) }
        })
        .await;
    }
}
