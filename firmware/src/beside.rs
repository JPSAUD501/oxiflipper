// SPDX-License-Identifier: GPL-3.0-only

//! What the second core leaves free of its memory, for what is always there. That is in two places: `beside`, after the
//! messages of both cores, and `beyond`, in the second half. It leaves that with the radio stack that comes on the Flipper.
//! With another one, the same things live in the arena, and a part from the card can take that much less.

use core::{alloc::Layout, mem::MaybeUninit};

use crate::{arena::Arena, second_core};

/// The place for something that stays until the end, once. None when somebody has it already.
#[allow(unused_macros, reason = "a trial can have nothing there")]
macro_rules! beside {
    ($what:ty, $arena:expr) => {
        $crate::beside::place!(".beside", $what, $arena)
    };
}
#[allow(unused_imports, reason = "a trial can have nothing there")]
pub(crate) use beside;

/// As [`beside`], in the second half, which has room for less.
#[allow(unused_macros, reason = "a trial can have nothing there")]
macro_rules! beyond {
    ($what:ty, $arena:expr) => {
        $crate::beside::place!(".beyond", $what, $arena)
    };
}
#[allow(unused_imports, reason = "a trial can have nothing there")]
pub(crate) use beyond;

macro_rules! place {
    ($section:literal, $what:ty, $arena:expr) => {{
        #[unsafe(link_section = $section)]
        static mut PLACE: ::core::mem::MaybeUninit<$what> = ::core::mem::MaybeUninit::uninit();
        static IS_TAKEN: ::core::sync::atomic::AtomicBool = ::core::sync::atomic::AtomicBool::new(false);
        let is_first = !IS_TAKEN.swap(true, ::core::sync::atomic::Ordering::Relaxed);
        // SAFETY: only the first who comes here gets this far, so there is one reference to it.
        is_first.then(|| unsafe { &mut *&raw mut PLACE }).and_then(|place| $crate::beside::or_in(place, $arena))
    }};
}
pub(crate) use place;

pub fn or_in<T>(place: &'static mut MaybeUninit<T>, arena: &'static Arena) -> Option<&'static mut MaybeUninit<T>> {
    let end = (&raw const *place).addr() + size_of::<T>();
    if second_core::leaves(end as u32) {
        return Some(place);
    }
    let start = arena.block_beside(Layout::new::<T>())?.keep().cast();
    // SAFETY: the block is as large as this and lies as it has to, and nobody else gets it any more.
    Some(unsafe { &mut *start.as_ptr() })
}
