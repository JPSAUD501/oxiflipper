// SPDX-License-Identifier: GPL-3.0-only

//! Puts our own code from a file into memory, and lets it go again. `oxiflipper_modules` checks it. Here is how to jump
//! there.

use core::{
    alloc::Layout,
    cell::Cell,
    future::Future,
    marker::PhantomData,
    ops::Deref,
    panic::Location,
    pin::Pin,
    ptr::NonNull,
    task::{Context, Poll},
};

use cortex_m::asm;
use oxiflipper_firmware_modules::{Begun, Head, Job, Listed, Works};
use oxiflipper_modules::{ALIGN, Bytes, Manifest, Refusal, read};
use oxiflipper_ui::{Area, Door, Ending};

use crate::arena::{Arena, Block};

/// A part that is in memory, checked and ready to run. It knows nothing of when the same part was there before.
///
/// Its clones are the same one, so the screens and a work can both have it, and whoever loads can keep it for the next
/// time. The last one to go gives the memory back.
pub struct Loaded<'a> {
    kept: NonNull<Kept<'a>>,
    _kept: PhantomData<Kept<'a>>,
}

/// It is behind the part, in the same block.
struct Kept<'a> {
    block: Block<'a>,
    what: &'static Listed,
    /// How many have it.
    count: Cell<usize>,
}

/// The same, for whoever knows of which area it is. It is the [`Door`] of that part.
pub struct Module<'a, A> {
    loaded: Loaded<'a>,
    _area: PhantomData<fn() -> A>,
}

/// A work that a part does. It ends and gives back its memory when this is dropped.
pub struct Doing<'j> {
    // They go in this order: what a work has, where that was, and the code that it takes to let go of it.
    begun: Begun<'j>,
    _place: Block<'j>,
    _code: Loaded<'j>,
}

impl Arena {
    /// Reads a part of this build. Whatever is wrong with the file, nothing of it runs and the memory is free again.
    pub async fn load<B: Bytes>(
        &self,
        manifest: &Manifest,
        what: &'static Listed,
        file: &mut B,
    ) -> Result<Loaded<'_>, Refusal<B::Error>> {
        let listed = manifest.find(what.file).ok_or(Refusal::Unknown)?;
        let layout =
            Layout::from_size_align(listed.room(), ALIGN).and_then(|part| part.extend(Layout::new::<Kept<'_>>()));
        let (layout, behind) = layout.map_err(|_| Refusal::NoRoom)?;
        let mut block = self.block(layout).ok_or(Refusal::NoRoom)?;
        let start = block.start();
        read_code(manifest, listed, file, &mut block.bytes()[..behind], start).await?;
        // SAFETY: the layout has room for it there, and it owns the block from now on.
        let kept = unsafe {
            let kept = start.add(behind).cast();
            kept.write(Kept { block, what, count: Cell::new(1) });
            kept
        };
        let loaded = Loaded { kept, _kept: PhantomData };
        loaded.head().tell_panics_to(panicked);
        Ok(loaded)
    }
}

impl<'a> Loaded<'a> {
    fn kept(&self) -> &Kept<'a> {
        // SAFETY: it is there until the last one goes.
        unsafe { self.kept.as_ref() }
    }

    fn head(&self) -> &Head {
        // SAFETY: only `Arena::load` makes one, so these are the bytes that `cargo modules` made for this firmware from the
        // same sources, and what it puts first is a `Head`. It stays there for as long as `self`.
        unsafe { self.kept().block.start().cast::<Head>().as_ref() }
    }

    pub fn what(&self) -> &'static Listed {
        self.kept().what
    }

    /// None when it is a part of another area.
    pub fn of<A: Area>(self) -> Option<Module<'a, A>> {
        (self.what().area == A::CARD.name).then_some(Module { loaded: self, _area: PhantomData })
    }
}

impl Clone for Loaded<'_> {
    fn clone(&self) -> Self {
        let count = &self.kept().count;
        count.set(count.get() + 1);
        Self { kept: self.kept, _kept: PhantomData }
    }
}

impl Drop for Loaded<'_> {
    fn drop(&mut self) {
        let count = self.kept().count.get() - 1;
        self.kept().count.set(count);
        if count == 0 {
            // SAFETY: nobody else has it any more, and nobody reads it again.
            drop(unsafe { self.kept.read() });
        }
    }
}

impl<A: Works> Module<'_, A> {
    /// Begins a work of this part, or gives nothing when there is no memory for what it has while it goes on.
    pub fn begin<'j>(&self, job: Job<'j, A>) -> Option<Doing<'j>>
    where
        Self: 'j,
    {
        let code = self.loaded.clone();
        let place = code.kept().block.arena().block(code.head().room()?)?;
        // SAFETY: `Loaded::of` saw that it is of this area. The code stays for as long as the work goes on, and the place is
        // as large as the head says.
        let begun = unsafe { code.head().begin(place.start(), job) };
        Some(Doing { begun, _place: place, _code: code })
    }
}

impl<A: Area> Deref for Module<'_, A> {
    type Target = dyn Door<A>;

    fn deref(&self) -> &Self::Target {
        // SAFETY: `Loaded::of` saw that it is of this area. The door is borrowed from the code.
        unsafe { self.loaded.head().door() }
    }
}

impl Future for Doing<'_> {
    type Output = Ending;

    fn poll(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Ending> {
        Pin::new(&mut self.begun).poll(context)
    }
}

/// Reads a module into these bytes, which begin at this address, and after it any of it may run.
pub async fn read_code<B: Bytes>(
    manifest: &Manifest,
    listed: &oxiflipper_modules::Listed,
    file: &mut B,
    into: &mut [u8],
    start: NonNull<u8>,
) -> Result<(), Refusal<B::Error>> {
    read(manifest, listed, file, into, start.addr().get() as u32).await?;
    // What was just written has to be there before the core fetches it as code.
    asm::dsb();
    asm::isb();
    Ok(())
}

pub fn panicked(at: Option<&Location<'_>>) -> ! {
    match at {
        Some(at) => panic!("a module panicked at {}:{}", at.file(), at.line()),
        None => panic!("a module panicked"),
    }
}
