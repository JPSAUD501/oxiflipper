// SPDX-License-Identifier: GPL-3.0-only

//! What every screen runs in, and what an area is written against: keys and time go in, pictures and work to do come
//! out. Nothing here knows the hardware, so the firmware and the simulator run the same code. The screens themselves are
//! in `areas`, each area in a crate of its own.

#![no_std]
#![forbid(unsafe_code)]

mod app;
mod area;
mod arrows;
mod beside;
mod condition;
mod dolphin;
mod favorites;
mod fingers;
mod guards;
mod guests;
mod lock;
mod look;
mod opening;
pub mod options;
mod sdcard;
pub mod settings;
mod shell;
mod shown;
mod system;
mod taken;
mod window;
pub mod words;
mod work;

pub use app::{App, Change, Device, End, Nature, Says, Wish};
pub use area::{
    Answer, Area, Around, At, Card, Entry, Errand, Kinds, Pick, Planned, Returned, Route, Sight, Spot, Step, Thing,
    Title, To,
};
pub use arrows::{Arrow, Arrows, AtHome};
pub use beside::{Beside, Goes, Marks};
pub use condition::{Condition, Date, Half, Programs};
pub use dolphin::{Deed, Dolphin, Group, Mood};
pub use favorites::{Edit, Favorites, Target};
pub use guests::{Arrival, Guest, Rank, Reply, Yes};
pub use lock::{Answer as PasscodeAnswer, Code, Erase, Erased, LockRecord, Tries};
pub use look::Look;
pub use opening::{Problem, Reason, Said};
pub use options::{Choice, Groups, NoOptions, Options};
pub use sdcard::{BadCard, CardProblem, CardTrouble, SdCard, card_code};
pub use settings::Settings;
pub use shell::{Has, LENT_PICTURE, Lets, REFUSED_FOR, Shell, Unchanged};
pub use shown::{Known, Shown};
#[doc(hidden)]
pub use system::is_name;
pub use system::{LARGEST_AREA, LARGEST_HELD, OPEN, Registry, Screens, System, With};
pub use taken::{Shared, Take, Taken};
pub use window::Window;
pub use words::{Both, Language};
pub use work::{By, Ending, NoWork, Order, Permit, Place, Rooms, Told, Work};
/// What [`areas!`] says of the design and of the protocol, so that a registry needs neither.
#[doc(hidden)]
pub use {oxiflipper_design::Touch, oxiflipper_protocol::oxi};
