// SPDX-License-Identifier: GPL-3.0-only

//! Runs the scripts of the Flipper: small programs in JavaScript, or in TypeScript when the name ends with `.ts`.
//!
//! The reader takes the whole grammar of both, and goes over types. What the machine cannot run yet ends with an error.
//!
//! ```text
//! file --> File: lexer --> parser --> code --> Script: machine <--> values --> host and its modules
//!                            |          |                 |
//!                          names        +---- the block --+
//! ```
//!
//! A file is read twice. The first time says which names there are, and the second time writes the code, in which each of
//! them is a place. What that takes is in a block of its own, which is free again when the file starts.
//!
//! - **It takes no more than it is given.** A script and all that it makes live in one block of bytes. When that is full of
//!   what the script still uses, the script ends with an error, and nothing else notices.
//! - **It never keeps the device waiting.** [`Script::run`] takes a number of steps and comes back, also from a loop that
//!   never ends, and [`File::read`] does the same with a file. What takes long is cut in parts, whatever the script is and
//!   however much memory it has. Stopping a script is not running it any more.
//! - **It is its block.** Between any two runs a script can be [put down](Script::pause). Then the block can move, and the
//!   place of the machine can be lent to something else.
//! - **It does nothing by itself.** A script reaches the device only through the [classes](Classes) that it is given. A
//!   call is an [`Event`], and the host answers it when it is ready: after a delay, a dialog or an answer by radio. What the
//!   engine reads by itself are the time and chance, from a [`Device`].
//!
//! # What it promises
//!
//! A script that runs to its end on Momentum does the same here, but for two lists: what the standard says otherwise, which
//! is in `tests/modern/noticed.js`, and the rest in `tests/scripts/differences.js`. What stops there with an error may work
//! here, so a script that was written here is not sure to run there.
//!
//! The behavior comes from watching what scripts do on mJS, the engine of Momentum, and from the descriptions for people
//! who write scripts. Nobody who wrote this read the source of mJS, whose license does not fit ours. `tools/mjs` runs the
//! same script on both.

#![no_std]
#![forbid(unsafe_code)]

#[cfg(test)]
extern crate std;

mod bodies;
mod builtin;
mod change;
#[cfg(test)]
mod check;
mod circle;
mod code;
mod collector;
mod curves;
mod device;
mod door;
mod doors;
mod errors;
mod fault;
mod iteration;
mod json;
mod keyed;
mod language;
mod lexer;
mod library;
mod machine;
mod math;
mod memory;
mod names;
mod number;
mod object;
mod parser;
mod reader;
mod regexp;
mod script;
mod seldom;
mod state;
mod table;
mod task;
mod text;
mod value;
mod view;
mod word;

pub use curves::curve;
pub use device::{Code, Curves, Device, EXPRESSIONS, Loaded, Natives, SELDOM, TABLES};
pub use door::{
    Argument, Bytes, Choice, Class, ClassId, Classes, Fields, Function, Kept, List, Member, Object, OneOf, Text, Values,
};
pub use doors::{FileDoor, ScriptDoor};
pub use fault::{Fault, Missing};
pub use language::{Grammar, JavaScript, LEAST_SCRATCH, Language, SCRATCH, TypeScript};
pub use library::{Part, compile};
pub use memory::{held, resize};
pub use reader::{File, PAGE, Reading};
pub use script::{CallId, Event, Place, Script, prepare};
pub use value::{Kind, Value};
