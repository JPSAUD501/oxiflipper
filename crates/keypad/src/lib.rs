// SPDX-License-Identifier: GPL-3.0-only

//! What our calculators share: a [`Keypad`] as a drawing, signs that the letters of the design system do not have, and
//! numbers as a person reads them.
//!
//! A number is never cut in silence. What has more digits than there is room for ends with "…", so nobody takes a third
//! for 0.33.

#![no_std]
#![forbid(unsafe_code)]

mod base;
mod digits;
mod kept;
mod number;
mod pad;
mod signs;

pub use base::Base;
pub use digits::{exact_text, read_number};
pub use kept::{keep, kept};
pub use number::{Number, are_whole, halves, sum, tidy};
#[doc(hidden)]
pub use oxiflipper_kit::Card;
pub use pad::{Cap, Keypad, Layout, Look, Pad, Pressed};
pub use signs::{CLEAR, DONE, ERASE, SWAP, shows, width, write};
