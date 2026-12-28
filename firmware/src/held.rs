// SPDX-License-Identifier: GPL-3.0-only

use core::sync::atomic::{AtomicU32, Ordering::Relaxed};

use embassy_sync::{blocking_mutex::raw::CriticalSectionRawMutex, signal::Signal};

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

static STILL: Count = Count::new();
static KEEPS_STILL: Signal<CriticalSectionRawMutex, ()> = Signal::new();

/// For timed work that the motor or the speaker would disturb: both pull at the battery, and one of them shakes. Neither
/// does anything until this is dropped.
pub fn keep_still() -> Held {
    let held = STILL.hold();
    KEEPS_STILL.signal(());
    held
}

pub fn is_still() -> bool {
    STILL.is_held()
}

/// Waits until somebody asks for it.
pub async fn stillness() {
    while !is_still() {
        KEEPS_STILL.wait().await;
    }
}
