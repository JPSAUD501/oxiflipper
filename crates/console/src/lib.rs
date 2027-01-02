// SPDX-License-Identifier: GPL-3.0-only

//! The command line on the cable.
//!
//! [`Shell`] is all of it: bytes and time go in, bytes come out, and it knows no hardware. A person types in a terminal,
//! and programs such as qFlipper and Momentum's own scripts read what it prints, so the prompt, the echo and the line
//! ends are a protocol.
//!
//! ```text
//! shell.feed(bytes)  ->  shell.work(runner, now)  ->  shell.take(..)
//! ```
//!
//! Nothing in the [`Shell`] waits. What has to be done, and may be, is an [`Act`] of the [`Runner`], which has the commands.
//!
//! An area brings its commands from its own crate, with [`Commands`], and several of them join as a pair: `(A, (B, C))`.
//! [`Running`] is the [`Runner`] of such commands.
//! A command reads its [`Arguments`] once, into a type of its own. Then it is asked for the next piece of its answer
//! until there is none, so an answer can have any length, and Ctrl+C stops it between two pieces. Back does not have to wait
//! for the end of a piece: [`Shell::work`] can be dropped where it waits, and the command is stopped after that. What stops
//! which command is in [`Ends`].
//!
//! ```
//! use oxiflipper_console::{Arguments, Around, Command, Commands, Effect, List, Next, Row, Wrong, commands};
//!
//! struct Counting;
//!
//! struct Count {
//!     next: u32,
//!     last: u32,
//! }
//!
//! impl Commands for Counting {
//!     type Run = Count;
//!     const LIST: &'static List = &commands![Row::new("count", "<last>", "Counts")];
//!
//!     async fn start(&mut self, _: Command, arguments: &mut Arguments<'_>) -> Result<Count, Wrong> {
//!         let last = arguments.number().ok_or(Wrong::Argument("count", "<last>"))?;
//!         Ok(Count { next: 1, last })
//!     }
//!
//!     fn effect(_: &Count) -> Effect {
//!         Effect::Open
//!     }
//!
//!     async fn next(&mut self, run: &mut Count, around: Around<'_, '_>) -> Next {
//!         around.page.number(run.next.into()).text("\r\n");
//!         run.next += 1;
//!         if run.next > run.last { Next::Done } else { Next::At(around.now + 1_000) }
//!     }
//! }
//! ```
//!
//! Whoever is at the other end of the cable can be anyone, so a command says what it does to the world, and the person
//! is asked once before it does more than say what the device is. This is as in `oxiflipper-link`, which decides the
//! same for the messages.

#![no_std]
#![forbid(unsafe_code)]

#[cfg(test)]
extern crate std;

mod console;
mod heard;
mod history;
mod page;
mod pairs;
mod runner;
mod shell;
mod table;

pub use console::LONGEST_LINE;
pub use heard::Heard;
pub use oxiflipper_protocol::oxi::{Effect, Operation};
pub use oxiflipper_terminal::Arguments;
pub use page::Page;
pub use runner::{Act, Called, Runner, Running};
pub use shell::{Greeting, Shell, Trust, Work};
#[doc(hidden)]
pub use table::written;
pub use table::{Around, Command, Commands, Either, Ends, Hears, List, Next, Row, Wrong};
