// SPDX-License-Identifier: GPL-3.0-only

//! Our protocols against Momentum's own code, on inputs that nobody chose.
//!
//! A protocol crate plugs itself in with a file `tests/oracle.rs`, and these lines in its `Cargo.toml`:
//!
//! ```toml
//! # Only `cargo oracle` runs it, because it needs Momentum's code. As a bench, clippy still reads it.
//! [[test]]
//! name = "oracle"
//! harness = false
//! test = false
//! bench = true
//! ```
//!
//! That file has a [`Subject`] for each thing to compare, and a `main` that calls [`run`]. `cargo oracle` then makes
//! inputs, asks both, and prints each difference with an input that is as short as it can make it. A difference that we
//! want is in [`Subject::ON_PURPOSE`] with its reason.

#![forbid(unsafe_code)]

mod compare;
mod nfc;
mod oracle;
mod typed;

pub use compare::{Difference, Run, Subject, run, without_a_piece};
pub use nfc::{Answer, Heard, answer_reader};
pub use oracle::{Oracle, Trouble};
pub use typed::typed;
