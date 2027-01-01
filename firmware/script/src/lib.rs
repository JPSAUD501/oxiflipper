// SPDX-License-Identifier: GPL-3.0-only

//! The script engine in pieces that are on the SD card, and where each of them and the firmware meet: the two
//! [halves](Reader), and what the engine has beside them for the scripts that use it.

#![no_std]
#![deny(unsafe_code)]

mod halves;

use core::cell::Cell;

use oxiflipper_script::{Curves, Natives};

pub use halves::{Held, Opened, Reader, Runner};
#[doc(hidden)]
pub use oxiflipper_modules::borrow_from_the_firmware;

/// The start of a module, which is the start of its image too.
#[repr(C)]
pub struct Head {
    /// Whom it tells that it panicked. The firmware writes it before anything else, and finds on the stack where it was.
    panicked: Cell<Panicked>,
    pub brings: Brings,
}

/// What a module is for.
#[derive(Clone, Copy)]
pub enum Brings {
    /// The two halves of the engine.
    Reader(Reader),
    Runner(Runner),
    /// What it has beside them, for the scripts that use it.
    Natives(Natives),
    Curves(Curves),
}

pub type Panicked = fn() -> !;

// SAFETY: all our tasks run in one interrupt, and a module is only used from there.
#[allow(unsafe_code, reason = "a `Cell` in a `static`")]
unsafe impl Sync for Head {}

impl Head {
    #[doc(hidden)]
    pub const fn new(brings: Brings) -> Self {
        fn nobody() -> ! {
            loop {
                core::hint::spin_loop();
            }
        }
        Self { panicked: Cell::new(nobody), brings }
    }

    pub fn tell_panics_to(&self, whom: Panicked) {
        self.panicked.set(whom);
    }

    #[doc(hidden)]
    pub fn panic(&self) -> ! {
        self.panicked.get()()
    }
}

/// Makes a program a module that brings this.
#[macro_export]
macro_rules! module {
    ($brings:expr) => {
        #[used]
        #[unsafe(no_mangle)]
        #[unsafe(link_section = ".head")]
        static HEAD: $crate::Head = $crate::Head::new($brings);

        $crate::borrow_from_the_firmware!();

        /// Whoever reads the `PanicInfo` brings the path of every file with a panic into the module.
        #[panic_handler]
        fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
            HEAD.panic()
        }
    };
}
