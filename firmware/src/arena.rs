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

use embassy_sync::blocking_mutex::CriticalSectionMutex;
use oxiflipper_modules::{ALIGN, Listed, Shelf};

/// How many things can be there at once. A script has the most: Momentum's own examples load up to 14 modules.
pub const MOST: usize = 32;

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

/// A part whose code is in memory, and where it starts.
#[derive(Clone, Copy)]
pub struct Code {
    pub part: &'static Listed,
    pub start: u32,
}

/// For a crash, which says in which part it was. When there are more of them than this, it says the address in memory.
static CODES: CriticalSectionMutex<Cell<[Option<Code>; 8]>> = CriticalSectionMutex::new(Cell::new([None; _]));

/// The part that has this address.
#[allow(dead_code, reason = "not every program keeps a crash")]
#[inline(never)] // A crash asks often, and has to do with little of the stack.
pub fn code_with(address: u32) -> Option<Code> {
    let has_it = |code: &Code| (code.start..code.start + code.part.image() as u32).contains(&address);
    CODES.lock(|codes| codes.get()).into_iter().flatten().find(has_it)
}

/// [`code_with`] finds a part for as long as this is there.
pub struct Noted(u32);

impl Noted {
    #[allow(dead_code, reason = "not every program loads parts")]
    pub fn new(part: &'static Listed, start: u32) -> Self {
        change_codes(|code| code.is_none(), Some(Code { part, start }));
        Self(start)
    }
}

impl Drop for Noted {
    fn drop(&mut self) {
        change_codes(|code| code.is_some_and(|code| code.start == self.0), None);
    }
}

fn change_codes(is_it: impl Fn(&Option<Code>) -> bool, to: Option<Code>) {
    CODES.lock(|codes| {
        let mut all = codes.get();
        if let Some(code) = all.iter_mut().find(|code| is_it(code)) {
            *code = to;
        }
        codes.set(all);
    });
}

/// Who has something in the arena that is only there for the next time, such as the code of a part that was closed.
pub trait Spare {
    /// Lets go of the one that was used the longest ago. False when there is none.
    fn let_go(&self) -> bool;
}

/// Where a block goes.
#[derive(Clone, Copy)]
enum End {
    /// The lowest place where it fits.
    Low,
    /// The highest one.
    High,
}

pub struct Arena {
    shelf: CriticalSectionMutex<RefCell<Shelf<MOST>>>,
    spare: Cell<Option<&'static dyn Spare>>,
}

// SAFETY: the shelf has its lock, and what is in a block is of whoever has the block. What is spare has none: whoever asks
// for a block is a task, or runs before the first of them, and the tasks take turns.
unsafe impl Sync for Arena {}

/// For what is deep inside of a driver, and only now and then needs room.
static SHARED: CriticalSectionMutex<Cell<Option<&'static Arena>>> = CriticalSectionMutex::new(Cell::new(None));

/// A piece of the arena, and nobody else's until it is dropped.
pub struct Block<'a> {
    arena: &'a Arena,
    range: Range<usize>,
}

impl Arena {
    /// It can only be had once.
    #[allow(dead_code, reason = "a trial can have no driver that needs room")]
    pub fn take() -> Option<Self> {
        static IS_TAKEN: AtomicBool = AtomicBool::new(false);
        let (start, end) = ((&raw const _arena_start).addr(), (&raw const _arena_end).addr());
        let is_first = !IS_TAKEN.swap(true, Ordering::Relaxed);
        is_first.then(|| {
            let shelf = CriticalSectionMutex::new(RefCell::new(Shelf::new(start..end)));
            let arena = Self { shelf, spare: Cell::new(None) };
            arena.note();
            arena
        })
    }

    /// From here on [`Arena::shared`] gives it.
    #[allow(dead_code, reason = "a trial can have no driver that needs room")]
    pub fn share(&'static self) {
        SHARED.lock(|shared| shared.set(Some(self)));
    }

