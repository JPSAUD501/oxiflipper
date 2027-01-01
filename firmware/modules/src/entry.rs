// SPDX-License-Identifier: GPL-3.0-only

//! Where a part and the firmware meet: the one place in its image that the firmware knows.

#![allow(unsafe_code)]

use core::alloc::Layout;
use core::future::Future;
use core::mem;
use core::pin::Pin;
use core::ptr::NonNull;
use core::task::{Context, Poll};

use oxiflipper_app::Tell;
use oxiflipper_ports::Stop;
use oxiflipper_ui::{Area, Ending, Gate, Gated, Permit};

#[cfg(any(not(feature = "code"), feature = "commands"))]
use crate::commands::{Serves, Visit};
use crate::{
    marked::Marked,
    panic::{PANICS, Panicked, Panics},
};

/// An area whose code is on the card.
pub trait Works: Area {
    /// What the works of all its parts are done with, and each part takes its own of it. Whoever has the drivers fills this
    /// in, so all of it is behind a `dyn`: a part that is generic over a driver would have that driver in it.
    type Ports<'p>;
}

/// What does the works of one part of an area. The list of the parts writes it.
pub trait Part<const NUMBER: u8>: Works {
    fn perform(job: Job<'_, Self>) -> impl Future<Output = Ending>;
}

/// One work, and all that it is done with.
///
/// It takes part in its future with the alignment that all of that has. With less, the compiler puts the future together on
/// the stack, as large as it is, and copies it from there to its place. A stack has no room for that.
#[repr(align(8))]
pub struct Job<'j, A: Works> {
    pub work: &'j A::Work,
    pub ports: A::Ports<'j>,
    /// What the works of the area keep: see `System::lend`.
    pub held: &'j mut A::Held,
    pub permit: Option<&'j Permit>,
    pub stop: &'j Stop,
    /// The latest value of this work, once, when the screen has another one by now.
    pub change: &'j dyn Fn() -> Option<A::Work>,
    pub tell: Tell<'j, A::Found>,
}

/// How a work ended, also one that only says what went wrong.
pub fn ended(done: impl Into<Ending>) -> Ending {
    done.into()
}

type Doing = dyn Future<Output = Ending>;
type Begin<J> = unsafe fn(NonNull<u8>, J) -> NonNull<Doing>;

/// The start of a part, which is the start of its image too. It does not say of which area it is: the firmware knows that
/// from the name of the file.
#[repr(C)]
pub struct Head {
    /// How many bytes a work takes while it goes on, and what its place has to be a multiple of. `cargo modules` reads
    /// the first one.
    size: usize,
    align: usize,
    panics: &'static Panics,
    gate: &'static dyn Gate<Marked>,
    /// It is a `Begin` of a job or of a visit.
    begin: *const (),
}

// SAFETY: it does not change, and what it leads to is code.
unsafe impl Sync for Head {}

impl Head {
    pub const fn new<A: Part<NUMBER>, const NUMBER: u8>() -> Self {
        let room = room(<A as Part<NUMBER>>::perform);
        Self {
            size: room.size(),
            align: room.align(),
            panics: &PANICS,
            gate: Gated::<A, oxiflipper_ui::Part<NUMBER>>::PART,
            begin: begin::<A, NUMBER> as Begin<Job<'static, A>> as *const (),
        }
    }

