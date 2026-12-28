// SPDX-License-Identifier: GPL-3.0-only

//! The script engine in pieces that are on the SD card, and where each of them and the firmware meet: the two
//! [halves](Reader), and what the engine has beside them for the scripts that use it.

#![no_std]
#![deny(unsafe_code)]

mod halves;

use core::{cell::Cell, panic::Location};

use oxiflipper_script::{Curves, Natives};

pub use halves::{Held, Opened, Reader, Runner};
#[doc(hidden)]
pub use oxiflipper_modules::borrow_from_the_firmware;

/// The start of a module, which is the start of its image too.
#[repr(C)]
pub struct Head {
    /// Whom it tells where it panicked. The firmware writes it before anything else. It gets no message, so that no module
    /// has the code that would put one together.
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

pub type Panicked = fn(Option<&Location<'_>>) -> !;

// SAFETY: all our tasks run in one interrupt, and a module is only used from there.
#[allow(unsafe_code, reason = "a `Cell` in a `static`")]
unsafe impl Sync for Head {}

impl Head {
    #[doc(hidden)]
    pub const fn new(brings: Brings) -> Self {
        fn nobody(_: Option<&Location<'_>>) -> ! {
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
    pub fn panic(&self, at: Option<&Location<'_>>) -> ! {
        self.panicked.get()(at)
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

        #[panic_handler]
        fn panic(info: &core::panic::PanicInfo<'_>) -> ! {
            HEAD.panic(info.location())
        }
    };
}
