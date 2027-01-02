// SPDX-License-Identifier: GPL-3.0-only

use core::{
    alloc::Layout,
    ops::{Deref, DerefMut},
    pin::Pin,
    ptr::NonNull,
    task::{Context, Poll},
};

use embassy_time::Timer;

use crate::arena::{Arena, Block};

/// Some work, whatever its size, with all that it keeps in the arena. Its memory is free again when this is dropped.
pub struct Placed<'a, T = ()> {
    work: NonNull<dyn Future<Output = T> + 'a>,
    /// Dropped after the work.
    _block: Block<'a>,
}

impl<'a, T> Placed<'a, T> {
    /// None when there is no room for it. It is inline so that the work is made where it stays, and not on the stack.
    #[allow(dead_code, reason = "a trial can have no work there")]
    #[inline(always)]
    pub fn new<F: Future<Output = T> + 'a>(arena: &'a Arena, make: impl FnOnce() -> F) -> Option<Self> {
        Some(Self::inside(arena.block_beside(Layout::new::<F>())?, make))
    }

    /// The block is one for `F`.
    #[inline(always)]
    fn inside<F: Future<Output = T> + 'a>(block: Block<'a>, make: impl FnOnce() -> F) -> Self {
        let work = block.start().cast::<F>();
        // SAFETY: the block is as large as this and lies as it has to, and is nobody else's.
        unsafe { work.write(make()) };
        Self { work, _block: block }
    }
}

/// Does this in the arena, as soon as there is room for it. It is for what the device does by itself, which nobody waits for
/// and which is large while it goes on: a task would keep the memory for it for as long as the device is on.
#[allow(dead_code, reason = "a trial can have nothing that the device does by itself")]
pub async fn once_there_is_room<T, F: Future<Output = T>>(arena: &Arena, make: impl FnOnce() -> F) -> T {
    /// What takes the room of the arena is open for a while, so nobody has to look often.
    const AGAIN: u64 = 500;
    let block = loop {
        match arena.block_beside(Layout::new::<F>()) {
            Some(block) => break block,
            None => Timer::after_millis(AGAIN).await,
        }
    };
    Placed::inside(block, make).await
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

/// Something that is in the arena, whose memory is free again when this is dropped.
pub struct InArena<T> {
    it: NonNull<T>,
    /// Dropped after that.
    _block: Block<'static>,
}

#[allow(dead_code, reason = "a trial can have only works there")]
impl<T> InArena<T> {
    /// None when there is no room for it. It is inline so that it is made where it stays, and not on the stack.
    #[inline(always)]
    pub fn new(arena: &'static Arena, make: impl FnOnce() -> T) -> Option<Self> {
        let block = arena.block_beside(Layout::new::<T>())?;
        let it = block.start().cast::<T>();
        // SAFETY: the block is as large as this and lies as it has to, and is nobody else's.
        unsafe { it.write(make()) };
        Some(Self { it, _block: block })
    }
}

impl<T> Deref for InArena<T> {
    type Target = T;

    fn deref(&self) -> &T {
        // SAFETY: `new` wrote it there, and only this has it.
        unsafe { self.it.as_ref() }
    }
}

impl<T> DerefMut for InArena<T> {
    fn deref_mut(&mut self) -> &mut T {
        // SAFETY: as above.
        unsafe { self.it.as_mut() }
    }
}

impl<T> Drop for InArena<T> {
    fn drop(&mut self) {
        // SAFETY: as above, and nobody uses it after this.
        unsafe { self.it.drop_in_place() };
    }
}
