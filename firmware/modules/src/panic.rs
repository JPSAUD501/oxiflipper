// SPDX-License-Identifier: GPL-3.0-only

//! The end of a panic, which is the one of the firmware.

#![allow(unsafe_code)]

use core::{cell::Cell, hint};

/// It finds on the stack where the panic was.
pub type Panicked = fn() -> !;

/// Whom a part tells that it panicked. The firmware writes it before any code of the part runs.
#[repr(transparent)]
pub(crate) struct Panics(Cell<Panicked>);

pub(crate) static PANICS: Panics = Panics(Cell::new(nobody));

// SAFETY: all our tasks run in one interrupt, and a part is only used from there.
unsafe impl Sync for Panics {}

impl Panics {
    pub(crate) fn tell(&self, whom: Panicked) {
        self.0.set(whom);
    }
}

fn nobody() -> ! {
    loop {
        hint::spin_loop();
    }
}

/// Whoever reads the `PanicInfo` brings the path of every file with a panic into the part.
#[cfg(feature = "code")]
#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    PANICS.0.get()()
}
