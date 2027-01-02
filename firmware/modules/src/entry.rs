// SPDX-License-Identifier: GPL-3.0-only

//! Where a part and the firmware meet: the one place in its image that the firmware knows. What is a type of an area has a
//! [`Label`](oxiflipper_ui::Label) on that way, so the firmware has one way to begin a work, whichever area it is of.

#![allow(unsafe_code)]

use core::alloc::Layout;
use core::future::Future;
use core::marker::PhantomData;
use core::mem::{self, MaybeUninit};
use core::pin::Pin;
use core::ptr::NonNull;
use core::task::{Context, Poll, ready};

use oxiflipper_app::{Hears, Progress, Tell};
use oxiflipper_ports::Stop;
use oxiflipper_ui::{Area, Cases as _, Ending, Gate, Gated, Label, Permit, sort};

#[cfg(any(not(feature = "code"), feature = "commands"))]
use crate::commands::{Kit, Serves, Visit};
#[cfg(feature = "code")]
use crate::known::KNOWN;
use crate::{
    known::{Known, Panicked, Stacks},
    marked::{Lent, Marked, Seen},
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

/// A work on its way to the part that does it, as whoever does not know its area has it.
pub struct Errand<'j> {
    pub work: Seen<'j>,
    pub held: Lent<'j>,
    pub permit: Option<&'j Permit>,
    pub stop: &'j Stop,
    pub line: &'j dyn Line,
}

/// Between a work that goes on and the shell.
pub trait Line {
    /// Puts the latest value of the work there, once, when the screen has another one by now.
    fn change(&self, to: Lent<'_>);
    /// Copies what was found as soon as there is a place for it, and wakes whoever asked when there may be. Without
    /// anything it only says whether there is one.
    fn poll_found(&self, cx: &mut Context<'_>, found: Option<Seen<'_>>) -> Poll<()>;
    fn progress(&self, progress: Progress);
}

/// The same for whoever knows what is found. It is for a [`Tell`].
pub struct Told<'j, A> {
    line: &'j dyn Line,
    _area: PhantomData<fn() -> A>,
}

impl<'j, A: Area> Told<'j, A> {
    pub const fn new(line: &'j dyn Line) -> Self {
        Self { line, _area: PhantomData }
    }
}

impl<A: Area> Hears<A::Found> for Told<'_, A> {
    fn poll_fact(&self, cx: &mut Context<'_>, fact: &mut Option<A::Found>) -> Poll<()> {
        ready!(self.line.poll_found(cx, fact.as_ref().map(Marked::see::<A, sort::Found>)));
        *fact = None;
        Poll::Ready(())
    }

    fn progress(&self, progress: Progress) {
        self.line.progress(progress);
    }
}

/// What [`Job::change`] is for a work on this line.
fn latest<A: Area>(line: &dyn Line) -> impl Fn() -> Option<A::Work> {
    move || {
        let (mut work, mut is_there) = (MaybeUninit::<A::Work>::uninit(), false);
        let (at, label) = (NonNull::from(&mut work).cast(), const { Label::of::<A, sort::Work>() });
        // SAFETY: the place is one for what the label says, and only this has it.
        line.change(unsafe { Lent::place(at, label, &mut is_there) });
        // SAFETY: whoever fills the place says so.
        is_there.then(|| unsafe { work.assume_init() })
    }
}

/// How a work ended, also one that only says what went wrong.
pub fn ended(done: impl Into<Ending>) -> Ending {
    done.into()
}

