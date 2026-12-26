// SPDX-License-Identifier: GPL-3.0-only

//! The scripts that make a Flipper type on a computer, in Momentum's dialect of DuckyScript, and the `.kl` files that
//! say which keys make which letters. [`BuiltIn`] has those that need no card, and [`Settings`] is the file with what
//! the person chose.
//!
//! [`Check`] reads a script whole before it runs, and says what is wrong and where. [`Run`] carries it out. Both take
//! the file in pieces, so it can have any length, and so can a line of text. [`Run`] is a state machine: the time, the
//! pieces of the file and what the person and the computer do come in, and [`Step`] says what to do next. Whatever ends
//! it, the last reports let go of all keys.
//!
//! A `.kl` file does not say which keys are dead. On such a layout the computer waits for the next letter after `~`,
//! `^` or a grave accent and joins the two, with Momentum as with us.

#![no_std]
#![forbid(unsafe_code)]

mod check;
mod command;
mod hands;
mod layout;
mod layouts;
mod names;
mod reader;
mod run;
mod settings;

pub use check::{Check, Length, Summary};
pub use command::{Doubt, Fault, Identity};
pub use layout::{Layout, TooShort};
pub use layouts::BuiltIn;
pub use names::{key, media, modifier};
pub use reader::Place;
pub use run::{Doing, End, Run, Status, Step};
pub use settings::{Settings, SettingsReading};

/// Something in a script that a person should know.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Problem {
    pub place: Place,
    pub what: Trouble,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Trouble {
    /// The script stops here.
    Fault(Fault),
    /// The script goes on, and does something else than what is written.
    Doubt(Doubt),
}
