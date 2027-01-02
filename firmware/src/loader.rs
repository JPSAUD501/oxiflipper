// SPDX-License-Identifier: GPL-3.0-only

//! Runs our own code that came from a file. `oxiflipper_modules` reads and checks it, and says what stays in memory. Here is
//! how to jump there.

use core::{
    alloc::Layout,
    cell::Cell,
    future::Future,
    marker::PhantomData,
    mem::ManuallyDrop,
    ops::Deref,
    pin::Pin,
    ptr::NonNull,
    task::{Context, Poll},
};

use cortex_m::asm;
use oxiflipper_firmware_modules::{
    Begun, Errand, Head, Listed as Areas, Marked, Works,
    commands::{Kit, Visit},
};
use oxiflipper_modules::{ALIGN, Ground, Listed, Manifest, Refusal, Source, read};
use oxiflipper_storage::Error;
use oxiflipper_ui::{Ending, Gate, card_code, oxi::ProblemCode};

use crate::{
    arena::{Arena, Block, Noted},
    stand,
};

/// What is said to a person or to a program of code that did not come from the card.
#[allow(dead_code, reason = "a trial can have nobody who says it")]
pub const fn why_not(refusal: Refusal<Error>) -> ProblemCode {
    match refusal {
        Refusal::Unknown => ProblemCode::NotFound,
        Refusal::OtherBuild(_) => ProblemCode::Unsupported,
        Refusal::Cut => ProblemCode::Damaged,
        Refusal::Changed => ProblemCode::Changed,
        Refusal::NoRoom => ProblemCode::Failed,
        Refusal::Unread(error) => card_code(error),
    }
}

/// A part that is in memory, checked and ready to run. It knows nothing of when the same part was there before. It is the
/// [`Gate`] of that part.
///
/// Its clones are the same one, so the screens and a work can both have it, and whoever loads can keep it for the next
/// time. The last one to go gives the memory back.
pub struct Loaded {
    kept: NonNull<Kept>,
    _kept: PhantomData<Kept>,
}

/// It is behind the part, in the same block.
struct Kept {
    // It goes before the memory does.
    _noted: Noted,
    block: Block<'static>,
    part: &'static Listed,
    /// How many have it.
    count: Cell<usize>,
}

/// A work that a part does. It ends and gives back its memory when this is dropped.
pub struct Doing<'j> {
    // They go in this order: what a work has, where that was, and the code that it takes to let go of it.
    begun: Begun<'j>,
    _place: Block<'static>,
    _code: Option<Loaded>,
}

impl<'j> Doing<'j> {
    /// One whose code is always there, for a trial that has no part on the card.
    #[allow(dead_code, reason = "the firmware has parts")]
    pub fn in_flash<F: Future<Output = Ending> + 'j>(arena: &'static Arena, work: F) -> Option<Self> {
        let place = arena.block_beside(Layout::new::<F>())?;
        let doing = place.start().cast::<F>();
        // SAFETY: the block is as large as this and lies as it has to, and is nobody else's.
        unsafe { doing.write(work) };
        // SAFETY: it stays there until this is dropped.
        Some(Self { begun: unsafe { Begun::new(doing) }, _place: place, _code: None })
    }
}

/// For a part that has its joint with it: one of the two heads that are in it begins the other.
#[allow(dead_code, reason = "only the whole firmware has such parts")]
impl<'j> Doing<'j> {
    /// Begins the work of a part that runs already.
    pub fn of_own<A: Works>(
        arena: &'static Arena,
        head: &'static Head,
        errand: Errand<'j>,
        ports: A::Ports<'j>,
    ) -> Option<Self> {
        let ports = ManuallyDrop::new(ports);
        // SAFETY: they are the ports of this area, and nobody has them after this.
        unsafe { Self::begin_own(arena, head, errand, NonNull::from(&ports).cast()) }
    }

