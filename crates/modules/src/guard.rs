// SPDX-License-Identifier: GPL-3.0-only

use core::ops::Range;

/// How much lies between the stack and the rest of the memory, and may not be touched. A call that takes more than this at
/// once can still jump over it.
pub const GUARD: u32 = 1024;

/// Where that is, when the rest ends at this address. The memory protection wants a multiple of its size as its start.
pub const fn guard(end: u32) -> Range<u32> {
    let start = end.next_multiple_of(GUARD);
    start..start + GUARD
}
