// SPDX-License-Identifier: GPL-3.0-only

use core::{
    alloc::Layout,
    pin::Pin,
    ptr::NonNull,
    task::{Context, Poll},
};

use crate::arena::{Arena, Block};

/// Some work, whatever its size, with all that it keeps in the arena. Its memory is free again when this is dropped.
pub struct Placed<'a, T = ()> {
    work: NonNull<dyn Future<Output = T> + 'a>,
    /// Dropped after the work.
    _block: Block<'a>,
}

impl<'a, T> Placed<'a, T> {
    /// None when there is no room for it. It is inline so that the work is made where it stays, and not on the stack.
    #[inline(always)]
    pub fn new<F: Future<Output = T> + 'a>(arena: &'a Arena, make: impl FnOnce() -> F) -> Option<Self> {
        let block = arena.block_beside(Layout::new::<F>())?;
        let work = block.start().cast::<F>();
        // SAFETY: the block is as large as this and lies as it has to, and is nobody else's.
        unsafe { work.write(make()) };
        Some(Self { work, _block: block })
    }
}

impl<T> Future for Placed<'_, T> {
    type Output = T;

    fn poll(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<T> {
        // SAFETY: `new` wrote it there, only this has it, and it stays in its place until it is dropped.
        unsafe { Pin::new_unchecked(self.work.as_mut()) }.poll(context)
    }
}

impl<T> Drop for Placed<'_, T> {
    fn drop(&mut self) {
        // SAFETY: `new` wrote it there, and nobody uses it after this.
        unsafe { self.work.drop_in_place() };
    }
}
