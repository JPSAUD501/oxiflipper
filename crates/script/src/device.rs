// SPDX-License-Identifier: GPL-3.0-only

//! What the engine wants from the device by itself, and not because a script called a module.

/// Code for the chip that is a file of its own, because most scripts do without it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Code {
    /// [`EXPRESSIONS`](crate::EXPRESSIONS), for `RegExp`.
    Expressions,
}

impl Code {
    /// The name of its module.
    pub fn module(self) -> &'static str {
        match self {
            Self::Expressions => "script_regexp",
        }
    }
}
