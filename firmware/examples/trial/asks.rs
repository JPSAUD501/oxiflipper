// SPDX-License-Identifier: GPL-3.0-only

//! What the piece of a trial does. It is in a file of its own because the piece owns that.

/// Only the code on the card knows the answer.
#[inline(never)]
pub fn answer(asked: u32) -> u32 {
    asked + 1
}
