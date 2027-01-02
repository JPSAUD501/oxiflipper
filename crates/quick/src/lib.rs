// SPDX-License-Identifier: GPL-3.0-only

//! The innermost loops of a picture: how far a text goes on a line, and how the dots of a letter get to the bytes of the
//! display. A picture has thousands of letters to measure and hundreds to draw, so nearly all of its time is here.
//!
//! All else in the firmware is made small, and this is made quick: see `profile.release` in the `Cargo.toml` of the
//! workspace. So nothing here is generic, because that would be made where it is called, and what is long and seldom
//! stays in `oxiflipper-design`. For an app and for the updater, which have less room than time, this is small too.

#![no_std]
#![forbid(unsafe_code)]

mod dots;
mod sheet;
mod text;

pub use dots::{Along, Ink, Strips, Strokes, fill, stroke};
pub use text::{
    Break, Cut, Drawn, EVEN, Exact, Hand, JOINED, PART, Sums, at_least_one, boxes_and_digits, code, column_after,
    cut_even, cut_exactly, cut_words, digest, digit, draw, end_within, first_behind, goes_on, is_break, is_space,
    joins, kind, line_end, look, part, past_spaces, run, splits, start_within, sums, wide, width,
};
