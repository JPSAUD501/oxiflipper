// SPDX-License-Identifier: GPL-3.0-only

//! What stands behind the commands of the cable that use a radio, the contacts or the speaker.
//!
//! `oxiflipper-device` has the words of the command line, and one door for each area. Here is what opens those doors: each
//! one turns what a command asks into a work of the area, the same that its screens and a paired program ask for, and
//! what the job finds into what the command prints. No reader and no sender is here.
//!
//! ```text
//! console -> commands of an area -> its door -> Station -> the job of the area, over the ports
//!                                                  |
//!                                  Host: the shell and the runners of the device
//! ```
//!
//! Only one command goes on at a time, and it takes its area as a [loan](oxiflipper_app::Loan) from the runners of the
//! screens. So whoever comes second hears who has the radio, on both sides. While a command has something, the display
//! shows that a program acts, and the Back that stops a paired program stops the command.
//!
//! What a job finds goes to the command piece by piece. When the cable is slow the job waits for it, and nothing is
//! gathered here.

#![no_std]
#![forbid(unsafe_code)]

mod infrared;
mod station;
mod taking;

pub use infrared::InfraredDoor;
pub use station::{Doing, Due, Host, Station};
pub use taking::{Takes, Taking};

use oxiflipper_area_infrared as area_infrared;
use oxiflipper_console::Effect;
use oxiflipper_ui::{Ending, Work as _};

/// What the person chose on the screens that a command follows too.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Settings {
    /// Where the infrared light goes out.
    pub infrared: area_infrared::Through,
}

impl Default for Settings {
    fn default() -> Self {
        Self { infrared: area_infrared::Through::Inside }
    }
}

/// A work of one of the areas.
#[allow(clippy::large_enum_variant, reason = "there is only one, and no heap for it")]
pub(crate) enum Work {
    Infrared(area_infrared::Work),
}

impl Work {
    fn effect(&self) -> Effect {
        match self {
            Self::Infrared(work) => work.effect(),
        }
    }
}

/// What it finds.
#[allow(clippy::large_enum_variant, reason = "there are only a few, and no heap for them")]
pub(crate) enum Found {
    Infrared(area_infrared::Found),
    /// The last one of each job that nobody stopped.
    Over(Ending),
}

impl From<area_infrared::Work> for Work {
    fn from(work: area_infrared::Work) -> Self {
        Self::Infrared(work)
    }
}

impl From<area_infrared::Found> for Found {
    fn from(found: area_infrared::Found) -> Self {
        Self::Infrared(found)
    }
}
