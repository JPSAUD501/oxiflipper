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
//! What goes on beside the front, such as a GPS while a radio listens, has a runner of its own in [`Runners`].
//!
//! However a job ends, also when its task drops it halfway, everything it had was given back before anybody hears that it
//! is over. That needs no care from who writes a job, because each port rests when it is dropped.

#![no_std]
#![forbid(unsafe_code)]

mod needs;
mod news;
mod runner;
mod runners;

pub use needs::Needs;
pub use news::{End, Hears, News, Outbox, Progress, Tell};
pub use runner::{Changes, InUse, Job, Loan, Runner, Running, Why};
pub use runners::Runners;

impl oxiflipper_stays::Stays for Needs {}
