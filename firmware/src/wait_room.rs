// SPDX-License-Identifier: GPL-3.0-only

use core::alloc::Layout;

use oxiflipper_firmware_modules::Begun;

use crate::arena::{Arena, Block};

/// Memory for one wait at a time, of up to this many bytes. A part whose code comes from the SD card has no driver in it, so
/// the waits with a driver or with code of the flash in them are made here, and a part only gets one that has begun.
pub struct WaitRoom<'b, const SIZE: usize>(Block<'b>);

/// How a wait may lie in memory at most.
const ALIGN: usize = 8;

/// What this makes takes, in bytes. Nobody can write down the type of a future, but the compiler can find it out.
pub const fn size<N, W, F: Future>(_: fn(N, W) -> F) -> usize {
    size_of::<F>()
}

pub const fn larger(one: usize, other: usize) -> usize {
    if one > other { one } else { other }
}

impl<'b, const SIZE: usize> WaitRoom<'b, SIZE> {
    const LAYOUT: Layout = match Layout::from_size_align(SIZE, ALIGN) {
        Ok(layout) => layout,
        Err(_) => panic!("no memory is as large"),
    };

    /// None when there is no memory for it. It is taken before the first wait, so that nobody finds that out in the middle.
    pub fn new(arena: &'b Arena) -> Option<Self> {
        Some(Self(arena.block_beside(Self::LAYOUT)?))
    }

    /// It is inline so that the wait is made where it stays, and not on the stack.
    #[inline(always)]
    pub fn begin<'t, F: Future + 't>(&'t mut self, make: impl FnOnce() -> F) -> Begun<'t, F::Output> {
        const { assert!(size_of::<F>() <= SIZE && align_of::<F>() <= ALIGN, "it has no room") };
        let wait = self.0.start().cast::<F>();
        // SAFETY: the block is wide enough, and is borrowed for as long as what this gives, so nobody else has it. Whoever
        // gets that waits for it in a future of its own, which is pinned, so it is dropped before what it borrows.
        unsafe {
            wait.write(make());
            Begun::new(wait)
        }
    }
}
