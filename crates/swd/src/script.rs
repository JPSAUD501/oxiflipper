// SPDX-License-Identifier: GPL-3.0-only

//! The scripts of SWD Probe: files that end in `.swd`, with a command in each line, and the same commands typed one by
//! one on a computer.
//!
//! A [`Script`] is a state like the others here. What it wants is an [`Ask`], and the app answers with a [`Reply`]. It
//! reads the file through the app, line by line, because a script may go round for as long as the person likes.
//!
//! A script that works in SWD Probe works here, and these are better:
//!
//! - What is missing in a line is said. There it was a 0, so `mem_write 0x20000000` wrote one.
//! - A chip that is busy is asked again, where the script ended.
//! - More than one space between two words is still one.
//! - The last line needs no end, a file may have more than 1000 lines, and a `goto` to nowhere is an error.
//! - A write is over when the chip took it, so one that nothing takes fails.
//! - A dump is as long as it was asked for, also when that is no multiple of the blocks, and goes over a border of 1 KB,
//!   where the address of most chips goes back to the beginning of it.
//! - Access ports get power before they are looked for.

mod command;
mod errand;
mod run;

pub use command::{Command, Mistake, Name, Tune};
pub use run::{Ask, DEEPEST, Reply, Said, Script, Status, Why};

/// Where SWD Probe looks for scripts.
pub const FOLDER: &str = "/ext/apps_data/swd";
/// The one there that runs by itself when the app opens.
pub const STARTUP: &str = "/ext/apps_data/swd/startup.swd";
pub const ENDING: &str = ".swd";
