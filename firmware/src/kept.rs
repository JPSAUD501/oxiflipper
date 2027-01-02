// SPDX-License-Identifier: GPL-3.0-only

use core::{
    alloc::Layout,
    mem::MaybeUninit,
    ops::{Deref, DerefMut},
    pin::Pin,
    ptr::NonNull,
};

use crate::arena::{Arena, Block};

/// Something in a block of the arena. It is made there, because the stack has no room for it, and never moves.
pub struct Kept<T> {
    place: NonNull<T>,
    _block: Block<'static>,
}

impl<T> Kept<T> {
    /// Where it is, for as long as this lives.
    #[allow(dead_code, reason = "only the apps are seen from elsewhere")]
    pub const fn place(&self) -> NonNull<T> {
        self.place
    }

    pub fn new(arena: &'static Arena, make: impl FnOnce() -> T) -> Option<Self> {
        let block = arena.block(Layout::new::<T>())?;
        // SAFETY: the arena made it for one.
        Some(unsafe { Self::made_in(block, make) })
    }

    /// As [`new`](Self::new), for what is there while something else may need the widest gap. It is at the far end, where it
    /// leaves that gap in one piece.
    #[allow(dead_code, reason = "only the apps leave room for something else")]
    pub fn beside(arena: &'static Arena, make: impl FnOnce() -> T) -> Option<Self> {
        Self::inside(arena.block_beside(Layout::new::<T>())?, make)
    }

    /// None when the block is not made for one.
    pub fn inside(block: Block<'static>, make: impl FnOnce() -> T) -> Option<Self> {
        // SAFETY: it has the size of one, and begins where one can.
        block.fits(Layout::new::<T>()).then(|| unsafe { Self::made_in(block, make) })
    }

    /// # Safety
    /// The block [fits](Block::fits) one.
    unsafe fn made_in(block: Block<'static>, make: impl FnOnce() -> T) -> Self {
        let mut place = block.start().cast::<MaybeUninit<T>>();
        // SAFETY: there is room for one, as whoever called says, and the block is only ours.
        fill(unsafe { place.as_mut() }, make);
        Self { place: place.cast(), _block: block }
    }

    #[allow(dead_code, reason = "only the apps are futures")]
    pub fn pinned(&mut self) -> Pin<&mut T> {
        // SAFETY: it stays where it is until the drop, and nobody else gets it: `DerefMut` is for what may be moved.
        unsafe { Pin::new_unchecked(self.place.as_mut()) }
    }
}

/// It is a call of its own, so what it takes of the stack meanwhile is free again after it.
#[inline(never)]
fn fill<T>(place: &mut MaybeUninit<T>, make: impl FnOnce() -> T) {
    place.write(make());
}

impl<T> Deref for Kept<T> {
    type Target = T;

    fn deref(&self) -> &T {
        // SAFETY: `new` made it there, and it stays until the drop.
        unsafe { self.place.as_ref() }
    }
}

impl<T: Unpin> DerefMut for Kept<T> {
    fn deref_mut(&mut self) -> &mut T {
        // SAFETY: as above, and only this has it.
        unsafe { self.place.as_mut() }
    }
}

impl<T> Drop for Kept<T> {
    fn drop(&mut self) {
        // SAFETY: as above, and the block is only given back after this.
        unsafe { self.place.drop_in_place() };
    }
}