    /// # Safety
    /// The head is of a part of the area that the ports are of, and they are the part's from here on.
    unsafe fn begin_own(
        arena: &'static Arena,
        head: &'static Head,
        errand: Errand<'j>,
        ports: NonNull<()>,
    ) -> Option<Self> {
        let place = arena.block_beside(head.room()?)?;
        // SAFETY: as the caller promises. The place is as large as the head says, and stays until this is dropped. Who calls
        // this is code of the same part, so that stays too.
        let begun = unsafe { head.begin(place.start(), errand, ports) }?;
        Some(Self { begun, _place: place, _code: None })
    }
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
        let noted = Noted::new(part, block.start().addr().get() as u32);
        // SAFETY: the layout has room for it there, and it owns the block from now on.
        let kept = unsafe {
            let kept = block.start().add(behind).cast();
            kept.write(Kept { _noted: noted, block, part, count: Cell::new(1) });
            kept
        };
        let loaded = Loaded { kept, _kept: PhantomData };
        loaded.head().meet(panicked, &stand::Stacked);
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

    /// The memory for one work of this part.
    pub fn room(&self) -> Option<Layout> {
        self.head().room()
    }

    /// Begins a work of this part in a block of [`Loaded::room`], with the ports of its area. The code stays for as long as
    /// that goes on. There is none when it is a part of another area.
    pub fn begin<'j, A: Works>(
        self,
        place: Block<'static>,
        errand: Errand<'j>,
        ports: A::Ports<'j>,
    ) -> Option<Doing<'j>> {
        let ports = ManuallyDrop::new(ports);
        // SAFETY: they are the ports of this area, and nobody has them after this.
        unsafe { self.begin_in(A::CARD.name, place, errand, NonNull::from(&ports).cast()) }
    }

    /// # Safety
    /// The ports are those of the area with this name, and are the part's from here on. For a part that has its joint with
    /// it they are those of the joint.
    pub unsafe fn begin_in<'j>(
        self,
        area: &str,
        place: Block<'static>,
        errand: Errand<'j>,
        ports: NonNull<()>,
    ) -> Option<Doing<'j>> {
        Areas::files_of(area).iter().find(|file| **file == self.kept().part.name)?;
        defmt::assert!(self.room().is_some_and(|room| place.fits(room)));
        // SAFETY: it is a part of this area. Both the code and the place stay for as long as the work, and the place is as
        // large as the head says.
        let begun = unsafe { self.head().begin(place.start(), errand, ports) }?;
        Some(Doing { begun, _place: place, _code: Some(self) })
    }

    /// The memory for one visit of the commands that this part has.
    pub fn room_to_visit(&self) -> Option<Layout> {
        self.head().room()
    }

    /// Begins commands in a block of [`Loaded::room_to_visit`]. The code stays for as long as they are there.
    pub fn visit<'v, K: Kit>(self, place: Block<'static>, visit: Visit<'v, K>) -> Doing<'v> {
        defmt::assert!(K::FILES.contains(&self.kept().part.name));
        defmt::assert!(self.room_to_visit().is_some_and(|room| place.fits(room)));
        // SAFETY: the name of the file says that it is a part of this kit. Both the code and the place stay for as long as
        // the commands do, and the place is as large as the head says.
        let begun = unsafe { self.head().visit(place.start(), visit) };
        Doing { begun, _place: place, _code: Some(self) }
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

impl Deref for Loaded {
    type Target = dyn Gate<Marked>;

    fn deref(&self) -> &Self::Target {
        self.head().gate()
    }
}

impl Future for Doing<'_> {
    type Output = Ending;

    fn poll(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Ending> {
        Pin::new(&mut self.begun).poll(context)
    }
}

/// Reads a module into these bytes as if they began at this address. When they do, any of it may run after this.
#[allow(dead_code, reason = "only the runner of scripts asks, and nobody runs it yet")]
pub fn read_code<S: Source + ?Sized>(
    manifest: &Manifest,
    listed: &Listed,
    file: &mut S,
    into: &mut [u8],
    base: u32,
) -> Result<(), Refusal<S::Error>> {
    read(manifest, listed, file, into, base)?;
    // What was just written has to be there before the core fetches it as code.
    asm::dsb();
    asm::isb();
    Ok(())
}

/// A panic of a part is one of the firmware. It is cold, as all that only says so: see `crash.rs`.
#[cold]
pub fn panicked() -> ! {
    panic!()
}
