// SPDX-License-Identifier: GPL-3.0-only

//! What our games of dice and chance draw and say alike: what each key does, a die, and the words of a pause and of an
//! end. A game draws all of its display, so the design system has no place for these.

#![no_std]
#![forbid(unsafe_code)]

mod die;
mod foot;
mod words;

pub use die::draw_die;
pub use foot::{Mark, draw_foot, draw_mark};
pub use words::{GAME, Game};