    /// Of a part with commands, which has no screens.
    #[cfg(any(not(feature = "code"), feature = "commands"))]
    pub const fn commands<F: Serves + 'static>() -> Self {
        let room = room(F::serve);
        Self {
            size: room.size(),
            align: room.align(),
            panics: &PANICS,
            gate: &oxiflipper_ui::NoScreens,
            begin: visit::<F> as Begin<Visit<'static, F>> as *const (),
        }
    }

    /// Before anything of the part runs.
    pub fn tell_panics_to(&self, whom: Panicked) {
        self.panics.tell(whom);
    }

    /// The memory that a work of this part needs, whichever it is.
    pub fn room(&self) -> Option<Layout> {
        Layout::from_size_align(self.size, self.align).ok()
    }

    /// The code of the screens. It leads into that part, so nobody has it when the part goes.
    pub fn gate(&self) -> &(dyn Gate<Marked> + 'static) {
        self.gate
    }

    /// Puts a work where it can go on. Nothing of it is done until somebody asks for it.
    ///
    /// # Safety
    /// This is the head of a part of `A`, and that stays for as long as what this gives. [`room`](Self::room) gave the size
    /// of the place, which stays as long too and is nobody else's.
    pub unsafe fn begin<'j, A: Works>(&self, place: NonNull<u8>, job: Job<'j, A>) -> Begun<'j> {
        // SAFETY: only the lifetime is another one, and `Begun` has the right one again.
        let job = unsafe { mem::transmute::<Job<'j, A>, Job<'static, A>>(job) };
        // SAFETY: `new` made it from this type, as the caller promises.
        let begin = unsafe { mem::transmute::<*const (), Begin<Job<'static, A>>>(self.begin) };
        // SAFETY: as the caller promises, and nobody else gets it.
        unsafe { Begun::new(begin(place, job)) }
    }

    /// The same for commands.
    ///
    /// # Safety
    /// As for [`begin`](Self::begin), and this is the head of the part of `F`.
    #[cfg(any(not(feature = "code"), feature = "commands"))]
    pub unsafe fn visit<'v, F: Serves + 'static>(&self, place: NonNull<u8>, visit: Visit<'v, F>) -> Begun<'v> {
        // SAFETY: only the lifetime is another one, and `Begun` has the right one again.
        let visit = unsafe { mem::transmute::<Visit<'v, F>, Visit<'static, F>>(visit) };
        // SAFETY: `commands` made it from this type, as the caller promises.
        let begin = unsafe { mem::transmute::<*const (), Begin<Visit<'static, F>>>(self.begin) };
        // SAFETY: as the caller promises, and nobody else gets it.
        unsafe { Begun::new(begin(place, visit)) }
    }
}

/// Something that goes on in a place that is not its own, such as a work. What it had is given back when this is dropped.
pub struct Begun<'j, T = Ending>(NonNull<dyn Future<Output = T> + 'j>);

impl<'j, T> Begun<'j, T> {
    /// # Safety
    /// Nothing else leads to it, and it stays where it is until this is dropped, which drops it too.
    pub unsafe fn new(doing: NonNull<dyn Future<Output = T> + 'j>) -> Self {
        Self(doing)
    }
}

impl<T> Future for Begun<'_, T> {
    type Output = T;

    fn poll(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<T> {
        // SAFETY: as whoever made this promised.
        unsafe { Pin::new_unchecked(self.0.as_mut()) }.poll(context)
    }
}

impl<T> Drop for Begun<'_, T> {
    fn drop(&mut self) {
        // SAFETY: the same, and this is the only time that it is dropped.
        unsafe { self.0.drop_in_place() };
    }
}

/// Nobody can write down the type of a future, but the compiler can find it out.
const fn room<J, F: Future>(_: fn(J) -> F) -> Layout {
    Layout::new::<F>()
}

unsafe fn begin<A: Part<NUMBER>, const NUMBER: u8>(place: NonNull<u8>, job: Job<'static, A>) -> NonNull<Doing> {
    // SAFETY: the same promise, and `Head::new` asked for the size of the same function.
    unsafe { put(place, job, <A as Part<NUMBER>>::perform) }
}

#[cfg(any(not(feature = "code"), feature = "commands"))]
unsafe fn visit<F: Serves + 'static>(place: NonNull<u8>, visit: Visit<'static, F>) -> NonNull<Doing> {
    // SAFETY: the same promise, and `Head::commands` asked for the size of the same function.
    unsafe { put(place, visit, F::serve) }
}

unsafe fn put<J, F: Future<Output = Ending> + 'static>(
    place: NonNull<u8>,
    job: J,
    perform: fn(J) -> F,
) -> NonNull<Doing> {
    const { assert!(align_of::<J>() >= align_of::<F>(), "it would go over the stack") };
    let place = place.cast::<F>();
    // SAFETY: the place is wide enough and nobody else's.
    unsafe { place.write(perform(job)) };
    place
}
