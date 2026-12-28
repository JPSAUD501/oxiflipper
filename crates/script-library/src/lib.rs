// SPDX-License-Identifier: GPL-3.0-only

//! The files of `crates/script/library` as code for the script engine, by their names. Whoever hosts scripts puts one into
//! a script that needs it, and no reader has to come for that. They are compiled when this is built, by the engine that is
//! beside it, so they always fit it. It is for `cargo modules`, which makes the files for the card, and for tests.

#![no_std]
#![forbid(unsafe_code)]

pub static PARTS: &[(&str, &[u8])] = include!(concat!(env!("OUT_DIR"), "/parts.rs"));

/// The code of a part, which is nothing if there is none of that name.
pub fn code(name: &str) -> &'static [u8] {
    PARTS.iter().find(|(other, _)| *other == name).map_or(&[], |(_, code)| code)
}
