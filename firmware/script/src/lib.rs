// SPDX-License-Identifier: GPL-3.0-only

//! The script engine in pieces that are on the SD card, and where each of them and the firmware meet: the two
//! [halves](Reader), what the engine has beside them for the scripts that use it, and the modules of the device that a script
//! asks for with `require`.

#![no_std]
#![deny(unsafe_code)]

mod halves;

use core::cell::Cell;

use oxiflipper_area_scripts::engine::{ASKS, Asks, Chore, Does, Folders, Module, Which, folders};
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
    /// What a script asks for with `require`.
    Device(Module),
    /// What the module of the files has beside it, for the scripts that do more with them.
    Folders(Folders),
    /// What every script asks for a few times.
    Asks(Asks),
    /// What takes the place of a half until it is done.
    Chore(Does),
}

impl Brings {
    pub const FOLDERS: Self = Self::Folders(folders);
    pub const ASKS: Self = Self::Asks(ASKS);

    pub const fn chore(chore: Chore) -> Self {
        Self::Chore(chore.code())
    }

    /// What this one brings.
    pub const fn device(which: Which) -> Self {
        match Module::of(which) {
            Some(module) => Self::Device(module),
            None => panic!("nothing here does what it needs"),
        }
    }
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

/// Makes a library a module that brings this.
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
