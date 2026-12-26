// SPDX-License-Identifier: GPL-3.0-only

//! What the players of sound and of video share: a file that is read a part at a time and ahead of what is heard, what
//! the person hears right now, and the pieces of the screen that say where it is and how loud.

#![no_std]
#![forbid(unsafe_code)]

mod ahead;
mod draw;
mod heard;
mod settings;

pub use ahead::Ahead;
pub use draw::{Mark, bar, level, mark, time};
pub use heard::Heard;
pub use settings::Kept;
