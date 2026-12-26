// SPDX-License-Identifier: GPL-3.0-only

//! The memory for what is not always there: modules, apps, and what an open area holds. Where it is and why is in
//! docs/architecture/modules.md.

use core::{
    alloc::Layout,
    cell::RefCell,
    marker::PhantomData,
    mem::{self, MaybeUninit},
    ops::{Deref, DerefMut, Range},
    ptr::{self, NonNull},
    sync::atomic::{AtomicBool, Ordering},
};

use oxiflipper_modules::Shelf;

/// How many things can be there at once. A script has the most: Momentum's own examples load up to 14 modules.
const MOST: usize = 32;

unsafe extern "C" {
    // memory.x says where they are. Only their addresses mean something.
    static _arena_start: u8;
    static _arena_end: u8;
}

pub struct Arena {
    start: NonNull<u8>,
    shelf: RefCell<Shelf<MOST>>,
}

/// A piece of the arena, and nobody else's until it is dropped.
pub struct Block<'a> {
    arena: &'a Arena,
    range: Range<usize>,
}

/// A value in a block of the arena. Both go when this is dropped.
pub struct Place<'a, T> {
    block: Block<'a>,
    _value: PhantomData<T>,
}

impl Arena {
    /// It can only be had once.
    pub fn take() -> Option<Self> {
        static IS_TAKEN: AtomicBool = AtomicBool::new(false);
        let (start, end) = ((&raw const _arena_start).addr(), (&raw const _arena_end).addr());
        // It is no part of the program, so the compiler knows of nothing that is there.
        let start = NonNull::new(ptr::with_exposed_provenance_mut(start))?;
        let is_first = !IS_TAKEN.swap(true, Ordering::Relaxed);
        is_first.then(|| Self { start, shelf: RefCell::new(Shelf::new(start.addr().get()..end)) })
    }

    /// None when there is no gap for it.
    pub fn block(&self, layout: Layout) -> Option<Block<'_>> {
        let range = self.shelf.borrow_mut().take(layout.size(), layout.align())?;
        Some(Block { arena: self, range })
    }

    /// `fill` writes the value there, so that it never has to be on the stack whole. None when there is no gap for it, and
    /// then nothing is made.
    pub fn place<T>(&self, fill: impl FnOnce(&mut MaybeUninit<T>) -> &mut T) -> Option<Place<'_, T>> {
        let block = self.block(Layout::new::<T>())?;
        let at = block.start().cast::<T>();
        // SAFETY: the block has the size and the alignment of `T`, and nobody else has an address of it.
        let made = fill(unsafe { at.cast::<MaybeUninit<T>>().as_mut() });
        // Otherwise it is one from elsewhere, and there may be nothing here.
        assert!(ptr::eq(made, at.as_ptr()));
        Some(Place { block, _value: PhantomData })
    }

    /// In bytes, all together.
    pub fn free(&self) -> usize {
        self.shelf.borrow().free()
    }
}

impl<'a> Block<'a> {
    #[allow(dead_code, reason = "an app needs no other block")]
    pub fn arena(&self) -> &'a Arena {
        self.arena
    }

    pub fn start(&self) -> NonNull<u8> {
        let start = self.arena.start;
        // SAFETY: the shelf only gives out what is in the arena.
        unsafe { start.add(self.range.start - start.addr().get()) }
    }

    pub fn bytes(&mut self) -> &mut [u8] {
        // SAFETY: only this has the range. The arena is outside of the program, so what is there before anyone writes it is
        // some number, and never undefined.
        unsafe { NonNull::slice_from_raw_parts(self.start(), self.range.len()).as_mut() }
    }
}

impl<T> Place<'static, T> {
    /// It is never given back.
    pub fn keep(self) -> &'static mut T {
        let mut at = self.block.start().cast();
        mem::forget(self);
        // SAFETY: the value is there for as long as the arena, which never goes, and only this has it now.
        unsafe { at.as_mut() }
    }
}

impl<T> Deref for Place<'_, T> {
    type Target = T;

    fn deref(&self) -> &T {
        // SAFETY: `Arena::place` saw the value written there. The block is nobody else's, and stays for as long as `self`.
        unsafe { self.block.start().cast().as_ref() }
    }
}

impl<T> DerefMut for Place<'_, T> {
    fn deref_mut(&mut self) -> &mut T {
        // SAFETY: as in `deref`, and `self` is borrowed for as long as the value.
        unsafe { self.block.start().cast().as_mut() }
    }
}

impl<T> Drop for Place<'_, T> {
    fn drop(&mut self) {
        // SAFETY: nobody can ask for the value after this, and the block goes later.
        unsafe { self.block.start().cast::<T>().drop_in_place() };
    }
}

impl Drop for Block<'_> {
    fn drop(&mut self) {
        self.arena.shelf.borrow_mut().give_back(&self.range);
    }
}