type Doing = dyn Future<Output = Ending>;
/// The ports are those of the area of the part.
type Begin = unsafe fn(NonNull<u8>, Errand<'static>, NonNull<()>) -> Option<NonNull<Doing>>;
#[cfg(any(not(feature = "code"), feature = "commands"))]
type BeginVisit<V> = unsafe fn(NonNull<u8>, V) -> NonNull<Doing>;

/// The start of a part, which is the start of its image too. It does not say of which area it is: the firmware knows that
/// from the name of the file.
#[repr(C)]
pub struct Head {
    /// How many bytes a work takes while it goes on, and what its place has to be a multiple of. `cargo modules` reads
    /// the first one.
    size: usize,
    align: usize,
    /// A part that was cut out of the firmware calls it where it is, and has to know nothing.
    known: Option<&'static Known>,
    gate: &'static dyn Gate<Marked>,
    /// It is a `Begin`, or a `BeginVisit` for a part with commands.
    begin: *const (),
}

#[cfg(feature = "code")]
const MET: Option<&'static Known> = Some(&KNOWN);
#[cfg(not(feature = "code"))]
const MET: Option<&'static Known> = None;

// SAFETY: it does not change, and what it leads to is code.
unsafe impl Sync for Head {}

/// What is between the loader and the work of a part: it gets the drivers and gives them back.
#[cfg(not(feature = "code"))]
pub trait Joint: 'static {
    /// What the firmware has for every work.
    type Ports<'j>;

    fn join<'j>(joined: Joined<'j, Self::Ports<'j>>) -> impl Future<Output = Ending>;
}

/// It is as [`Job`] in its place.
#[cfg(not(feature = "code"))]
#[repr(align(8))]
pub struct Joined<'j, P> {
    pub errand: Errand<'j>,
    pub ports: P,
}

impl Head {
    pub const fn new<A: Part<NUMBER>, const NUMBER: u8>() -> Self {
        let room = room_beside(latest::<A>, <A as Part<NUMBER>>::perform);
        Self {
            size: room.size(),
            align: room.align(),
            known: MET,
            gate: Gated::<A, oxiflipper_ui::Part<NUMBER>>::PART,
            begin: begin::<A, NUMBER> as Begin as *const (),
        }
    }

    /// Of a part that brings its joint along. What it begins is that, and the joint begins the work.
    #[cfg(not(feature = "code"))]
    pub const fn with_joint<A: Area, const NUMBER: u8, J: Joint>() -> Self {
        let room = room(J::join);
        Self {
            size: room.size(),
            align: room.align(),
            known: None,
            gate: Gated::<A, oxiflipper_ui::Part<NUMBER>>::PART,
            begin: join::<J> as Begin as *const (),
        }
    }

    /// Of a part with commands, which has no screens.
    #[cfg(any(not(feature = "code"), feature = "commands"))]
    pub const fn commands<F: Serves>() -> Self {
        let room = room(F::serve);
        Self {
            size: room.size(),
            align: room.align(),
            known: MET,
            gate: &oxiflipper_ui::NoScreens,
            begin: visit::<F> as BeginVisit<Visit<'static, F::Kit>> as *const (),
        }
    }

    /// Before anything of the part runs.
    pub fn meet(&self, panicked: Panicked, stacks: &'static dyn Stacks) {
        if let Some(known) = self.known {
            known.meet(panicked, stacks);
        }
    }

    /// The memory that a work of this part needs, whichever it is.
    pub fn room(&self) -> Option<Layout> {
        Layout::from_size_align(self.size, self.align).ok()
    }

    /// The code of the screens. It leads into that part, so nobody has it when the part goes.
    pub fn gate(&self) -> &(dyn Gate<Marked> + 'static) {
        self.gate
    }

