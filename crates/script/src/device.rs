// SPDX-License-Identifier: GPL-3.0-only

//! What the engine wants from the device by itself, and not because a script called a module.

use crate::builtin::Call;
use crate::curves::curve;
use crate::fault::Raised;
use crate::machine::Machine;
use crate::value::Value;
use crate::word::Word;

/// Chance and time. Each of these answers at once, in the middle of a step.
pub struct Device {
    /// 32 bits that nobody can know before.
    pub random: fn() -> u32,
    /// The milliseconds since the start of 1970 in UTC, or nothing if the device does not know what time it is.
    pub now: fn() -> Option<i64>,
    /// How many minutes the time of the place is ahead of UTC at a moment, which is given as in `now`. It is less than a
    /// day, and 0 for a device that knows no other time than its own.
    pub ahead: fn(moment: i64) -> i32,
}

/// Code for the chip that is a file of its own, because most scripts do without it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Code {
    /// [`EXPRESSIONS`], for `RegExp`.
    Expressions,
    /// [`curve`](crate::curve), for `Math` and for `**`.
    Curves,
    /// [`TABLES`], for `Map` and `Set`.
    Tables,
    /// [`SELDOM`], for `JSON`, texts of bytes, `DataView` and more.
    Seldom,
}

impl Code {
    pub const COUNT: usize = 4;

    /// The name of its module.
    pub fn module(self) -> &'static str {
        match self {
            Self::Expressions => "script_regexp",
            Self::Curves => "script_curves",
            Self::Tables => "script_tables",
            Self::Seldom => "script_seldom",
        }
    }
}

/// See [`curve`](crate::curve).
pub type Curves = fn(which: u8, x: f64, y: f64) -> f64;

/// Functions of the engine that work on the script itself. They only fit an engine that was built together with them.
#[derive(Clone, Copy)]
pub struct Natives(pub(crate) fn(&mut Machine<'_>, Word, Call) -> Result<Value, Raised>);

pub const EXPRESSIONS: Natives = Natives(|machine, word, call| machine.call_expressions(word, call));
pub const TABLES: Natives = Natives(|machine, word, call| machine.call_tables(word, call));
pub const SELDOM: Natives = Natives(|machine, word, call| machine.call_seldom(word, call));

/// Which of that code is there.
#[derive(Clone, Copy)]
pub struct Loaded {
    pub expressions: Option<Natives>,
    pub curves: Option<Curves>,
    pub tables: Option<Natives>,
    pub seldom: Option<Natives>,
}

impl Loaded {
    pub const NONE: Self = Self { expressions: None, curves: None, tables: None, seldom: None };
    /// For a program that has all of it in itself.
    pub const ALL: Self =
        Self { expressions: Some(EXPRESSIONS), curves: Some(curve), tables: Some(TABLES), seldom: Some(SELDOM) };
}
