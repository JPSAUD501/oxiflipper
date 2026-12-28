// SPDX-License-Identifier: GPL-3.0-only

//! `oxi`, the program for a computer: a command line for a person and a script, an MCP server for a model, and a
//! simulated device to try both without a Flipper.
//!
//! What it can do comes from the definitions in `crates/protocol/proto`, and how it talks to a device is in
//! `crates/client`. Here is only how each kind of user sees it.

#![forbid(unsafe_code)]

pub mod app;
mod ask;
pub mod cli;
mod console;
mod find;
mod log;
pub mod mcp;
pub mod picture;
mod script;
pub mod simulate;
mod text;
mod theme;
pub mod update;
