// SPDX-License-Identifier: GPL-3.0-only

//! Memory for the waits that have a driver in them, for ports whose user is code from the SD card. They are made here, and
//! that code only gets one that has begun.

use core::{alloc::Layout, future::Future};

use oxiflipper_firmware_modules::Begun;

use crate::arena::{Arena, Block};

/// Where a wait of at most `SIZE` bytes goes on. There is one at a time, because each has the driver.
pub struct Place<'b, const SIZE: usize>(Block<'b>);

/// Of each place. No driver asks for more.
const ALIGN: usize = 8;

impl<'b, const SIZE: usize> Place<'b, SIZE> {
    /// None when there is no memory for it, so that nobody finds that out in the middle of something.
    pub fn new(arena: &'b Arena) -> Option<Self> {
        Some(Self(arena.block_beside(Layout::from_size_align(SIZE, ALIGN).ok()?)?))
    }

    /// It is inline so that the wait is made where it stays, and not on the stack.
    #[inline(always)]
    pub fn begin<'t, F: Future + 't>(&'t mut self, make: impl FnOnce() -> F) -> Begun<'t, F::Output> {
        const { assert!(size_of::<F>() <= SIZE && align_of::<F>() <= ALIGN, "it has no room") };
        let wait = self.0.start().cast::<F>();
        // SAFETY: the place is wide enough, and is borrowed for as long as what this gives, so nobody else has it. Whoever
        // gets that waits for it in a future of its own, which is pinned, so it is dropped before what it borrows.
        unsafe {
            wait.write(make());
            Begun::new(wait)
        }
    }
}

/// How many bytes the wait of a function takes. Nobody can write down the type of a future, but the compiler can find it
/// out.
pub const fn size_of_wait<D, W, F: Future>(_: fn(D, W) -> F) -> usize {
    size_of::<F>()
}

pub const fn largest(sizes: &[usize]) -> usize {
    let (mut most, mut at) = (0, 0);
    while at < sizes.len() {
        if sizes[at] > most {
            most = sizes[at];
        }
        at += 1;
    }
    most
}
