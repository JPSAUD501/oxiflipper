// SPDX-License-Identifier: GPL-3.0-only

//! Runs our own code that came from a file. `oxiflipper_modules` reads and checks it, and says what stays in memory. Here is
//! how to jump there.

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
use oxiflipper_firmware_modules::{
    Begun, Head, Job, Listed as Part, Works,
    commands::{Serves, Visit},
};
use oxiflipper_modules::{ALIGN, Bytes, Ground, Listed, Manifest, Refusal, read};
use oxiflipper_ui::{Area, Door, Ending};

use crate::arena::{Arena, Block};

/// A part that is in memory, checked and ready to run. It knows nothing of when the same part was there before.
///
/// Its clones are the same one, so the screens and a work can both have it, and whoever loads can keep it for the next
/// time. The last one to go gives the memory back.
pub struct Loaded {
    kept: NonNull<Kept>,
    _kept: PhantomData<Kept>,
}

/// It is behind the part, in the same block.
struct Kept {
    block: Block<'static>,
    part: &'static Listed,
    /// How many have it.
    count: Cell<usize>,
}

/// The same, for whoever knows of which area it is. It is the [`Door`] of that part.
pub struct Module<A> {
    loaded: Loaded,
    _area: PhantomData<fn() -> A>,
}

/// A work that a part does. It ends and gives back its memory when this is dropped.
pub struct Doing<'j> {
    // They go in this order: what a work has, where that was, and the code that it takes to let go of it.
    begun: Begun<'j>,
    _place: Block<'static>,
    _code: Loaded,
}

/// Where a part is in its block, which is where it starts, and what is behind it.
fn layout(part: &Listed) -> Option<(Layout, usize)> {
    Layout::from_size_align(part.room(), ALIGN).and_then(|part| part.extend(Layout::new::<Kept>())).ok()
}

/// The memory of the device. What an area knows is at the end of it and code at the start, so that there is one gap
/// between them and not many.
impl Ground for &'static Arena {
    type Block = Block<'static>;
    type Code = Loaded;

    fn block(&self, layout: Layout) -> Option<Block<'static>> {
        self.block_beside(layout)
    }

    fn block_for(&self, part: &'static Listed) -> Option<Block<'static>> {
        Arena::block(self, layout(part)?.0)
    }

    fn bytes<'b>(block: &'b mut Block<'static>) -> (&'b mut [u8], u32) {
        let base = block.start().addr().get() as u32;
        (block.bytes(), base)
    }

    fn begin(&self, part: &'static Listed, block: Block<'static>) -> Loaded {
        // What was just written has to be there before the core fetches it as code.
        asm::dsb();
        asm::isb();
        let (whole, behind) = defmt::unwrap!(layout(part));
        defmt::assert!(block.fits(whole));
        // SAFETY: the layout has room for it there, and it owns the block from now on.
        let kept = unsafe {
            let kept = block.start().add(behind).cast();
            kept.write(Kept { block, part, count: Cell::new(1) });
            kept
        };
        let loaded = Loaded { kept, _kept: PhantomData };
        loaded.head().tell_panics_to(panicked);
        loaded
    }

    fn is_used(code: &Loaded) -> bool {
        code.kept().count.get() > 1
    }
}

impl Loaded {
    fn kept(&self) -> &Kept {
        // SAFETY: it is there until the last one goes.
        unsafe { self.kept.as_ref() }
    }

    fn head(&self) -> &Head {
        // SAFETY: only `Ground::begin` makes one, after `oxiflipper_modules` compared all bytes with what `cargo modules`
        // made for this firmware from the same sources, and what that puts first is a `Head`. It stays there for as long as
        // `self`.
        unsafe { self.kept().block.start().cast::<Head>().as_ref() }
    }

    /// None when it is a part of another area.
    pub fn of<A: Area>(self) -> Option<Module<A>> {
        let part = Part::by_file(self.kept().part.name)?;
        (part.area == A::CARD.name).then_some(Module { loaded: self, _area: PhantomData })
    }

    /// The memory for one visit of these commands. There is none when this is the part of something else.
    pub fn room_for<F: Serves>(&self) -> Option<Layout> {
        if self.kept().part.name == F::FILE { self.head().room() } else { None }
    }

    /// Begins these commands in a block of [`Loaded::room_for`]. The code stays for as long as they are there.
    pub fn visit<'v, F: Serves + 'static>(self, place: Block<'static>, visit: Visit<'v, F>) -> Doing<'v> {
        defmt::assert!(self.room_for::<F>().is_some_and(|room| place.fits(room)));
        // SAFETY: the name of the file says that it is the part of these commands. Both the code and the place stay for as
        // long as they do, and the place is as large as the head says.
        let begun = unsafe { self.head().visit(place.start(), visit) };
        Doing { begun, _place: place, _code: self }
    }
}

impl Clone for Loaded {
    fn clone(&self) -> Self {
        let count = &self.kept().count;
        count.set(count.get() + 1);
        Self { kept: self.kept, _kept: PhantomData }
    }
}

impl Drop for Loaded {
    fn drop(&mut self) {
        let count = self.kept().count.get() - 1;
        self.kept().count.set(count);
        if count == 0 {
            // SAFETY: nobody else has it any more, and nobody reads it again.
            drop(unsafe { self.kept.read() });
        }
    }
}

impl<A: Works> Module<A> {
    /// The memory for one work of this part. There is none when others do its works.
    pub fn room(&self) -> Option<Layout> {
        self.loaded.head().room()
    }

    /// Begins a work of this part in a block of [`Module::room`]. The code stays for as long as that goes on.
    pub fn begin<'j>(self, place: Block<'static>, job: Job<'j, A>) -> Doing<'j> {
        defmt::assert!(self.room().is_some_and(|room| place.fits(room)));
        // SAFETY: `Loaded::of` saw that it is of this area. Both the code and the place stay for as long as the work, and the
        // place is as large as the head says.
        let begun = unsafe { self.loaded.head().begin(place.start(), job) };
        Doing { begun, _place: place, _code: self.loaded }
    }
}

impl<A: Area> Deref for Module<A> {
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
#[allow(dead_code, reason = "only the runner of scripts asks, and nobody runs it yet")]
pub async fn read_code<B: Bytes>(
    manifest: &Manifest,
    listed: &Listed,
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
