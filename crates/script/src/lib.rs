// SPDX-License-Identifier: GPL-3.0-only

//! Runs the scripts of the Flipper: small programs in JavaScript, or in TypeScript when the name ends with `.ts`.
//!
//! The reader takes the whole grammar of both, and goes over types. What the machine cannot run yet ends with an error.
//!
//! ```text
//! file --> Reader: lexer --> parser --> code --> machine <--> memory
//!                              |                    |
//!                            names         Script <-+-> Host
//! ```
//!
//! A file is read twice. The first time says which names there are, and the second time writes the code, in which each of
//! them is a place. What that takes is in a block of its own, which is free again when the file starts.
//!
//! - **It takes no more than it is given.** A script and all that it makes live in one block of bytes. When that is full of
//!   what the script still uses, the script ends with an error, and nothing else notices.
//! - **It never keeps the device waiting.** [`Script::run`] takes a number of steps and comes back, also from a loop that
//!   never ends, and [`Script::read`] does the same with a file. Stopping a script is not running it any more.
//! - **It does nothing by itself.** A script reaches the device only through the functions of its [`Host`]. A call is an
//!   [`Event`], and the host answers it when it is ready: after a delay, a dialog or an answer by radio.
//!
//! # What it promises
//!
//! A script that runs to its end on Momentum does the same here, but for what is in `tests/scripts/differences.js`. What
//! stops there with an error may work here, so a script that was written here is not sure to run there.
//!
//! The behavior comes from watching what scripts do on mJS, the engine of Momentum, and from the descriptions for people
//! who write scripts. Nobody who wrote this read the source of mJS, whose license does not fit ours. `tools/mjs` runs the
//! same script on both.

#![no_std]
#![forbid(unsafe_code)]

#[cfg(test)]
extern crate std;

mod builtin;
#[cfg(test)]
mod check;
mod code;
mod fault;
mod host;
mod lexer;
mod machine;
mod memory;
mod names;
mod number;
mod object;
mod parser;
mod reader;
mod script;
mod value;
mod word;

pub use fault::{Failure, Fault, Missing};
pub use host::{Argument, Bytes, Choice, Class, Function, Host, List, Member, Object, OneOf, Text};
pub use reader::{PAGE, Reader, Reading};
pub use script::{Event, Fields, Kept, Place, Script};
pub use value::{Kind, Value};
