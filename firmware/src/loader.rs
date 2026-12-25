// SPDX-License-Identifier: GPL-3.0-only

//! Puts our own code from a file into memory, and lets it go again. `oxiflipper_modules` checks it. Here is what only the
//! chip knows: where the memory is, and how to jump there.

use core::{
    alloc::Layout,
    cell::RefCell,
    marker::PhantomData,
    ops::Range,
    panic::Location,
    ptr::{self, NonNull},
    sync::atomic::{AtomicBool, Ordering},
};

use cortex_m::asm;
use oxiflipper_firmware_modules::{
    door::Door,
    entry::{Entry, Head},
    ports::Ports,
};
use oxiflipper_modules::{ALIGN, Bytes, Manifest, Refusal, Shelf, read};

/// How many things can be there at once. A script has the most: Momentum's own examples load up to 14 modules.
const MOST: usize = 32;

unsafe extern "C" {
    // memory.x says where they are. Only their addresses mean something.
    static _arena_start: u8;
    static _arena_end: u8;
}

/// The memory for what is not always there: modules, and what an open area holds.
pub struct Arena {
    start: NonNull<u8>,
    shelf: RefCell<Shelf<MOST>>,
}

/// A piece of the arena, and nobody else's until it is dropped.
pub struct Block<'a> {
    arena: &'a Arena,
    range: Range<usize>,
}

/// Code of this build, checked and ready to run.
pub struct Module<'a>(Block<'a>);

/// An area that is open. It ends and gives back its memory when this is dropped. `C` is what keeps its code there: a
/// [`Module`], or nothing for one in flash.
pub struct Open<'a, 'p, C> {
    door: NonNull<dyn Door>,
    entry: Entry,
    room: Block<'a>,
    _code: C,
    _ports: PhantomData<Ports<'p>>,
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

    /// In bytes, all together.
    pub fn free(&self) -> usize {
        self.shelf.borrow().free()
    }

    /// Reads a module of this build. Whatever is wrong with the file, nothing of it runs and the memory is free again.
    pub async fn load<B: Bytes>(
        &self,
        manifest: &Manifest,
        name: &str,
        file: &mut B,
    ) -> Result<Module<'_>, Refusal<B::Error>> {
        let listed = manifest.find(name).ok_or(Refusal::Unknown)?;
        let layout = Layout::from_size_align(listed.room(), ALIGN).map_err(|_| Refusal::NoRoom)?;
        let mut block = self.block(layout).ok_or(Refusal::NoRoom)?;
        let base = block.start().addr().get() as u32;
        read(listed, manifest.build, file, block.bytes(), base).await?;
        // What was just written has to be there before the core fetches it as code.
        asm::dsb();
        asm::isb();
        Ok(Module(block))
    }
}

impl Block<'_> {
    pub fn start(&self) -> NonNull<u8> {
        let start = self.arena.start;
        // SAFETY: the shelf only gives out what is in the arena.
        unsafe { start.add(self.range.start - start.addr().get()) }
    }

    fn bytes(&mut self) -> &mut [u8] {
        // SAFETY: only this has the range. The arena is outside of the program, so what is there before anyone writes it is
        // some number, and never undefined.
        unsafe { NonNull::slice_from_raw_parts(self.start(), self.range.len()).as_mut() }
    }
}

impl Drop for Block<'_> {
    fn drop(&mut self) {
        self.arena.shelf.borrow_mut().give_back(&self.range);
    }
}

impl<'a> Module<'a> {
    pub fn start(&self) -> NonNull<u8> {
        self.0.start()
    }

    /// Opens the area that it brings, which may use what `ports` lend until it is closed. None when there is no memory for
    /// what the area holds.
    pub fn open<'p>(self, ports: Ports<'p>) -> Option<Open<'a, 'p, Self>> {
        // SAFETY: only `Arena::load` makes one, so these are the bytes that `cargo modules` made for this firmware from the
        // same sources, and what it puts first is a `Head`. It stays there for as long as `self`.
        let head = unsafe { self.start().cast::<Head>().as_ref() };
        head.tell_panics_to(panicked);
        let entry = head.entry;
        let arena = self.0.arena;
        Open::new(arena, entry, self, ports)
    }
}

fn panicked(at: Option<&Location<'_>>) -> ! {
    match at {
        Some(at) => defmt::panic!("a module panicked at {}:{}", at.file(), at.line()),
        None => defmt::panic!("a module panicked"),
    }
}

impl<'a, 'p, C> Open<'a, 'p, C> {
    fn new(arena: &'a Arena, entry: Entry, code: C, ports: Ports<'p>) -> Option<Self> {
        let room = arena.block(entry.room)?;
        // SAFETY: the room is as wide as the entry asks. It stays until `drop`, as do the code and what the ports borrow.
        let door = unsafe { entry.open(room.start(), ports) };
        Some(Self { door, entry, room, _code: code, _ports: PhantomData })
    }

    pub fn door(&mut self) -> &mut (dyn Door + '_) {
        // SAFETY: `entry.open` made it, and it is only reached through here.
        unsafe { self.door.as_mut() }
    }
}

impl<'a, 'p> Open<'a, 'p, ()> {
    /// Opens an area whose code is in flash.
    pub fn from_flash(arena: &'a Arena, entry: Entry, ports: Ports<'p>) -> Option<Self> {
        Self::new(arena, entry, (), ports)
    }
}

impl<C> Drop for Open<'_, '_, C> {
    fn drop(&mut self) {
        // SAFETY: it was opened once, in `new`, and the door ends with `self`. The code goes after this.
        unsafe { self.entry.close(self.room.start()) };
    }
}
