// SPDX-License-Identifier: GPL-3.0-only

//! Our own code that is not in flash: the file that has a part of the firmware, how it is checked and put in its place,
//! and which memory it gets.
//!
//! A module is native code of the same build as the firmware, with nothing between the two. So only the exact file of
//! this build may ever run. The firmware has a [`Manifest`] with the hash of each, and [`read`] compares it before anyone
//! jumps there. This crate only moves bytes, and the jump is in `firmware`.

#![no_std]
#![forbid(unsafe_code)]

mod bytes;
mod callers;
mod file;
mod guard;
mod lent;
mod load;
mod moves;
mod shelf;
mod store;

pub use bytes::{Bytes, Unfilled, fill};
pub use callers::callers;
pub use file::{
    ALIGN, Build, END, FOLDER, Group, HEADER, Lengths, Listed, Manifest, Needed, Record, Sum, Version, header, origin,
};
pub use guard::{GUARD, guard};
pub use load::{Beside, Refusal, Source, read};
pub use moves::{Mover, Moves, NotAMove};
pub use oxiflipper_packed as packed;
pub use shelf::Shelf;
pub use store::{Away, Both, Files, Ground, Lack, Store, Task, Trouble};
