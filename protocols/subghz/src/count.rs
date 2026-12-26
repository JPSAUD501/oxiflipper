// SPDX-License-Identifier: GPL-3.0-only

//! How a counter moves from one press to the next.

use crate::Step;

/// The next number of a counter of 16 bits.
pub(crate) fn next(counter: u32, step: Step) -> u32 {
    next_up_to(0xFFFF, counter, step)
}

/// The next number of a counter that ends with this one. Past either end it starts again at zero, as upstream has it.
pub(crate) fn next_up_to(last: u32, counter: u32, step: Step) -> u32 {
    let next = match step {
        Step::By(step) => counter.wrapping_add_signed(step),
        Step::AroundZero if (1..last - 1).contains(&counter) => last - 1,
        Step::AroundZero => counter + 1,
    };
    if next > last { 0 } else { next }
}

/// From one of these numbers to the next, and from any other to the first.
pub(crate) fn around<const COUNT: usize>(counter: u32, numbers: [u32; COUNT]) -> u32 {
    let after = numbers.iter().skip_while(|number| **number != counter).nth(1);
    *after.unwrap_or(&numbers[0])
}
