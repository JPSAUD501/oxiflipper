// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::Line;

use crate::Change;

/// What the firmware opens once the app has closed: a file, with whatever opens it when the person chooses it in Files. A
/// `.sub` opens in Sub-GHz, a `.js` runs, and an `.oxi` is another app.
///
/// To open a file sends nothing. Whatever opens it asks for a key as ever.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Next {
    /// As [`Files`](crate::Files) takes it, and one that the app may read. Otherwise any app could let another one have
    /// what the person never showed to either.
    pub file: Line,
    /// Whether the app opens again when the person comes back from there, or when the file does not open. It begins as from
    /// the list of apps, so what it wants to know then it has saved.
    pub comes_back: bool,
}

impl Next {
    pub const fn new(file: Line) -> Self {
        Self { file, comes_back: false }
    }

    #[must_use]
    pub fn and_back(self) -> Self {
        Self { comes_back: true, ..self }
    }
}

impl Change {
    /// What is left of it when it does not come from what the person did: nothing opens by itself.
    #[must_use]
    pub fn by_itself(self) -> Self {
        match self {
            Self::Open(_) => Self::Moved,
            change => change,
        }
    }
}
