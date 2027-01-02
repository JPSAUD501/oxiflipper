// SPDX-License-Identifier: GPL-3.0-only

//! What the second core leaves free of its memory, for what is always there. That is in two places: `beside`, after the
//! messages of both cores, and `beyond`, in the second half. It leaves that with the radio stack that comes on the Flipper.
//! With another one, the same things live in the arena, and a part from the card can take that much less.

use core::{alloc::Layout, mem::MaybeUninit, ptr::NonNull};

use crate::{arena::Arena, second_core};

/// The place of something that is there until the end, as [`crate::arena::place`].
#[allow(unused_macros, reason = "a trial can have nothing there")]
macro_rules! beside {
    ($what:ty, $arena:expr) => {
        $crate::beside::or_in($crate::arena::place!(in ".beside", $what), $arena)
    };
}
#[allow(unused_imports, reason = "a trial can have nothing there")]
pub(crate) use beside;

/// As [`beside`], in the second half, which has room for less.
#[allow(unused_macros, reason = "a trial can have nothing there")]
macro_rules! beyond {
    ($what:ty, $arena:expr) => {
        $crate::beside::or_in($crate::arena::place!(in ".beyond", $what), $arena)
    };
}
#[allow(unused_imports, reason = "a trial can have nothing there")]
pub(crate) use beyond;

pub fn or_in<T>(place: &'static mut MaybeUninit<T>, arena: &'static Arena) -> &'static mut MaybeUninit<T> {
    let place = or_block_in(NonNull::from(place).cast(), Layout::new::<T>(), arena);
    // SAFETY: it is this place or a block for one like it, and nobody else has either.
    unsafe { place.cast().as_mut() }
}

/// The same for everything, so the flash has it once.
fn or_block_in(place: NonNull<u8>, layout: Layout, arena: &'static Arena) -> NonNull<u8> {
    let end = place.addr().get() + layout.size();
    if second_core::leaves(end as u32) {
        return place;
    }
    defmt::unwrap!(arena.block_beside(layout)).keep()
}