    /// Puts a work where it can go on. Nothing of it is done until somebody asks for it. There is none when the work is of
    /// another area.
    ///
    /// # Safety
    /// This is the head of a part of an area, and that stays for as long as what this gives. [`room`](Self::room) gave the
    /// size of the place, which stays as long too and is nobody else's. The ports are [those](Works::Ports) of that area,
    /// and they are the part's from here on.
    pub unsafe fn begin<'j>(&self, place: NonNull<u8>, errand: Errand<'j>, ports: NonNull<()>) -> Option<Begun<'j>> {
        // SAFETY: only the lifetime is another one, and `Begun` has the right one again.
        let errand = unsafe { mem::transmute::<Errand<'j>, Errand<'static>>(errand) };
        // SAFETY: `new` made it from this type, as the caller promises.
        let begin = unsafe { mem::transmute::<*const (), Begin>(self.begin) };
        // SAFETY: as the caller promises, and nobody else gets it.
        unsafe { begin(place, errand, ports).map(|doing| Begun::new(doing)) }
    }

    /// The same for commands.
    ///
    /// # Safety
    /// As for [`begin`](Self::begin), and this is the head of a part of `K`.
    #[cfg(any(not(feature = "code"), feature = "commands"))]
    pub unsafe fn visit<'v, K: Kit>(&self, place: NonNull<u8>, visit: Visit<'v, K>) -> Begun<'v> {
        // SAFETY: only the lifetime is another one, and `Begun` has the right one again.
        let visit = unsafe { mem::transmute::<Visit<'v, K>, Visit<'static, K>>(visit) };
        // SAFETY: `commands` made it from this type, as the caller promises.
        let begin = unsafe { mem::transmute::<*const (), BeginVisit<Visit<'static, K>>>(self.begin) };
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

#[cfg(any(not(feature = "code"), feature = "commands"))]
/// Nobody can write down the type of a future, but the compiler can find it out.
const fn room<J, F: Future>(_: fn(J) -> F) -> Layout {
    Layout::new::<F>()
}

/// A work with what leads from it to its [`Line`].
struct Placed<A, C, F> {
    told: Told<'static, A>,
    change: C,
    doing: F,
}

const fn room_beside<A: Works, C, F: Future>(_: fn(&'static dyn Line) -> C, _: fn(Job<'static, A>) -> F) -> Layout {
    Layout::new::<Placed<A, C, F>>()
}

unsafe fn begin<A: Part<NUMBER>, const NUMBER: u8>(
    place: NonNull<u8>,
    errand: Errand<'static>,
    ports: NonNull<()>,
) -> Option<NonNull<Doing>> {
    // SAFETY: the same promise, and `Head::new` asked for the size of the same functions.
    unsafe { put_beside(place, errand, ports, latest::<A>, <A as Part<NUMBER>>::perform) }
}

#[cfg(not(feature = "code"))]
unsafe fn join<J: Joint>(place: NonNull<u8>, errand: Errand<'static>, ports: NonNull<()>) -> Option<NonNull<Doing>> {
    // SAFETY: they are of this type, and nobody else reads them.
    let ports = unsafe { ports.cast::<J::Ports<'static>>().read() };
    // SAFETY: the same promise, and `Head::with_joint` asked for the size of the same function.
    Some(unsafe { put(place, Joined { errand, ports }, J::join) })
}

unsafe fn put_beside<A: Works, C: Fn() -> Option<A::Work> + 'static, F: Future<Output = Ending> + 'static>(
    place: NonNull<u8>,
    Errand { work, held, permit, stop, line }: Errand<'static>,
    ports: NonNull<()>,
    change: fn(&'static dyn Line) -> C,
    perform: fn(Job<'static, A>) -> F,
) -> Option<NonNull<Doing>> {
    const { assert!(align_of::<Job<'static, A>>() >= align_of::<F>(), "it would go over the stack") };
    // SAFETY: they are of this type, and nobody else reads them.
    let ports = unsafe { ports.cast::<A::Ports<'static>>().read() };
    let (work, held) = (Marked::look::<A, sort::Work>(work)?, Marked::open::<A, sort::Held>(held)?);
    let place = place.cast::<Placed<A, C, F>>().as_ptr();
    // SAFETY: the place is wide enough and nobody else's. The first two stay there for as long as the work, and have
    // nothing to drop.
    unsafe {
        (&raw mut (*place).told).write(Told::new(line));
        (&raw mut (*place).change).write(change(line));
        let (told, change) = (&(*place).told, &(*place).change);
        let doing = NonNull::new(&raw mut (*place).doing)?;
        doing.write(perform(Job { work, ports, held, permit, stop, change, tell: Tell::new(told) }));
        Some(doing)
    }
}

#[cfg(any(not(feature = "code"), feature = "commands"))]
unsafe fn visit<F: Serves>(place: NonNull<u8>, visit: Visit<'static, F::Kit>) -> NonNull<Doing> {
    // SAFETY: the same promise, and `Head::commands` asked for the size of the same function.
    unsafe { put(place, visit, F::serve) }
}

#[cfg(any(not(feature = "code"), feature = "commands"))]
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
