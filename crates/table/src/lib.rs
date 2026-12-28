// SPDX-License-Identifier: GPL-3.0-only

//! What our games of dice and chance have alike: a die, which they draw, the words of a pause and of an end, and how a
//! game goes on the next time.

#![no_std]
#![forbid(unsafe_code)]

mod die;
mod keeper;
mod words;

pub use die::draw_die;
pub use keeper::{Keeper, Kept};
pub use words::{GAME, Game};