    /// None when nobody shared it.
    #[allow(dead_code, reason = "a trial can have no driver that needs room")]
    pub fn shared() -> Option<&'static Self> {
        SHARED.lock(|shared| shared.get())
    }

    /// What this has goes from here on when somebody finds no gap. It is for whoever starts the device.
    #[allow(dead_code, reason = "a trial can have all of its code in the flash")]
    pub fn has_spare(&self, spare: &'static dyn Spare) {
        self.spare.set(Some(spare));
    }

    /// Everybody asks here, so nobody is told that there is no room while something is in the way that nobody uses. An
    /// interrupt never asks: it may come in the middle of what a task does with that.
    fn find(&self, layout: Layout, end: End) -> Option<Block<'_>> {
        let (size, align) = (layout.size(), layout.align());
        loop {
            let range = self.shelf.lock(|shelf| match end {
                End::Low => shelf.borrow_mut().take(size, align),
                End::High => shelf.borrow_mut().take_last(size, align),
            });
            if let Some(range) = range {
                self.note();
                return Some(Block { arena: self, range });
            }
            if !self.let_go() {
                return None;
            }
        }
    }

    fn let_go(&self) -> bool {
        self.spare.get().is_some_and(Spare::let_go)
    }

    /// For what is open. None when there is no gap for it.
    #[allow(dead_code, reason = "no part is opened yet")]
    pub fn block(&self, layout: Layout) -> Option<Block<'_>> {
        self.find(layout, End::Low)
    }

    /// For what works beside that. It is at the far end, where it leaves no hole when it goes.
    #[allow(dead_code, reason = "a trial can have no driver that needs room")]
    pub fn block_beside(&self, layout: Layout) -> Option<Block<'_>> {
        self.find(layout, End::High)
    }

    /// Who has what, as it is now.
    #[allow(dead_code, reason = "a trial can have no test that asks")]
    pub fn look<T>(&self, look: impl FnOnce(&Shelf<MOST>) -> T) -> T {
        self.shelf.lock(|shelf| look(&shelf.borrow()))
    }

    /// The most bytes that a block could have, without all that nobody uses.
    #[allow(dead_code, reason = "only a script takes all that there is")]
    pub fn make_widest(&self) -> usize {
        while self.let_go() {}
        self.shelf.lock(|shelf| shelf.borrow().widest(ALIGN))
    }

    /// In bytes, all together.
    #[allow(dead_code, reason = "no part is opened yet")]
    pub fn free(&self) -> usize {
        self.shelf.lock(|shelf| shelf.borrow().free())
    }

    #[allow(dead_code, reason = "an app does not ask")]
    pub fn size(&self) -> usize {
        self.shelf.lock(|shelf| shelf.borrow().whole().len())
    }

    /// The least that was free since the start, in bytes.
    #[allow(dead_code, reason = "an app does not ask")]
    pub fn least_free(&self) -> usize {
        self.shelf.lock(|shelf| shelf.borrow().least())
    }

    /// What is free in one place, one after the other.
    #[allow(dead_code, reason = "an app does not ask")]
    pub fn gap(&self, number: usize) -> Option<Range<usize>> {
        self.shelf.lock(|shelf| shelf.borrow().gaps().nth(number))
    }

    fn note(&self) {
        FREE.store(self.free() as u32, Ordering::Relaxed);
    }
}

impl<'a> Block<'a> {
    #[allow(dead_code, reason = "an app needs no other block")]
    pub fn arena(&self) -> &'a Arena {
        self.arena
    }

    /// Whether something with this layout can be here.
    #[allow(dead_code, reason = "only what an area keeps in a room asks")]
    pub fn fits(&self, layout: Layout) -> bool {
        self.range.len() >= layout.size() && self.range.start.is_multiple_of(layout.align())
    }

    pub fn start(&self) -> NonNull<u8> {
        // It is no part of the program, so the compiler knows of nothing that is there.
        let start = ptr::with_exposed_provenance_mut(self.range.start);
        // SAFETY: the shelf only gives out what is in the arena, and that does not begin at 0.
        unsafe { NonNull::new_unchecked(start) }
    }

    /// For something that stays until the device is off.
    #[allow(dead_code, reason = "only what is always there needs it")]
    pub fn keep(self) -> NonNull<u8> {
        let start = self.start();
        core::mem::forget(self);
        start
    }

    pub fn bytes(&mut self) -> &mut [u8] {
        // SAFETY: only this has the range. The arena is outside of the program, so what is there before anyone writes it is
        // some number, and never undefined.
        unsafe { NonNull::slice_from_raw_parts(self.start(), self.range.len()).as_mut() }
    }
}

impl AsMut<[u8]> for Block<'_> {
    fn as_mut(&mut self) -> &mut [u8] {
        self.bytes()
    }
}

impl Block<'_> {
    /// Keeps only so many bytes, and gives back what comes after them. A block that has fewer stays as it is.
    #[allow(dead_code, reason = "only a script takes more than it needs")]
    pub fn shrink(&mut self, size: usize) {
        if let Some(range) = self.arena.shelf.lock(|shelf| shelf.borrow_mut().shrink(&self.range, size)) {
            self.range = range;
        }
    }
}

impl Drop for Block<'_> {
    fn drop(&mut self) {
        self.arena.shelf.lock(|shelf| shelf.borrow_mut().give_back(&self.range));
        self.arena.note();
    }
}
