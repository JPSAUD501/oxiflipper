// SPDX-License-Identifier: GPL-3.0-only

//! Where a part and the firmware meet: the one place in its image that the firmware knows.

#![allow(unsafe_code)]

use core::alloc::Layout;
use core::cell::Cell;
use core::future::Future;
use core::mem;
use core::panic::Location;
use core::pin::Pin;
use core::ptr::{self, NonNull};
use core::task::{Context, Poll};

use oxiflipper_app::Tell;
use oxiflipper_ports::Stop;
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_ui::{Area, Door, Ending, Permit};

use crate::commands::{Serves, Visit};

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

/// How a work ended that only says what went wrong. Whoever stopped it knows that it did.
pub fn ended(done: Result<(), ProblemCode>) -> Ending {
    match done {
        Ok(()) => Ending::Done,
        Err(code) => Ending::Failed(code),
    }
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
    /// It is a `fn() -> &'static dyn Door<A>`.
    door: *const (),
    /// It is a `Begin` of a job or of a visit, or nothing when the works of this part are done by whoever has the driver.
    begin: *const (),
}

pub type Panicked = fn(Option<&Location<'_>>) -> !;

/// Whom a part tells where it panicked. The firmware writes it before anything else.
pub(crate) struct Panics(Cell<Panicked>);

pub(crate) static PANICS: Panics = Panics(Cell::new(nobody));

// SAFETY: all our tasks run in one interrupt, and a part is only used from there.
unsafe impl Sync for Panics {}

// SAFETY: it does not change, and what it leads to is code.
unsafe impl Sync for Head {}

fn nobody(_: Option<&Location<'_>>) -> ! {
    loop {
        core::hint::spin_loop();
    }
}

impl Panics {
    #[cfg_attr(not(feature = "code"), expect(dead_code, reason = "only a part has a panic of its own"))]
    pub fn tell(&self, at: Option<&Location<'_>>) -> ! {
        self.0.get()(at)
    }
}

impl Head {
    pub const fn new<A: Part<NUMBER>, const NUMBER: u8>() -> Self {
        let room = room(<A as Part<NUMBER>>::perform);
        Self {
            size: room.size(),
            align: room.align(),
            panics: &PANICS,
            door: door::<A, NUMBER> as fn() -> &'static dyn Door<A> as *const (),
            begin: begin::<A, NUMBER> as Begin<Job<'static, A>> as *const (),
        }
    }

    /// Of a part with commands, which has no screens.
    pub const fn commands<F: Serves + 'static>() -> Self {
        let room = room(F::serve);
        Self {
            size: room.size(),
            align: room.align(),
            panics: &PANICS,
            door: ptr::null(),
            begin: visit::<F> as Begin<Visit<'static, F>> as *const (),
        }
    }

    /// Of a part that has only screens.
    pub const fn screens<A: Area, const NUMBER: u8>() -> Self {
        Self {
            size: 0,
            align: 1,
            panics: &PANICS,
            door: door::<A, NUMBER> as fn() -> &'static dyn Door<A> as *const (),
            begin: ptr::null(),
        }
    }

    pub fn tell_panics_to(&self, whom: Panicked) {
        self.panics.0.set(whom);
    }

    /// The memory that a work of this part needs, whichever it is. There is none for a part that does no work.
    pub fn room(&self) -> Option<Layout> {
        if self.begin.is_null() { None } else { Layout::from_size_align(self.size, self.align).ok() }
    }

    /// The code of the screens.
    ///
    /// # Safety
    /// This is the head of a part of `A`. What this gives leads into that part, so nobody has it when the part goes.
    pub unsafe fn door<A: Area>(&self) -> &'static dyn Door<A> {
        // SAFETY: `new` made it from this type, as the caller promises.
        let door = unsafe { mem::transmute::<*const (), fn() -> &'static dyn Door<A>>(self.door) };
        door()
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

fn door<A: Area, const NUMBER: u8>() -> &'static dyn Door<A> {
    A::code(NUMBER)
}

unsafe fn begin<A: Part<NUMBER>, const NUMBER: u8>(place: NonNull<u8>, job: Job<'static, A>) -> NonNull<Doing> {
    // SAFETY: the same promise, and `Head::new` asked for the size of the same function.
    unsafe { put(place, job, <A as Part<NUMBER>>::perform) }
}

unsafe fn visit<F: Serves + 'static>(place: NonNull<u8>, visit: Visit<'static, F>) -> NonNull<Doing> {
    // SAFETY: the same promise, and `Head::commands` asked for the size of the same function.
    unsafe { put(place, visit, F::serve) }
}

unsafe fn put<J, F: Future<Output = Ending> + 'static>(
    place: NonNull<u8>,
    job: J,
    perform: fn(J) -> F,
) -> NonNull<Doing> {
    let place = place.cast::<F>();
    // SAFETY: the place is wide enough and nobody else's.
    unsafe { place.write(perform(job)) };
    place
}
