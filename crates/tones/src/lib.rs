// SPDX-License-Identifier: GPL-3.0-only

//! What our small apps of sound share: a pure tone, made sample by sample, the names of notes, and the marks that say
//! what the keys do on a picture of their own, where the design system draws none.

#![no_std]
#![forbid(unsafe_code)]

mod marks;
mod name;
mod sine;

pub use marks::{DOWN, Foot, LEFT, RIGHT, UP, beside};
pub use name::{key_named, name_of_key};
pub use sine::{RATE, Sine, loudness, sine};
