// SPDX-License-Identifier: GPL-3.0-only

//! What our games of dice and chance have alike: what each key does and a die, which they draw, the words of a pause and
//! of an end, and how a game goes on the next time. A game draws all of its display, so the design system has no place
//! for the first two.

#![no_std]
#![forbid(unsafe_code)]

mod die;
mod foot;
mod keeper;
mod words;

pub use die::draw_die;
pub use foot::{Mark, draw_foot, draw_mark};
pub use keeper::{Keeper, Kept, NotSaved};
pub use words::{GAME, Game};
