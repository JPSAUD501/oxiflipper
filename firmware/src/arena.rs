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

/// A part whose code is in memory, what it is called, and where it starts.
#[derive(Clone, Copy)]
pub struct Code {
    pub part: &'static Listed,
    #[allow(dead_code, reason = "not every program keeps a crash")]
    pub name: &'static str,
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
    pub fn new(part: &'static Listed, name: &'static str, start: u32) -> Self {
        change_codes(|code| code.is_none(), Some(Code { part, name, start }));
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

pub struct Arena {
    start: NonNull<u8>,
    shelf: CriticalSectionMutex<RefCell<Shelf<MOST>>>,
}

// SAFETY: the start is only an address, the shelf has its lock, and what is in a block is of whoever has the block.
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
        // It is no part of the program, so the compiler knows of nothing that is there.
        let start = NonNull::new(ptr::with_exposed_provenance_mut(start))?;
        let is_first = !IS_TAKEN.swap(true, Ordering::Relaxed);
        is_first.then(|| {
            let shelf = CriticalSectionMutex::new(RefCell::new(Shelf::new(start.addr().get()..end)));
            let arena = Self { start, shelf };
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

    /// For what is open. None when there is no gap for it.
    #[allow(dead_code, reason = "no part is opened yet")]
    pub fn block(&self, layout: Layout) -> Option<Block<'_>> {
        let range = self.shelf.lock(|shelf| shelf.borrow_mut().take(layout.size(), layout.align()))?;
        self.note();
        Some(Block { arena: self, range })
    }

    /// For what works beside that. It is at the far end, where it leaves no hole when it goes.
    #[allow(dead_code, reason = "a trial can have no driver that needs room")]
    pub fn block_beside(&self, layout: Layout) -> Option<Block<'_>> {
        let range = self.shelf.lock(|shelf| shelf.borrow_mut().take_last(layout.size(), layout.align()))?;
        self.note();
        Some(Block { arena: self, range })
    }

    /// Who has what, as it is now.
    #[allow(dead_code, reason = "a trial can have no test that asks")]
    pub fn look<T>(&self, look: impl FnOnce(&Shelf<MOST>) -> T) -> T {
        self.shelf.lock(|shelf| look(&shelf.borrow()))
    }

    /// The most bytes that a block could have now.
    #[allow(dead_code, reason = "only a script takes all that there is")]
    pub fn widest(&self) -> usize {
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
        let start = self.arena.start;
        // SAFETY: the shelf only gives out what is in the arena.
        unsafe { start.add(self.range.start - start.addr().get()) }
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

/// The place of something that is there until the end, in the memory that the program has. Only the first who comes here gets
/// it: anyone after that stops the device.
#[allow(unused_macros, reason = "a trial can have nothing that stays")]
macro_rules! place {
    ($(in $section:literal,)? $what:ty) => {{
        $(#[unsafe(link_section = $section)])?
        static mut PLACE: ::core::mem::MaybeUninit<$what> = ::core::mem::MaybeUninit::uninit();
        static IS_TAKEN: ::core::sync::atomic::AtomicBool = ::core::sync::atomic::AtomicBool::new(false);
        $crate::arena::only_once(&IS_TAKEN);
        // SAFETY: nobody gets past that a second time, so there is one reference to it.
        unsafe { &mut *&raw mut PLACE }
    }};
}
#[allow(unused_imports, reason = "a trial can have nothing that stays")]
pub(crate) use place;

/// Something that is there until the end, as everybody sees it.
#[allow(unused_macros, reason = "a trial can have nothing that stays")]
macro_rules! lasting {
    ($what:ty, $made:expr) => {
        &*$crate::arena::place!($what).write($made)
    };
}
#[allow(unused_imports, reason = "a trial can have nothing that stays")]
pub(crate) use lasting;

/// For [`place`], which has it once in the flash.
#[allow(dead_code, reason = "a trial can have nothing that stays")]
pub fn only_once(is_taken: &AtomicBool) {
    defmt::assert!(!is_taken.swap(true, Ordering::Relaxed));
}
