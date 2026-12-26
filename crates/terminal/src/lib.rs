// SPDX-License-Identifier: GPL-3.0-only

//! What a terminal and a program say to each other beside the letters.
//!
//! [`Keys`] turns the bytes that come into the keys that a person pressed. [`Code`] is what goes the other way: colors, the
//! cursor, and what is erased. It is written like any text.
//!
//! ```
//! use oxiflipper_terminal::{Code, Color};
//!
//! assert_eq!(format!("{}open{}", Code::Text(Color::Green), Code::Plain), "\x1b[32mopen\x1b[0m");
//! ```
//!
//! [`Arguments`] reads what was typed after the name of a command.
//!
//! It knows no wires and no clock: bytes and time come in as values. The sequences are those of
//! [xterm](https://invisible-island.net/xterm/ctlseqs/ctlseqs.html), which the other terminals follow.

#![no_std]
#![forbid(unsafe_code)]

#[cfg(test)]
extern crate std;

mod arguments;
mod codes;
mod keys;

pub use arguments::{Arguments, trim};
pub use codes::{Code, Color, Part};
pub use keys::{Held, Key, Keys, Pressed};
