// SPDX-License-Identifier: GPL-3.0-only

//! Runs the jobs: what the device does for a person or for a program, such as learning a signal or saving a file.
//!
//! A job is an `async` function that borrows what it needs, through `oxiflipper-ports`. One is in front at a time, and
//! the [`Runner`] sits between the two who meet there:
//!
//! - **Who decides** has the keys and the link. It [starts](Runner::start) and [stops](Runner::stop) jobs by their
//!   number, and takes the [`News`] that each one tells.
//! - **Who works** is one task that has the drivers. It takes the [next](Runner::next) job, lends it what it needs, and
//!   [runs](Running::run) it.
//!
//! However a job ends, also when its task drops it halfway, everything it had was given back before anybody hears that it
//! is over. That needs no care from who writes a job, because each port rests when it is dropped.

#![no_std]
#![forbid(unsafe_code)]

mod card;
mod needs;
mod news;
mod runner;

pub use card::problem;
pub use needs::Needs;
pub use news::{End, News, Progress, Tell};
pub use runner::{InUse, Job, Loan, Runner, Running, Why};
