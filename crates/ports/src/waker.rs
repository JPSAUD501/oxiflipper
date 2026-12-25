// SPDX-License-Identifier: GPL-3.0-only

use core::cell::Cell;
use core::fmt;
use core::task::Waker;

/// Who waits for something, for a driver to wake. There is room for one: another that comes wakes the one before, which
/// then asks again.
#[derive(Default)]
pub struct WakerSlot(Cell<Option<Waker>>);

impl WakerSlot {
    pub const fn new() -> Self {
        Self(Cell::new(None))
    }

    pub fn register(&self, waker: &Waker) {
        let kept = match self.0.take() {
            Some(old) if old.will_wake(waker) => old,
            old => {
                if let Some(old) = old {
                    old.wake();
                }
                waker.clone()
            }
        };
        self.0.set(Some(kept));
    }

    pub fn wake(&self) {
        if let Some(waker) = self.0.take() {
            waker.wake();
        }
    }
}

impl fmt::Debug for WakerSlot {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("WakerSlot")
    }
}
