// SPDX-License-Identifier: GPL-3.0-only

use core::sync::atomic::{AtomicU32, Ordering::Relaxed};

/// Something that lasts for as long as at least one asks for it.
pub struct Count(AtomicU32);

/// One that asks, until this is dropped.
pub struct Held(&'static Count);

impl Count {
    pub const fn new() -> Self {
        Self(AtomicU32::new(0))
    }

    pub fn hold(&'static self) -> Held {
        self.0.fetch_add(1, Relaxed);
        Held(self)
    }

    pub fn is_held(&self) -> bool {
        self.0.load(Relaxed) != 0
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        self.0.0.fetch_sub(1, Relaxed);
    }
}
