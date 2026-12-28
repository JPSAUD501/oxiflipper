// SPDX-License-Identifier: GPL-3.0-only

//! Where the lines for a probe go in a firmware that nobody made for one: nowhere. The linker then leaves out what would
//! have written them, and the memory where they wait. `--features probe` makes one that a probe can listen to. What a
//! person can ask for is in `log.rs` and `crash.rs`, in both.

#[defmt::global_logger]
struct Nobody;

// SAFETY: there is no state, so nothing here can be broken by who else writes, and nothing waits.
unsafe impl defmt::Logger for Nobody {
    fn acquire() {}
    unsafe fn flush() {}
    unsafe fn release() {}
    unsafe fn write(_: &[u8]) {}
}
