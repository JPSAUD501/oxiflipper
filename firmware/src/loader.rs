// SPDX-License-Identifier: GPL-3.0-only

//! Puts our own code from a file into memory, and lets it go again. `oxiflipper_modules` checks it. Here is how to jump
//! there.

use core::{alloc::Layout, marker::PhantomData, panic::Location, ptr::NonNull};

use cortex_m::asm;
use oxiflipper_firmware_modules::{
    door::Door,
    entry::{Brings, Entry, Head},
    ports::Ports,
};
use oxiflipper_modules::{ALIGN, Bytes, Manifest, Refusal, read};

use crate::arena::{Arena, Block};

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
        block.load(manifest, name, file).await?;
        Ok(Module(block))
    }
}

impl Block<'_> {
    /// Reads a module of this build into a place that somebody has, and keeps. What was there before is gone, also when the
    /// file is refused. It gives the module, and what is left of the place behind it.
    pub async fn load<B: Bytes>(
        &mut self,
        manifest: &Manifest,
        name: &str,
        file: &mut B,
    ) -> Result<(&Head, &mut [u8]), Refusal<B::Error>> {
        let listed = manifest.find(name).ok_or(Refusal::Unknown)?;
        let base = self.start().addr().get() as u32;
        let (module, rest) = self.bytes().split_at_mut_checked(listed.room()).ok_or(Refusal::NoRoom)?;
        read(listed, manifest.build, file, module, base).await?;
        // What was just written has to be there before the core fetches it as code.
        asm::dsb();
        asm::isb();
        // SAFETY: these are the bytes that `cargo modules` made for this firmware from the same sources, and what it puts
        // first is a `Head`. A block starts at a multiple of `ALIGN`, and these bytes are borrowed for as long as the head.
        let head = unsafe { NonNull::from(module).cast::<Head>().as_ref() };
        head.tell_panics_to(panicked);
        Ok((head, rest))
    }
}

impl<'a> Module<'a> {
    pub fn start(&self) -> NonNull<u8> {
        self.0.start()
    }

    /// Opens the area that it brings, which may use what `ports` lend until it is closed. None when it brings none, or when
    /// there is no memory for what the area holds.
    pub fn open<'p>(self, ports: Ports<'p>) -> Option<Open<'a, 'p, Self>> {
        // SAFETY: only `Arena::load` makes one, so these are the bytes that `cargo modules` made for this firmware from the
        // same sources, and what it puts first is a `Head`. It stays there for as long as `self`.
        let head = unsafe { self.start().cast::<Head>().as_ref() };
        let Brings::Area(entry) = head.brings else { return None };
        let arena = self.0.arena();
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
