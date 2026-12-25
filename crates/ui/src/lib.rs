// SPDX-License-Identifier: GPL-3.0-only

//! What every screen runs in, and what an area is written against: keys and time go in, pictures and work to do come
//! out. Nothing here knows the hardware, so the firmware and the simulator run the same code. The screens themselves are
//! in `areas`, each area in a crate of its own.

#![no_std]
#![forbid(unsafe_code)]

mod app;
mod area;
mod fingers;
mod guards;
mod lock;
mod look;
pub mod options;
mod shell;
mod shown;
pub mod words;
mod work;

pub use app::{App, Change, End, Nature, Says};
pub use area::{Area, Around, Card, Entry, Pick, Planned, Returned, Route, Sight, Step, To};
pub use lock::Code;
pub use look::Look;
pub use options::{Choice, NoOptions, Options};
pub use shell::{Condition, Settings, Shell};
pub use shown::Shown;
pub use words::{Both, Language};
pub use work::{By, Ending, NoWork, Order, Permit, Place, Rooms, Told, Work};
