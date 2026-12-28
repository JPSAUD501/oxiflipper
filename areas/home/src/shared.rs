// SPDX-License-Identifier: GPL-3.0-only

//! The memory that the screens have together. Each of them has the whole of it while it is on, and reads its own again when
//! it is back.

use oxiflipper_animations::Picture;
use oxiflipper_ui::Stays;

use crate::{fresh::Read, record::Record, rows::Window};

/// It becomes the one that a work needs when that work begins. Then no other work is on that would still put something in.
#[derive(Stays)]
#[allow(clippy::large_enum_variant, reason = "it is the one place for all of them, and there is no heap")]
pub enum Shared {
    /// Those of a tab, or of the menu.
    Rows(Window),
    /// The next one of the animation, while the dolphin moves.
    Next(Picture),
    /// What was read of it so far.
    Record(Record),
    /// What is new since an update.
    Fresh(Read),
}

impl Default for Shared {
    fn default() -> Self {
        Self::Rows(Window::new())
    }
}

impl Shared {
    pub const fn rows(&self) -> Option<&Window> {
        match self {
            Self::Rows(rows) => Some(rows),
            _ => None,
        }
    }

    pub const fn rows_mut(&mut self) -> Option<&mut Window> {
        match self {
            Self::Rows(rows) => Some(rows),
            _ => None,
        }
    }

    /// An animation that plays goes on with its next picture.
    pub fn forget_rows(&mut self) {
        if let Self::Rows(rows) = self {
            rows.clear();
        }
    }

    pub const fn record(&self) -> Option<&Record> {
        match self {
            Self::Record(record) => Some(record),
            _ => None,
        }
    }

    pub const fn fresh(&self) -> Option<&Read> {
        match self {
            Self::Fresh(read) => Some(read),
            _ => None,
        }
    }
}
