// SPDX-License-Identifier: GPL-3.0-only

//! What takes long whatever the code for it does, and is more code than a script has room for beside it. So it is in files
//! of its own, and each takes the place of the half that runs, which comes back after it.
//!
//! A chore has all that it needs in the [`Job`] of its module, and puts there what came of it. Nothing that it leaves there
//! may have an address in its own code: that is gone when the script goes on.

use oxiflipper_ports::{Stand, Stopped};

use super::devices::{Job, States};
use super::{Ports, storage, subghz, usbdisk};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Chore {
    /// Copies what is on the card, or throws it away with all that is in it.
    Files,
    /// Makes a disk image.
    Image,
    /// Sends a file below 1 GHz.
    Send,
}

/// The code of one. When it is stopped, the next job of the script begins it again. It stands on a stack of its own, for
/// which there is room beside it, because it goes deeper than the one of the engine.
pub type Does = fn(&mut States, &mut Job, &mut Ports<'_>, Stand<'_>) -> Result<(), Stopped>;

impl Chore {
    /// The name of its file.
    pub const fn module(self) -> &'static str {
        match self {
            Self::Files => "script_files",
            Self::Image => "script_image",
            Self::Send => "script_send",
        }
    }

    pub const fn code(self) -> Does {
        match self {
            Self::Files => storage::moves,
            Self::Image => usbdisk::makes,
            Self::Send => subghz::sends,
        }
    }
}
