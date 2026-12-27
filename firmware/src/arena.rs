// SPDX-License-Identifier: GPL-3.0-only

//! The memory for what is not always there: modules, apps, and what an open area holds. Where it is and why is in
//! docs/architecture/modules.md.

use core::{
    alloc::Layout,
    cell::{Cell, RefCell},
    ops::Range,
    ptr::{self, NonNull},
    sync::atomic::{AtomicBool, AtomicU32, Ordering},
};

use oxiflipper_modules::{ALIGN, Shelf};

/// How many things can be there at once. A script has the most: Momentum's own examples load up to 14 modules.
const MOST: usize = 32;

unsafe extern "C" {
    // memory.x says where they are. Only their addresses mean something.
    static _arena_start: u8;
    static _arena_end: u8;
}

/// For whoever cannot ask the arena any more, because what had it went wrong. There is none before it was taken.
static FREE: AtomicU32 = AtomicU32::new(u32::MAX);

/// How much of it was free after the last change, in bytes.
#[allow(dead_code, reason = "not every program keeps a crash")]
pub fn free_at_last() -> Option<u32> {
    Some(FREE.load(Ordering::Relaxed)).filter(|free| *free != u32::MAX)
}

pub struct Arena {
    start: NonNull<u8>,
    shelf: RefCell<Shelf<MOST>>,
    /// The least that was free.
    least: Cell<usize>,
}

/// A piece of the arena, and nobody else's until it is dropped.
pub struct Block<'a> {
    arena: &'a Arena,
    range: Range<usize>,
}

impl Arena {
    /// It can only be had once.
    pub fn take() -> Option<Self> {
        static IS_TAKEN: AtomicBool = AtomicBool::new(false);
        let (start, end) = ((&raw const _arena_start).addr(), (&raw const _arena_end).addr());
        // It is no part of the program, so the compiler knows of nothing that is there.
        let start = NonNull::new(ptr::with_exposed_provenance_mut(start))?;
        let is_first = !IS_TAKEN.swap(true, Ordering::Relaxed);
        is_first.then(|| {
            let shelf = RefCell::new(Shelf::new(start.addr().get()..end));
            let arena = Self { start, shelf, least: Cell::new(usize::MAX) };
            arena.note();
            arena
        })
    }

    /// None when there is no gap for it.
    pub fn block(&self, layout: Layout) -> Option<Block<'_>> {
        let range = self.shelf.borrow_mut().take(layout.size(), layout.align())?;
        self.note();
        Some(Block { arena: self, range })
    }

    /// The most bytes that a block could have now.
    #[allow(dead_code, reason = "only a script takes all that there is")]
    pub fn widest(&self) -> usize {
        self.shelf.borrow().widest(ALIGN)
    }

    /// In bytes, all together.
    pub fn free(&self) -> usize {
        self.shelf.borrow().free()
    }

    #[allow(dead_code, reason = "an app does not ask")]
    pub fn size(&self) -> usize {
        self.shelf.borrow().size()
    }

    /// The least that was free since the start, in bytes.
    #[allow(dead_code, reason = "an app does not ask")]
    pub fn least_free(&self) -> usize {
        self.least.get()
    }

    /// What is free in one place, one after the other.
    #[allow(dead_code, reason = "an app does not ask")]
    pub fn gap(&self, number: usize) -> Option<Range<usize>> {
        self.shelf.borrow().gaps().nth(number)
    }

    fn note(&self) {
        let free = self.free();
        self.least.set(self.least.get().min(free));
        FREE.store(free as u32, Ordering::Relaxed);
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

impl Block<'_> {
    /// Keeps only so many bytes, and gives back what comes after them. A block that has fewer stays as it is.
    #[allow(dead_code, reason = "only a script takes more than it needs")]
    pub fn shrink(&mut self, size: usize) {
        if let Some(range) = self.arena.shelf.borrow_mut().shrink(&self.range, size) {
            self.range = range;
        }
    }
}

impl Drop for Block<'_> {
    fn drop(&mut self) {
        self.arena.shelf.borrow_mut().give_back(&self.range);
        self.arena.note();
    }
}
